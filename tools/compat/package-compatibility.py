"""Package a source-bound CI harness separately from the public product bundle."""
import argparse
import hashlib
import json
import shutil
import re
from pathlib import Path

ROOT=Path(__file__).resolve().parents[2]

def sha(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''):h.update(chunk)
    return h.hexdigest()

def main():
    p=argparse.ArgumentParser()
    for name in ('bundle','source-archive','rust-runner','validator','runtime','out'):p.add_argument('--'+name,type=Path,required=True)
    p.add_argument('--smoke',action='append',required=True,help='ET-ID=absolute-test-executable::exact-test-name')
    p.add_argument('--ir-version',default='plugness.dev/ir/v1alpha1');p.add_argument('--protocol',type=int,default=1);p.add_argument('--conformance',type=int,default=1)
    p.add_argument('--provenance',required=True,help='Actual build/run/source reference, not a release claim inferred by this tool')
    a=p.parse_args();out=a.out.resolve();bundle=a.bundle.resolve(strict=True)
    if not out.is_relative_to(ROOT) or out==ROOT or out.is_relative_to(bundle) or bundle.is_relative_to(out):raise ValueError('fresh independent Implement output required')
    if out.exists():raise ValueError('output exists')
    if not a.source_archive.is_file():raise ValueError('source archive required')
    for path in bundle.rglob('*'):
        if path.is_symlink() or path.is_junction():raise ValueError('bundle link')
    smoke={}
    for item in a.smoke:
        key,value=item.split('=',1);executable,filter=value.rsplit('::',1)
        if key not in ('ET-BPT','ET-POL','ET-TRL') or key in smoke or not filter:raise ValueError('smoke identity')
        source=Path(executable).resolve(strict=True)
        target=re.fullmatch(r'([a-z][a-z0-9_]*)-[0-9a-f]{16}',source.stem)
        if not target:raise ValueError('smoke must be an identified Cargo integration test executable')
        smoke[key]=(source,filter,target[1])
    if set(smoke)!={'ET-BPT','ET-POL','ET-TRL'}:raise ValueError('three ET smoke entries required')
    for source in (a.rust_runner,a.validator,a.runtime):
        if not source.is_file() or source.is_symlink():raise ValueError('ordinary compiled harness required')
    out.mkdir(parents=True);shutil.copytree(bundle,out/'bundle');(out/'harness').mkdir()
    shutil.copyfile(a.source_archive,out/'source.tar')
    metadata={'schema':1,'bundle':'bundle','protocol':a.protocol,'irVersion':a.ir_version,'conformance':a.conformance,'source_archive':'source.tar','source_sha256':sha(out/'source.tar'),'provenance':a.provenance,'smoke':{}}
    metadata['smoke_source_sha256']=metadata['source_sha256']
    # The caller builds these harnesses in the same source-build job. The source
    # digest is an explicit declaration; hosted candidate verification binds it
    # to that job and must not treat an arbitrary local package as an attestation.
    for name,source in [('rust_runner',a.rust_runner),('validator',a.validator),('runtime',a.runtime)]:
        dest=Path('harness')/(name+source.suffix);shutil.copy2(source,out/dest);metadata[name]=dest.as_posix()
    for name,(source,filter,target) in smoke.items():
        dest=Path('harness')/(name+source.suffix);shutil.copy2(source,out/dest);metadata['smoke'][name]={'executable':dest.as_posix(),'target':target,'filter':filter}
    metadata['files']={p.relative_to(out).as_posix():sha(p) for p in sorted(out.rglob('*')) if p.is_file()}
    (out/'compatibility-artifact.json').write_text(json.dumps(metadata,indent=2)+'\n',encoding='utf-8')
    print(json.dumps({'path':str(out),'source_sha256':metadata['source_sha256'],'files':len(metadata['files']),'scope':'packaging only; compatibility has not been executed'}))

if __name__=='__main__':main()
