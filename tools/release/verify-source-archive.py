"""Bind a final source distribution to verified build-input workspace bytes."""
import argparse, json, tarfile, hashlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
BUILD_ROOTS={'Cargo.toml','Cargo.lock','crates','bindings','hosts','spec','conformance','plugness-iac','plugness-onto','vendor','fuzz'}
def read(path):
    with tarfile.open(path) as archive:
        entries=json.load(archive.extractfile('Implement/SOURCE-INVENTORY.json'))
        result={}
        for row in entries:
            name=row['path']
            data=archive.extractfile('Implement/'+name).read()
            digest=hashlib.sha256(data).hexdigest()
            if digest!=row['sha256']:raise ValueError(f'Archive member hash mismatch: {name}')
            if name.split('/')[0] in BUILD_ROOTS:result[name]=digest
        return result
ap=argparse.ArgumentParser();ap.add_argument('--built',required=True);ap.add_argument('--distribution',required=True);ap.add_argument('--report',required=True);args=ap.parse_args()
built,distribution=Path(args.built),Path(args.distribution)
a,b=read(built),read(distribution)
differences=sorted(name for name in set(a)|set(b) if a.get(name)!=b.get(name))
report=Path(args.report).resolve()
if not report.is_relative_to(ROOT):raise ValueError('Report must stay below Implement')
report.parent.mkdir(parents=True,exist_ok=True)
result={'schema':1,'scope':'All archived files under the root Cargo workspace (manifest, lock, crates, bindings, hosts, spec, conformance), product data folders, patched vendor, fuzz and Test; documentation/tools/CI may change separately','built_archive_sha256':hashlib.sha256(built.read_bytes()).hexdigest(),'distribution_archive_sha256':hashlib.sha256(distribution.read_bytes()).hexdigest(),'build_input_files':len(a),'differences':differences,'passed':not differences}
report.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
print(json.dumps(result));raise SystemExit(1 if differences else 0)
