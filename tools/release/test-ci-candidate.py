import importlib.machinery,importlib.util,json,tempfile,unittest,subprocess,sys,os,tarfile,io,hashlib
from datetime import datetime,timezone
from pathlib import Path
loader=importlib.machinery.SourceFileLoader('candidate',str(Path(__file__).with_name('ci-candidate.py')));spec=importlib.util.spec_from_loader(loader.name,loader);m=importlib.util.module_from_spec(spec);loader.exec_module(m)
class Candidate(unittest.TestCase):
 def test_identity_hash_and_success_required(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp);p=root/'result.json';p.write_text('{}',encoding='utf-8')
   d={'schema':'plugness.ci-candidate/1','kind':'trace','commit':'a','run_id':'1','run_attempt':'1','checks':{'build':'success'},'files':[{'path':'result.json','sha256':m.digest(p)}]}
   self.assertEqual(len(m.validate_record(d,root,'a','1')),1)
   with self.assertRaises(ValueError):m.validate_record(d,root,'other','1')
   with self.assertRaises(ValueError):m.validate_record(d,root,'a','2')
   with self.assertRaises(ValueError):m.validate_record(d,root,'a','1','2')
   d['checks']['build']='skipped'
   with self.assertRaises(ValueError):m.validate_record(d,root,'a','1')
   d['checks']['build']='success';p.write_text('changed',encoding='utf-8')
   with self.assertRaises(ValueError):m.validate_record(d,root,'a','1')
 def test_missing_and_traversal_rejected(self):
  with tempfile.TemporaryDirectory() as tmp:
   root=Path(tmp);d={'schema':'plugness.ci-candidate/1','kind':'trace','commit':'a','run_id':'1','run_attempt':'1','checks':{'build':'success'},'files':[]}
   with self.assertRaises(ValueError):m.validate_record(d,root,'a','1')
   d['files']=[{'path':'../escape','sha256':'0'*64}]
   with self.assertRaises(ValueError):m.validate_record(d,root,'a','1')
 def test_strict_gate_rejects_absent_artifacts(self):
  with tempfile.TemporaryDirectory() as tmp:
   result=subprocess.run([sys.executable,str(Path(__file__).with_name('verify-ci-release.py')),'--artifacts',tmp,'--output',str(Path(tmp)/'verdict.json')],capture_output=True,text=True,env={**os.environ,'GITHUB_SHA':'negative-control','GITHUB_RUN_ID':'1'})
   self.assertNotEqual(result.returncode,0)
   self.assertIn('Missing same-candidate reports',result.stderr)
 def test_complete_synthetic_candidate_can_pass_and_tamper_fails(self):
  workspace=Path(__file__).resolve().parents[2]
  with tempfile.TemporaryDirectory(dir=workspace/'tracking',prefix='ci-gate-selftest-') as tmp:
   temp=Path(tmp);artifacts=temp/'artifacts';digest=lambda b:hashlib.sha256(b).hexdigest();source_bytes=b'unit-test-source'
   roles=['source-windows-latest','source-ubuntu-latest','compatibility-windows-latest','compatibility-ubuntu-latest','trace','release-attestations']
   for role in roles:(artifacts/role/'tracking').mkdir(parents=True)
   source=artifacts/'source-ubuntu-latest'/'dist/source.tar';source.parent.mkdir()
   with tarfile.open(source,'w') as archive:
    info=tarfile.TarInfo('Implement/config.txt');info.size=len(source_bytes);archive.addfile(info,io.BytesIO(source_bytes))
   inventory={'files':[{'path':'config.txt','sha256':digest(source_bytes)}]}
   inv=artifacts/'source-ubuntu-latest'/'tracking/CI-source-inventory.json';inv.write_text(json.dumps(inventory),encoding='utf-8')
   evidence=artifacts/'trace'/'tracking/trace.json';evidence.write_text('{"synthetic_unit_fixture":true}',encoding='utf-8')
   evidence_ref={'path':'ci-evidence/trace/tracking/trace.json','sha256':m.digest(evidence)}
   inventory_ref={'path':'ci-evidence/source-ubuntu-latest/tracking/CI-source-inventory.json','sha256':m.digest(inv)}
   report={'schema':'plugness.release-gate/1','gates':[{'id':f'RG-{i:02}','state':'green','verifier':'synthetic-unit-fixture-only','complete_scope':True,'evidence':[evidence_ref],'source_inventory':inventory_ref,'observed_at':datetime.now(timezone.utc).isoformat()} for i in range(1,21)]}
   (artifacts/'release-attestations'/'tracking/M7-release-gates.json').write_text(json.dumps(report),encoding='utf-8')
   for role in roles:
    base=artifacts/role
    if not list(base.rglob('*.json')):(base/'tracking/stub.json').write_text('{}',encoding='utf-8')
    files=[{'path':p.relative_to(base).as_posix(),'sha256':m.digest(p)} for p in base.rglob('*') if p.is_file()]
    record={'schema':'plugness.ci-candidate/1','kind':role,'commit':'synthetic','run_id':'1','run_attempt':'1','checks':{'synthetic-fixture':'success'},'files':files}
    (base/'tracking/CI-candidate.json').write_text(json.dumps(record),encoding='utf-8')
   env={**os.environ,'GITHUB_SHA':'synthetic','GITHUB_RUN_ID':'1','GITHUB_RUN_ATTEMPT':'1'}
   command=[sys.executable,str(Path(__file__).with_name('verify-ci-release.py')),'--artifacts',str(artifacts),'--output',str(temp/'verdict.json'),'--stage',str(temp/'stage')]
   result=subprocess.run(command,capture_output=True,text=True,env=env)
   self.assertEqual(result.returncode,0,result.stderr)
   self.assertTrue(json.loads((temp/'verdict.json').read_text(encoding='utf-8'))['releasable'])
   evidence.write_text('tampered',encoding='utf-8')
   result=subprocess.run(command,capture_output=True,text=True,env=env)
   self.assertNotEqual(result.returncode,0)
   self.assertIn('candidate evidence missing or changed',result.stderr)
if __name__=='__main__':unittest.main()
