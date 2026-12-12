"""Linux nightly harness. Fails closed on missing cargo-fuzz/sanitizer runtime."""
import argparse,json,subprocess
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--seconds',type=int,default=600);p.add_argument('--target');p.add_argument('--without-dictionary',action='store_true');a=p.parse_args()
r=Path(__file__).resolve().parents[1];targets=json.loads((r/'targets.json').read_text())['targets']
if a.target:assert a.target in targets;targets=[a.target]
for t in targets:
 args=['cargo','+nightly','fuzz','run',t,str(r/'corpus'/t),str(r/'regressions'/t),'--',f'-max_total_time={a.seconds}','-timeout=5','-rss_limit_mb=2048','-max_len=4194305',f'-artifact_prefix={r / "artifacts" / t}/']
 (r/'artifacts'/t).mkdir(parents=True,exist_ok=True)
 if not a.without_dictionary:args.append(f'-dict={r / "dict" / (t+".dict")}')
 # libFuzzer prints coverage/feature counters, retained for dictionary comparison.
 subprocess.run(args,cwd=r/'libfuzzer',check=True,timeout=a.seconds+120)
