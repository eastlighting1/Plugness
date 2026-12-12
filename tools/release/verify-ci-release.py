"""Fail-closed release gate over same-run uploaded candidate artifacts."""
import argparse,importlib.machinery,importlib.util,json,os,shutil,tarfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
def load(name,file):
 loader=importlib.machinery.SourceFileLoader(name,str(file));spec=importlib.util.spec_from_loader(name,loader);module=importlib.util.module_from_spec(spec);loader.exec_module(module);return module
candidate=load('ci_candidate',ROOT/'tools/release/ci-candidate.py');gate=load('release_gate',ROOT/'tools/release/release-gate')
p=argparse.ArgumentParser();p.add_argument('--artifacts',required=True);p.add_argument('--output',required=True);p.add_argument('--stage');a=p.parse_args()
sha,run=os.environ.get('GITHUB_SHA'),os.environ.get('GITHUB_RUN_ID')
attempt=os.environ.get('GITHUB_RUN_ATTEMPT','1')
if not sha or not run:raise ValueError('Actual CI run identity required')
records={}
for file in Path(a.artifacts).rglob('CI-candidate.json'):
 document=json.loads(file.read_text(encoding='utf-8'));kind=document['kind']
 if kind in records:raise ValueError('Duplicate candidate role')
 records[kind]=(document,candidate.validate_record(document,file.parent.parent,sha,run,attempt))
required={'source-windows-latest','source-ubuntu-latest','trace','compatibility-windows-latest','compatibility-ubuntu-latest','release-attestations'}
if not required<=records.keys():raise ValueError('Missing same-candidate reports: '+','.join(sorted(required-records.keys())))
stage=Path(a.stage).resolve() if a.stage else ROOT/'tracking/ci-gate-inputs'
if not stage.is_relative_to(ROOT):raise ValueError('Evidence staging must remain below Implement')
if stage.exists():raise ValueError('Fresh release-evidence staging directory required')
stage.mkdir(parents=True)
source=records['source-ubuntu-latest'][1].get('dist/source.tar')
if source is None:raise ValueError('Verified source archive missing')
with tarfile.open(source) as archive:archive.extractall(stage,filter='data')
base=stage/'Implement';verified={}
for kind,(_,files) in records.items():
 for name,path in files.items():
  target=base/'ci-evidence'/kind/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(path,target);verified[target.relative_to(base).as_posix()]=candidate.digest(target)
attestation=records['release-attestations'][1].get('tracking/M7-release-gates.json')
if attestation is None:raise ValueError('Explicit release attestations missing; no checkout-ledger fallback')
document=json.loads(attestation.read_text(encoding='utf-8'))
for row in document.get('gates',[]):
 if row.get('state')!='green':continue
 for item in [*row.get('evidence',[]),row.get('source_inventory',{})]:
  if verified.get(item.get('path'))!=item.get('sha256') or not item.get('path'):raise ValueError('Green gate evidence is not from verified uploaded candidate reports')
result=gate.evaluate(document,base)
Path(a.output).write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
raise SystemExit(0 if result['releasable'] else 1)
