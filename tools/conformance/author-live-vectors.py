"""Author contract expectations; no production output is used as an oracle."""
import json,copy
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2];rows=[]
def add(name,p,value=None,error=None,pending=False):
 rows.append({'id':f'live/{name.replace(chr(95),chr(45))}-{len(rows)+1:02d}','verifies':['VT-CNF-20','RT-LIV-02'],'op':'live.effective','platforms':['any'],'surfaces':['rust','node','python','cli','daemon'],'input':p,'expect':{'error':{'code':'invalid_params','reason':error}} if error else {'result':{'value':value,'approval_pending':pending}},'normalize':[]})
def rules(level):return [{'id':'read','tool':'Read','decide':level}]
cases=[('intersect',['a','b'],['a'],['a','b','c']),('min',20,10,30),('max',20,30,10),('stricter_policy',rules('ask'),rules('deny'),rules('allow')),('enum_order','ask','deny','allow'),('bool_strict',False,True,False),('free','old','new','newer'),('approval','old','new','newer'),('immutable','old','new','newer')]
for kind,start,tight,loose in cases:
 extra={'order':['allow','ask','deny']} if kind=='enum_order' else {'strict':True} if kind=='bool_strict' else {}
 p={'kind':kind,'start':start,**extra};initial='ask' if kind=='stricter_policy' else start
 add(kind+'-absent',p,initial)
 for title,domain,session in [('tighter',tight,None),('equal',start,None),('looser',loose,None),('session-precedence',tight,start),('revert',start,None)]:
  q={**p,'domain':domain};chosen=domain
  if session is not None:q['session']=session;chosen=session
  if kind=='immutable':add(kind+'-'+title,q,error='immutable');continue
  if kind=='approval':add(kind+'-'+title,q,start,pending=chosen!=start);continue
  if kind=='stricter_policy':result=max(['allow','ask','deny'].index('ask'),['allow','ask','deny'].index(chosen[0]['decide']));value=['allow','ask','deny'][result]
  elif kind=='intersect':value=sorted(set(start)&set(chosen))
  elif kind=='min':value=min(start,chosen)
  elif kind=='max':value=max(start,chosen)
  elif kind=='enum_order':value=['allow','ask','deny'][max(['allow','ask','deny'].index(start),['allow','ask','deny'].index(chosen))]
  elif kind=='bool_strict':value=start or chosen
  else:value=chosen
  add(kind+'-'+title,q,value)
ir={'irVersion':'plugness.dev/ir/v1alpha1','frontend':{'name':'ir','version':'0.1.0','binarySha256':'a'*64},'inputs':[],'resources':[
 {'kind':'Project','name':'demo','spec':{'domains':[{'id':'default'}],'classes':{'standard':{'model':'m','max_turns':20}}}},
 {'kind':'Blueprint','name':'main','spec':{'instructions':'Work','tools':['Read'],'shield':[],'domains':['default']}}]}
def step(key,value,scope='domain'):return {'method':'live.set','params':{'scope':scope,**({'id':'session'} if scope=='session' else {}),'key_path':key,'value':value}}
def sequence(name,steps,expect):
 rows.append({'id':f'live/{name.replace(chr(95),chr(45))}-{len(rows)+1:02d}','verifies':['VT-CNF-20','RT-LIV-24'],'op':'live.set','platforms':['any'],'surfaces':['rust','node','python','cli','daemon'],'input':{'ir':ir,'steps':steps},'expect':{'result':{'steps':expect}},'match':'subset','normalize':['rand']})
for n in range(1,7):
 steps=[step('Project/demo:spec.classes.standard.max_turns',20-i,'domain' if i%2 else 'session') for i in range(n)]
 sequence('revision-'+str(n),steps,[{'result':{'revision':i+1,'effective':20-i}} for i in range(n)])
for key,value in [('Project/demo:spec.classes.standard.max_turns',21),('Blueprint/main:spec.tools',['Read','Write']),('Blueprint/main:spec.fence.fs','read_only')]:
 reason='relaxation_beyond_start' if 'max_turns' in key else 'immutable_field'
 sequence('reject-boundary',[step(key,value)],[{'error':reason}])
sequence('revert-within-start',[step('Project/demo:spec.classes.standard.max_turns',10),step('Project/demo:spec.classes.standard.max_turns',15)],[{'result':{'revision':1,'effective':10}},{'result':{'revision':2,'effective':15}}])
sequence('reject-does-not-increment',[step('Project/demo:spec.classes.standard.max_turns',21),step('Project/demo:spec.classes.standard.max_turns',10)],[{'error':'relaxation_beyond_start'},{'result':{'revision':1}}])
sequence('free-change',[step('Project/demo:spec.approvals.timeout','2m')],[{'result':{'revision':1,'effective':'2m'}}])
pending=step('Project/demo:spec.classes.standard.model','other')
sequence('approval-required',[pending],[{'result':{'approval_required':True,'applied':False}}])
approved=copy.deepcopy(pending);approved['params']['approval_id']='$last'
sequence('approval-authorized',[pending,{'method':'fixture.approve_last','params':{}},approved],[{'result':{'approval_required':True,'applied':False}},{'result':{'approved':True}},{'result':{'revision':1,'effective':'other'}}])
corrupt={'method':'fixture.corrupt_live','params':{}}
sequence('corrupt-file',[corrupt,{'method':'live.get','params':{'scope':'domain'}}],[{'result':{'corrupted':True}},{'error':'integrity_error'}])
sequence('recover-from-history',[step('Project/demo:spec.classes.standard.max_turns',10),corrupt,{'method':'live.get','params':{'scope':'domain'}}],[{'result':{'revision':1}},{'result':{'corrupted':True}},{'result':{'revision':1,'values':{'Project/demo:spec.classes.standard.max_turns':10}}}])
# Annex F subset compares arrays whole. Author every step result from the
# operation contract, including previous scope value and apply point.
for row in rows:
 if row['op']!='live.set':continue
 state={}
 for step,expected in zip(row['input']['steps'],row['expect']['result']['steps']):
  result=expected.get('result')
  if result is None:continue
  params=step['params']
  if result.get('approval_required'):result['request_id']='<RAND>'
  elif step['method']=='live.set':
   key=(params['scope'],params.get('id'),params['key_path'])
   result['previous']=state.get(key)
   result['effective']=params['value']
   result['applied_at_point']='P1' if 'approvals.timeout' in params['key_path'] else 'P2'
   state[key]=params['value']
  elif step['method']=='live.get':result['effective']=copy.deepcopy(result['values'])
 row['match']='exact'
assert len(rows)==70,len(rows)
path=ROOT/'conformance/core/live/live-v1.json';path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps({'vectorFormat':1,'set':'live','setVersion':'1.0.0','vectors':rows},ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
print(path)
