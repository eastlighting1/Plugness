"""Deterministically materialize synthetic seeds; preserve regression discoveries."""
from pathlib import Path
import hashlib,json
ROOT=Path(__file__).resolve().parents[1];IMP=ROOT.parent
TARGETS=['yaml','turtle','ir','sh_posix','sh_ps','sh_cmd','rpc_frontend','rpc_ipc','rpc_codex','rpc_ext','hook_stdin','glob','regex','path','url','brief','live']
def put(t,n,s):
 p=ROOT/'corpus'/('fuzz_'+t)/n;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(s.encode() if isinstance(s,str) else s)
def copy(t,folder,pattern):
 for p in sorted(folder.rglob(pattern)):put(t,hashlib.sha256(str(p.relative_to(IMP)).encode()).hexdigest()[:12]+'-'+p.name,p.read_bytes())
for t in TARGETS:(ROOT/'regressions'/('fuzz_'+t)).mkdir(parents=True,exist_ok=True)
copy('yaml',IMP/'plugness-iac/corpus/syntax','*.yaml');copy('turtle',IMP/'conformance/onto','*.ttl');copy('ir',IMP/'conformance/core/m0','*.json')
put('yaml','minimal.yaml','a: 1\n');put('turtle','minimal.ttl','<https://example.test/a> <https://example.test/p> "x" .')
for t in ['yaml','turtle']:
 for n in [1048576,1048577]:put(t,f'bytes-{n}',b'#'+b'x'*(n-1))
for n in [24,25,64,65]:put('yaml',f'depth-{n}','['*n+'0'+']'*n)
for n in [100000,100001]:
 groups=[];left=n-1
 while left>0:
  take=min(left-1,8000)
  if take<0:break
  groups.append('['+','.join('0' for _ in range(take))+']');left-=take+1
 put('yaml',f'nodes-{n}','['+','.join(groups)+']')
for n in [32,33,64,65]:put('turtle',f'depth-{n}','<https://example.test/a> <https://example.test/p> '+'('*n+'"x"'+')'*n+' .')
for n in [4096,4097]:put('turtle',f'list-{n}','<https://example.test/a> <https://example.test/p> ('+' '.join('"x"' for _ in range(n))+') .')
for n in [131072,131073]:put('turtle',f'literal-{n}','<https://example.test/a> <https://example.test/p> "'+'x'*n+'" .')
for n in [4194304,4194305]:put('turtle',f'bytes-{n}',b'#'+b'x'*(n-1))
for t in ['sh_posix','sh_ps','sh_cmd']:
 for i in range(100):
  token=['plain','two words','path/file','123','unicode-\uD55C\uAE00'][i%5];q='"' if t=='sh_cmd' else "'"
  put(t,f'decision-{i:03}',f'echo {q}{token}{q} arg{i}')
 for i,s in enumerate(['echo a; exit','echo a | b','echo $(id)','echo `id`','echo %VAR%','echo !VAR!','echo x && b','echo x > file','echo "unterminated','Invoke-Expression "x"','iex x','echo { x }','echo x ^ y']):put(t,f'unsupported-{i}',s)
 for n in [65536,65537]:put(t,f'bytes-{n}','x'*n)
 for n in [4096,4097]:put(t,f'tokens-{n}',' '.join('x' for _ in range(n)))
def strings(v):
 if isinstance(v,dict):
  for k,x in v.items():
   if k in ('method','name','operation') and isinstance(x,str):yield x
   yield from strings(x)
 elif isinstance(v,list):
  for x in v:yield from strings(x)
methods=sorted(set(strings(json.loads((IMP/'spec/api/api-operation-list.json').read_text(encoding='utf8')))))
methods+=['initialize','compile','query','handshake','shutdown','thread/start','thread/resume','turn/start','turn/interrupt','evaluate','classify','scan','check']
for t in ['rpc_frontend','rpc_ipc','rpc_codex','rpc_ext']:
 for i,m in enumerate(methods):
  v={'id':7,'method':m,'params':{}}
  if t!='rpc_codex':v['jsonrpc']='2.0'
  put(t,f'method-{i:03}',json.dumps(v)+'\n')
 for name,v in [('result',{'id':7,'result':{}}),('notification',{'method':'initialized','params':{}}),('error',{'id':7,'error':{'code':-32600,'message':'synthetic','data':{'reason':'synthetic'}}})]:
  if t!='rpc_codex':v['jsonrpc']='2.0'
  put(t,name,json.dumps(v)+'\n')
 put(t,'duplicate','{"id":7,"id":8,"result":null}\n');put(t,'over-1mib',b' '*1048577);put(t,'depth-65','['*65+'0'+']'*65+'\n')
for e in ['PreToolUse','PostToolUse','Stop']:put('hook_stdin',e,json.dumps({'session_id':'synthetic','hook_event_name':e,'tool_name':'Read','tool_input':{'path':'src/a'}}))
put('hook_stdin','over-limit',b' '*1048577);put('hook_stdin','duplicate','{"tool_name":"Read","tool_name":"Write"}')
sets={
'glob':['src/**\nsrc/a/b','a?b\nacb','abc\nabc','a*b\na/b','**\na/b','src/[a]\nsrc/a'],
'regex':['(a+)+$\naaaaaaaaaaaaaaaaa!','a{1001}\na','(?=a)\na','a{1000}\na','[a-z]+\nabc','['+'a'*1024+'\na'],
'path':['.','src/a','src/a/','../x','/x','C:/x','con.txt','a/../b','a\\b','a'*240,'a'*241],
'url':['https://example.test/a','HTTPS://B\u00dcCHER.Example.:443/%ED%95%9C','not a url','file:///etc/passwd','https://user:password@example.test/','http://127.0.0.1/','https://example.test/%GG'],
'brief':['hello','{{ name }}','{% for x in items %}{{ x }}{% endfor %}','{{ code() }}','{{ name | unknown }}','{% include "x" %}','x'*8192,'x'*8193],
'live':['{}','null','{"values":{},"values":{}}','{"plugness_live":2}','[']}
for t,values in sets.items():
 for i,s in enumerate(values):put(t,str(i),s)
put('live','valid',json.dumps({'plugness_live':1,'scope':{'domain':'main','session':None},'revision':1,'updated':0,'sha256':hashlib.sha256(b'{}').hexdigest(),'values':{},'approvals':{}}))
dicts={'yaml':['---',': ','[',']','&a','*a','!!str','<<:'],'turtle':['@prefix','@base','<','>','_:',';','(',')','^^','owl:'],'sh_posix':["'",'"','\\','$(','&&','||',';'],'sh_ps':["'",'"','`','$(','Invoke-Expression','|','{'],'sh_cmd':['"','^','%VAR%','!VAR!','&&','|'],'glob':['*','**','?','/'],'regex':['(a+)+','{1000}','{1001}','^','$'],'path':['../','/','\\','CON','AUX'],'url':['https://','http://','%2f','xn--','@'],'brief':['{{','}}','{%','%}','for','if']}
(ROOT/'dict').mkdir(exist_ok=True)
for t in TARGETS:
 tokens=dicts.get(t,['"jsonrpc"','"id"','"method"','"params"','"result"','"error"','null','{','}'])
 (ROOT/'dict'/('fuzz_'+t+'.dict')).write_text('\n'.join(json.dumps(x) for x in tokens)+'\n',encoding='utf8')
print(json.dumps({t:len(list((ROOT/'corpus'/('fuzz_'+t)).iterdir())) for t in TARGETS},sort_keys=True))
