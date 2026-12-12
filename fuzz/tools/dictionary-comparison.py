"""Measure equal-duration, fixed-seed dictionary/no-dictionary coverage."""
from pathlib import Path
import subprocess,json,re,tempfile,shutil
r=Path(__file__).resolve().parents[1];results=[]
for t in json.loads((r/'targets.json').read_text())['targets']:
 scores=[]
 for with_dict in [False,True]:
  work=tempfile.TemporaryDirectory(prefix='fuzz-dictionary-');seed=Path(work.name)/'corpus';shutil.copytree(r/'corpus'/t,seed)
  args=['cargo','+nightly','fuzz','run',t,str(seed),'--','-max_total_time=60','-timeout=5','-rss_limit_mb=2048','-seed=606']
  if with_dict:args.append(f'-dict={r/"dict"/(t+".dict")}')
  result=subprocess.run(args,cwd=r/'libfuzzer',capture_output=True,text=True,timeout=180,check=True)
  values=re.findall(r'cov:\s*(\d+)',result.stderr);assert values,'no coverage counters emitted';scores.append(int(values[-1]));work.cleanup()
 results.append({'target':t,'without_dictionary':scores[0],'with_dictionary':scores[1]})
 assert scores[1]>=scores[0],results[-1]
(r/'artifacts').mkdir(exist_ok=True)
(r/'artifacts/dictionary-comparison.json').write_text(json.dumps(results,indent=2)+'\n')
print(json.dumps({'targets':len(results),'comparison_passed':True}))
