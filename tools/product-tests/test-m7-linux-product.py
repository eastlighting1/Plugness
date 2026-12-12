"""Native Linux release artifact check, independent preset contracts and Python IPC."""
import asyncio,hashlib,json,os,shutil,subprocess,sys,tempfile
from pathlib import Path
source=Path('/work');target=Path('/target');bundle=target/'bundle'
assert not bundle.exists();bundle.mkdir();(bundle/'hosts').mkdir()
artifacts=[];frontends=[]
for name in ('plugness','plugness-frontend-yaml','plugness-frontend-onto','plugness-onto'):
 shutil.copy2(target/'release'/name,bundle/name);os.chmod(bundle/name,0o755)
 digest=hashlib.sha256((bundle/name).read_bytes()).hexdigest();artifacts.append({'file':name,'sha256':digest})
 if name.startswith('plugness-frontend-'):frontends.append({'name':name.removeprefix('plugness-frontend-'),'version':'0.1.0','platform':'linux-x64','sha256':digest})
for name in ('claude','codex'):shutil.copy2(source/'hosts'/f'{name}.yaml',bundle/'hosts'/f'{name}.yaml')
for name in ('LICENSE-MIT','LICENSE-APACHE'):shutil.copy2(source/name,bundle/name)
shutil.copy2(source/'ci/notices/THIRD-PARTY-NOTICES.json',bundle/'THIRD-PARTY-NOTICES.json')
(bundle/'frontends.lock').write_text(json.dumps({'formatVersion':1,'frontends':frontends}),encoding='utf-8')
(bundle/'bundle.json').write_text(json.dumps({'schema':1,'version':'0.1.0','platform':'linux-x64','artifacts':artifacts}),encoding='utf-8')
root=Path(tempfile.mkdtemp(prefix='m7-product-'));rows=[]
def run(name,args,input=None,expected=0):
 r=subprocess.run([str(bundle/name),*args],input=input,capture_output=True,text=True,encoding='utf-8',timeout=60)
 assert r.returncode==expected,(name,r.returncode,r.stdout[:2000],r.stderr[:2000])
 return r.stdout
contracts={'starter':['assistant'],'readonly':['explorer'],'reviewer':['reviewer'],'code-worker':['coder'],'net-closed':['offline-worker'],'shield-basic':['guarded'],'multi-agent':['lead','worker']}
for preset,names in contracts.items():
 compiled=[]
 for lang in ('yaml','onto'):
  directory=root/lang/preset;directory.mkdir(parents=True)
  run('plugness',['--root',str(directory),'--json','init','--frontend',lang,'--preset',preset])
  requests=[{'jsonrpc':'2.0','id':1,'method':'handshake','params':{'protocol':1,'irVersions':['plugness.dev/ir/v1alpha1'],'core':{'name':'plugness','version':'0.1.0'}}},{'jsonrpc':'2.0','id':2,'method':'compile','params':{'root':str(directory)}}]
  answer=json.loads(run('plugness-frontend-'+lang,[], '\n'.join(map(json.dumps,requests))+'\n').splitlines()[1]);assert 'error' not in answer,answer
  resources=[{k:v for k,v in r.items() if k!='origin'} for r in answer['result']['ir']['resources']]
  assert sorted(r['name'] for r in resources if r['kind']=='Blueprint')==sorted(names),(preset,lang,'authored blueprint omission')
  compiled.append(resources)
 assert compiled[0]==compiled[1],preset
 rows.append({'preset':preset,'projects':2,'independent_blueprint_inventory':True,'parity':True})
project=root/'onto/starter'
doc=subprocess.run([str(bundle/'plugness'),'--root',str(project),'--json','doctor'],capture_output=True,text=True,encoding='utf-8',timeout=60)
doctor=json.loads(doc.stdout)['data'];assert doctor['test_support'] is False and doctor['failpoints'] is False;assert doctor['frontends']['compatible'] is True
q='PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }'
assert len(json.loads(run('plugness-onto',['query','--root',str(project),'--sparql',q,'--json']))['data']['rows'])==1
sys.path.insert(0,'/verification/plugness/bindings/python');import plugness
async def ipc():
 async with await plugness.open(str(project),executable=str(bundle/'plugness'),domain='default') as pg:
  result=await pg.ir.query({'sparql':q});assert len(result['rows'])==1
  try:await pg.ir.query({'sparql':'DELETE WHERE { ?s ?p ?o }'})
  except Exception as e:assert 'sparql_not_read_only' in str(e)
  else:raise AssertionError('query write accepted')
asyncio.run(ipc())
with plugness.open_sync(str(project),executable=str(bundle/'plugness'),domain='default') as pg:assert pg.ir.query({'sparql':'ASK { ?s ?p ?o }'})['boolean'] is True
result={'platform':'linux-x64','profile':'release','presets':rows,'python_async':True,'python_sync':True,'write_rejected':True,'doctor':doctor,'artifacts':artifacts}
(target/'product-results.json').write_text(json.dumps(result,indent=2),encoding='utf-8');print(json.dumps({'passed':True,'projects':14,'python_async':True,'python_sync':True,'bundle':str(bundle)}))
