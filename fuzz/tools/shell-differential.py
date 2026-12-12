"""Compare accepted synthetic literal commands with real parse-only references."""
import argparse,json,subprocess,tempfile,shutil
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('exe');p.add_argument('--count',type=int,default=100000);p.add_argument('--shell',choices=['posix','powershell'],required=True);a=p.parse_args()
def quote(s):return "'"+s.replace("'","'\\''" if a.shell=='posix' else "''")+"'"
commands=[];tokens=[]
for i in range(a.count):
 values=['probe',f'arg{i}', ['space value',"quote'value",'literal$var','semi;colon','pipe|literal','double"quote','back\\slash','unicode-\uD55C\uAE00','', 'dash-value'][i%10]]
 commands.append('probe '+' '.join(quote(s) for s in values[1:]));tokens.append(values)
raw=''.join(json.dumps(s,ensure_ascii=True)+'\n' for s in commands)
result=subprocess.run([a.exe,'shell-lines',a.shell],input=raw,text=True,encoding='utf8',capture_output=True,check=True,timeout=180)
actual=[json.loads(s) for s in result.stdout.splitlines()];assert len(actual)==a.count
for i,(expected,got) in enumerate(zip(tokens,actual)):assert got==expected,(i,expected,got)
if a.shell=='posix':
 dash=shutil.which('dash')
 if not dash:raise SystemExit('missing dash reference: prerequisite not PASS')
 # The first pass parses generated source without executing it. The second
 # executes ONLY printf, with generated quoted literals, never original commands.
 subprocess.run([dash,'-n'],input='\n'.join(commands),text=True,check=True,timeout=120)
 script='\n'.join("printf '%s\\000' "+' '.join(quote(x) for x in v) for v in tokens)
 out=subprocess.run([dash],input=script.encode(),capture_output=True,check=True,timeout=120).stdout
 expected=b''.join(x.encode()+b'\0' for row in tokens for x in row);assert out==expected
else:
 pwsh=shutil.which('pwsh')
 if not pwsh:raise SystemExit('missing PowerShell reference: prerequisite not PASS')
 script=r'''
$ErrorActionPreference='Stop'
while ($null -ne ($line = [Console]::ReadLine())) {
 $source = ConvertFrom-Json -InputObject $line
 $tokens = $null; $errors = $null
 $tree = [System.Management.Automation.Language.Parser]::ParseInput($source, [ref]$tokens, [ref]$errors)
 if ($errors.Count -ne 0) { throw 'reference syntax rejected' }
 $commands = @($tree.FindAll({param($node) $node -is [System.Management.Automation.Language.CommandAst]}, $true))
 if ($commands.Count -ne 1) { throw 'reference expected one command' }
 $values = @($commands[0].CommandElements | ForEach-Object {
  if ($_ -is [System.Management.Automation.Language.StringConstantExpressionAst]) { $_.Value }
  elseif ($_ -is [System.Management.Automation.Language.ExpandableStringExpressionAst] -and $_.NestedExpressions.Count -eq 0) { $_.Value }
  else { throw 'reference encountered nonliteral AST' }
 })
 ConvertTo-Json -InputObject $values -Compress
}
'''
 with tempfile.TemporaryDirectory(prefix='plugness-shell-ref-') as tmp:
  path=Path(tmp)/'reference.ps1';path.write_text(script,encoding='utf8')
  result=subprocess.run([pwsh,'-NoProfile','-File',str(path)],input=raw,text=True,encoding='utf8',capture_output=True,check=True,timeout=240)
 refs=[json.loads(s) for s in result.stdout.splitlines()];assert refs==tokens
print(json.dumps({'shell':a.shell,'generated_commands':a.count,'accepted':len(actual),'reference':'dash syntax plus sandbox-safe literal printf' if a.shell=='posix' else 'PowerShell AST parse-only','passed':True}))
