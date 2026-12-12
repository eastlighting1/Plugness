"""Hash the outputs of this CI candidate, never historical checkout evidence."""
import argparse,hashlib,json,os,tarfile,re
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
def digest(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def validate_record(document,base,sha,run,attempt="1"):
 if document.get('schema')!='plugness.ci-candidate/1' or document.get('commit')!=sha or document.get('run_id')!=run or document.get('run_attempt')!=attempt:raise ValueError('candidate identity mismatch')
 if not document.get('checks') or any(v!='success' for v in document['checks'].values()):raise ValueError('candidate checks did not all succeed')
 if not document.get('files'):raise ValueError('candidate evidence files missing')
 if not re.fullmatch(r'[a-z][a-z0-9-]*',document.get('kind','')):raise ValueError('invalid candidate role')
 files={}
 for row in document['files']:
  name=row['path']
  if not name or Path(name).is_absolute() or '..' in Path(name).parts or '\\' in name or ':' in name:raise ValueError('invalid candidate file path')
  path=(base/name).resolve()
  if not path.is_relative_to(base.resolve()):raise ValueError('candidate path escapes artifact')
  if not path.is_file() or digest(path)!=row['sha256']:raise ValueError('candidate evidence missing or changed')
  files[row['path']]=path
 return files
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('--kind',required=True);p.add_argument('--check',action='append',default=[]);p.add_argument('--file',action='append',default=[]);p.add_argument('--directory',action='append',default=[]);p.add_argument('--source-archive');a=p.parse_args()
 if not os.environ.get('GITHUB_SHA') or not os.environ.get('GITHUB_RUN_ID'):raise ValueError('This recorder requires an actual CI run identity')
 files=[ROOT/name for name in a.file]
 for name in a.directory:files.extend(p for p in (ROOT/name).rglob('*') if p.is_file())
 if a.source_archive:
  with tarfile.open(ROOT/a.source_archive) as archive:inventory=json.load(archive.extractfile('Implement/SOURCE-INVENTORY.json'))
  path=ROOT/'tracking/CI-source-inventory.json';path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps({'files':inventory},indent=2),encoding='utf-8');files.append(path)
 rows=[]
 for file in sorted(set(files)):
  if not file.is_file():raise ValueError('Missing output '+str(file))
  rows.append({'path':file.relative_to(ROOT).as_posix(),'sha256':digest(file)})
 record={'schema':'plugness.ci-candidate/1','kind':a.kind,'commit':os.environ['GITHUB_SHA'],'run_id':os.environ['GITHUB_RUN_ID'],'run_attempt':os.environ['GITHUB_RUN_ATTEMPT'],'checks':dict(v.split('=',1) for v in a.check),'files':rows}
 path=ROOT/'tracking/CI-candidate.json';path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps(record,indent=2),encoding='utf-8')
