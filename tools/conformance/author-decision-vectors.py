"""Explicit Annex F decision fixture authoring; never queries production output."""
import json
from pathlib import Path
rows=[]
def add(category,case,decision='allow',**fixture):
    ordinal=sum(v['input']['category']==category for v in rows)+1
    rows.append({'id':f'decision/{category}-{ordinal:03d}','verifies':['VT-CNF-15','FR-DEC-08'],'op':'hook.decide','platforms':['any'],'surfaces':['rust','node','python','cli','daemon','hook'],'input':{'category':category,'case':case,**fixture},'expect':{'result':{'decision':decision}},'match':'subset','normalize':[]})
for case,decision,scope,clear in [('session-stop','deny','session',False),('domain-stop','deny','domain',False),('stop-reset-rejected','deny','session',True),('stop-before-no-rule','deny','domain',False)]:add('stage0',case,decision,stop_scope=scope,clear=clear,no_rule=case=='stop-before-no-rule')
for case in ['snapshot-missing','snapshot-corrupt','source-stale','domain-mismatch','attach-missing','valid-pin']:add('stage1',case,'allow' if case=='valid-pin' else 'deny')
for case in ['absent-tool','extra-host-tool','missing-host-tool','exact-tool','case-sensitive-tool','sub-role-tool','read-only-read','read-only-write','workcell-write','outside-write','paths-included','paths-excluded','shell-off','shell-unobserved']:
    add('port-fence',case,'allow' if case in ['exact-tool','read-only-read','workcell-write','paths-included'] else 'deny')
for case in ['start-off','start-on','live-off','live-on-within-start','live-cannot-enable','non-web-tool']:add('web',case,'allow' if case in ['start-on','live-on-within-start','non-web-tool'] else 'deny')
for case in ['allowed-edge','missing-edge','depth-at-limit','depth-over-limit','cycle','target-absent','domain-forbidden','subtask-allowed']:add('delegation',case,'allow' if case in ['allowed-edge','depth-at-limit','subtask-allowed'] else 'deny')
posix=['echo hello','echo "hello world"',"echo 'hello world'",'echo hello\\ world','echo\thello','  echo hello  ','echo a b','echo','echo ./a','echo --flag','echo a\\;b','echo "a;b"',"echo 'a|b'",'echo "a&b"','echo a\\|b','echo \\"quoted\\"','echo 慣','echo a/b','echo -- x','echo a:b','echo a; echo b','echo a && echo b','echo a || echo b','echo a | cat','echo $(id)','echo `id`','echo $HOME','echo > file','echo < file','echo *']
powershell=['Write-Output hello','Write-Output "hello world"',"Write-Output 'hello world'",'Write-Output hello` world','Write-Output\thello','  Write-Output hello  ','Write-Output a b','Write-Output','Write-Output ./a','Write-Output --flag','Write-Output "a;b"',"Write-Output 'a|b'",'Write-Output 慣','Write-Output a/b','Write-Output a:b','Write-Output a; Write-Output b','Write-Output $env:HOME','Write-Output $(Get-Item x)','Write-Output a | Out-File x','Write-Output > file']
cmd=['echo hello','echo "hello world"','echo hello^ world','echo\thello','echo a b','echo ./a','echo a^&b','echo %PATH%','echo a & echo b','echo > file']
for category,commands,program in [('posix-argv',posix,'echo'),('powershell-argv',powershell,'Write-Output'),('cmd-argv',cmd,'echo')]:
    for command in commands:
        unsupported=any(x in command for x in ['$','`id`',' > ',' < ',' | ',' && ',' || ','; echo','; Write',' & echo','%PATH%']) or command.endswith(' *') or (category=='cmd-argv' and '^' in command)
        add(category,command,'ask' if unsupported else 'allow',tool='Bash',command=command,condition={'argv':[program,'**']},fallback='ask',requires_invocation_guard=True)
paths=[('within-root','input.txt',{'within':'workcell'},'allow'),('within-dot','input.txt',{'within':'./'},'allow'),('project-root-excludes-workcell-subdirectory','src/a.txt',{'within':'./src'},'deny'),('outside-parent','../outside.txt',{'within':'workcell'},'deny'),('dot-parent','src/../input.txt',{'within':'workcell'},'allow'),('glob-root','input.txt',{'glob':['*.txt']},'allow'),('glob-recursive','src/a.txt',{'glob':['**/*.txt']},'allow'),('glob-miss','src/a.bin',{'glob':['**/*.txt']},'deny'),('missing-path','missing.txt',{'within':'workcell'},'allow'),('symlink-in','link-in/a.txt',{'within':'workcell'},'allow'),('symlink-out','link-out/a.txt',{'within':'workcell'},'deny'),('junction-in','junction-in/a.txt',{'within':'workcell'},'allow'),('junction-out','junction-out/a.txt',{'within':'workcell'},'deny'),('reserved-name','CON',{'within':'workcell'},'deny'),('case-path','INPUT.TXT',{'glob':['input.txt']},'allow'),('multiple-paths','input.txt',{'glob':['*.txt','*.md']},'allow')]
for case,path,condition,decision in paths:add('path',case,decision,path=path,condition={'path':condition},platform_sensitive=case in ['reserved-name','case-path','junction-in','junction-out'])
for url,condition,decision in [('https://example.com/a',{'host':{'equals':'example.com'}},'allow'),('https://other.com/a',{'host':{'equals':'example.com'}},'deny'),('HTTPS://EXAMPLE.COM/a',{'host':{'equals':'example.com'}},'allow'),('https://api.example.com/a',{'host':{'glob':'*.example.com'}},'allow'),('https://example.com:443/a',{'port':{'equals':443}},'allow'),('https://example.com/a',{'scheme':{'equals':'http'}},'deny'),('https://example.com/a',{'path':{'glob':'/a*'}},'allow'),('https://example.com/private',{'path':{'glob':'/public/**'}},'deny'),('not-a-url',{'host':{'equals':'example.com'}},'deny'),('https://example.com/a?x=1',{'path':{'equals':'/a'}},'allow')]:add('url',url,decision,url=url,condition={'url':condition})
for operand,matcher,decision in [('yes',{'equals':'yes'},'allow'),('no',{'equals':'yes'},'deny'),(7,{'equals':7},'allow'),(True,{'equals':True},'allow'),('one',{'in':['one','two']},'allow'),('file.md',{'glob':'*.md'},'allow'),('abc',{'matches':'^a.*c$'},'allow'),(None,{'equals':'yes'},'deny')]:add('arg',str(operand),decision,input={} if operand is None else {'value':operand},condition={'arg':{'pointer':'/value',**matcher}})
# RS-POLICY-20: a missing arg is False; use missing path extractor for Unknown (RS-POLICY-27).
t={'arg':{'pointer':'/value','equals':'yes'}};f={'arg':{'pointer':'/value','equals':'no'}};u={'path':{'within':'workcell'}}
for name,condition,decision in [('all-tt',{'all':[t,t]},'allow'),('all-tf',{'all':[t,f]},'deny'),('all-tu',{'all':[t,u]},'deny'),('all-fu',{'all':[f,u]},'deny'),('any-tf',{'any':[t,f]},'allow'),('any-fu',{'any':[f,u]},'deny'),('any-tu',{'any':[t,u]},'allow'),('any-ff',{'any':[f,f]},'deny'),('not-t',{'not':t},'deny'),('not-f',{'not':f},'allow'),('not-u',{'not':u},'deny'),('nested',{'all':[{'any':[f,t]},{'not':f}]},'allow')]:add('boolean',name,decision,input={'value':'yes'},condition=condition)
for start in ['allow','ask','deny']:
 for live in ['allow','ask','deny']:add('live-strictness',start+'-'+live,max([start,live],key=['allow','ask','deny'].index),start=start,live=live)
add('live-strictness','override-absent','allow',start='allow')
for case in ['timeout','crash','malformed','stricter-deny','stricter-ask','relax-attempt','missing-result','allow-unchanged']:add('extension',case,'ask' if case=='stricter-ask' else 'allow' if case=='allow-unchanged' else 'deny')
for flag in ['mark','ask','deny']:
 for effect in ['read','write']:add('shield',flag+'-'+effect,'allow' if flag=='mark' or effect=='read' else flag,flag=flag,effect=effect)
for case in ['invalid-envelope','missing-tool','missing-input','missing-session','unknown-event','invalid-snapshot','stale-snapshot','corrupt-live','unreadable-live','trail-failure','unattached','unknown-domain']:add('error-matrix',case,'deny')
for field in ['domain-session-task','snapshot-id','rule-id','live-revision','stage-order','committed-trail']:add('record',field,'allow',record_assertion=field)
# Native filesystem semantics are explicit per OS, never inferred by the runner.
for row in list(rows):
    if row['input']['category']=='path' and row['input'].get('platform_sensitive'):
        row['platforms']=['windows']
        fixture={k:v for k,v in row['input'].items() if k not in ['category','case']}
        case=row['input']['case']
        alternate={'reserved-name':'reserved-name-posix','case-path':'case-path-posix','junction-in':'directory-link-in','junction-out':'directory-link-out'}[case]
        expected={'reserved-name':'allow','case-path':'deny'}.get(case,row['expect']['result']['decision'])
        add('path',alternate,expected,**fixture)
        rows[-1]['platforms']=['linux']
p=Path(__file__).resolve().parents[2]/'conformance/core/decision/pipeline-v1.json'
p.write_text(json.dumps({'vectorFormat':1,'set':'decision','setVersion':'1.0.0','vectors':rows},indent=2,ensure_ascii=False)+'\n',encoding='utf-8')
