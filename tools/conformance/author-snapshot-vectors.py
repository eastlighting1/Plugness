"""Explicit contract-derived snapshot oracle. Never invokes the Rust compiler.

This authoring command writes versioned expectations, not a CI bless operation.
Project defaults below are transcribed from Annex B/RS-PARAM. Hashes use Python's
canonical ASCII-key JSON serialization over the independently expected resources.
"""
import copy, hashlib, json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
P={'domains':[{'id':'default','paths':['.']}],'classes':{'standard':{'model':'m','max_turns':20}},
   'workcell':{'root':'.plugness/state/workcells','mode':'auto'},'backends':{},
   'requires':{'egress':'L1','hosts':{}},'limits':{'deny_rules':[]},
   'approvals':{'timeout':'15m','grant_ttl':'10m','notify':'stdout'},
   'control':{'allow':['change-class','pause','resume','steer','stop'],'issuers':['operator'],'stop_grace':'10s'},
   'retention':{'trail':'365d','ledger':'365d','sessions':'30d','payload':'redacted'},
   'hooks':{'timeout':'2s','observe_fail_open':False}}
def doc():return {'irVersion':'plugness.dev/ir/v1alpha1','frontend':{'name':'ir','version':'0.1.0','binarySha256':'a'*64},'inputs':[],'resources':[{'kind':'Project','name':'demo','spec':copy.deepcopy(P)}]}
def digest(d):
    rs=[{k:r[k] for k in ['kind','name','spec']} for r in d['resources']]
    rs.sort(key=lambda r:(r['kind'],r['name']))
    return 'sha256:'+hashlib.sha256(json.dumps(rs,ensure_ascii=False,sort_keys=True,separators=(',',':')).encode()).hexdigest()
rows=[]
def add(category,d,expected=None,error=None,raw=None):
    number=len(rows)+1
    rows.append({'id':f'snapshot-id/{category}-{number:02d}','verifies':['VT-CNF-16','FR-IR-05'],
      'op':'snapshot.id','platforms':['any'],'surfaces':['rust','node','python','cli','daemon'],
      'input':{'raw':raw} if raw is not None else {'ir':d},'normalize':[],
      'expect':{'error':{'code':error,'reason':error}} if error else {'result':{'snapshot_id':digest(expected or d)}}})
base=doc()
def reverse(v):
    if isinstance(v,dict):return {k:reverse(val) for k,val in reversed(list(v.items()))}
    if isinstance(v,list):return [reverse(x) for x in v]
    return v
for name in ['root','resource','project']:
    a=doc();add('key-order-'+name,a);b=reverse(a);add('key-order-'+name,b,a)
for field,values in [('paths',['src','tests']),('control',['stop','pause']),('issuers',['operator','library']),('tools',['Read','Write'])]:
    a=doc();s=a['resources'][0]['spec']
    if field=='paths':s['domains'][0]['paths']=sorted(values)
    elif field in ['control','issuers']:s['control']['allow' if field=='control' else 'issuers']=sorted(values)
    else:s['limits']['tools']=sorted(values)
    add('set-order-'+field,a);b=copy.deepcopy(a);t=b['resources'][0]['spec']
    target=t['domains'][0]['paths'] if field=='paths' else t['control']['allow' if field=='control' else 'issuers'] if field in ['control','issuers'] else t['limits']['tools']
    target.reverse();add('set-order-'+field,b,a)
for key in ['workcell','backends','requires','limits','approvals','control','retention','hooks','domain-paths','nested-defaults']:
    d=doc();s=d['resources'][0]['spec']
    if key=='domain-paths':del s['domains'][0]['paths']
    elif key=='nested-defaults':s['workcell']={};s['approvals']={}
    else:del s[key]
    add('default-'+key,d,base)
for i in range(4):
    d=doc();d['resources'][0]['origin']={'spec':{'layer':'project','source':f'source-{i}.yaml','line':i+1,'column':1}};add('origin',d,base)
for name,version in [('yaml','0.1.0'),('onto','0.1.0'),('yaml','0.2.0'),('onto','0.2.0')]:
    d=doc();d['frontend'].update(name=name,version=version);d['inputs']=[{'path':'config.yaml','sha256':'b'*64}];d['resources'][0]['origin']={'spec':{'layer':'project','source':'config.yaml',**({'line':1,'column':1} if name=='yaml' else {'subject':'urn:project:demo'})}};add('frontend',d,base)
for i in range(4):
    d=doc();d['inputs']=[{'path':'src/a.yaml','sha256':'b'*64},{'path':'src/b.yaml','sha256':'c'*64}];d['resources'].append({'kind':'Policy','name':'empty','spec':{'rules':[],'extensions':[]}});d['frontend']['binarySha256']=('d' if i<2 else 'e')*64
    if i%2:d['resources'].reverse()
    add('file-os-metadata',d)
for canonical,variant in [('15m','900s'),('10m','600s'),('2s','2000ms')]:
    d=doc();add('duration-canonical',d,base);s=d['resources'][0]['spec']
    if canonical=='15m':s['approvals']['timeout']=variant
    elif canonical=='10m':s['approvals']['grant_ttl']=variant
    else:s['hooks']['timeout']=variant
    add('duration-equivalent',d,base)
for amount in ['1','0.25']:
    d=doc();d['resources'][0]['spec']['limits']['budget']={'task_usd':amount};add('money-canonical',d)
    b=copy.deepcopy(d);b['resources'][0]['spec']['limits']['budget']['task_usd']=amount+'0' if '.' in amount else amount+'.00';add('money-equivalent',b,d)
d=doc();d['resources'][0]['spec']['domains'][0]['paths']=['src/work'];add('path-canonical',d)
b=copy.deepcopy(d);b['resources'][0]['spec']['domains'][0]['paths']=['src/work/'];add('path-equivalent',b,d)
for text in ['model-한글','model-é','model-e\u0301','model-😀','model-中文','model-𝄞']:
    d=doc();d['resources'][0]['spec']['classes']['standard']['model']=text;add('unicode-sensitive',d)
for value in [1.5,1.0]:
    d=doc();d['resources'][0]['spec']['classes']['standard']['max_turns']=value;add('non-integer-token',None,error='PLG-3004',raw=json.dumps(d))
d=doc();d['resources'][0]['spec']['classes']['standard']['model']=None;add('null',d,error='PLG-3005')
d=doc();d['resources'][0]['spec']['classes']['standard']['model']='x\x00';add('nul',d,error='PLG-8001')
d=doc();raw=json.dumps(d).replace('"model": "m"','"model": "\\ud800"');add('surrogate',None,error='PLG-8001',raw=raw)
d=doc();d['resources'][0]['spec']['control']['allow']=['stop','stop'];add('duplicate-set',d,error='PLG-3110')
assert len(rows)==60,len(rows)
path=ROOT/'conformance/core/ir/snapshot-id/snapshot-id-v1.json';path.parent.mkdir(parents=True,exist_ok=True)
path.write_text(json.dumps({'vectorFormat':1,'set':'snapshot-id','setVersion':'1.0.0','vectors':rows},ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
print(path)
