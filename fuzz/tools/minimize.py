"""Portable delta minimizer; use cargo fuzz tmin for libFuzzer discoveries."""
import argparse,subprocess,hashlib
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('exe');p.add_argument('target');p.add_argument('input');a=p.parse_args()
root=Path(__file__).resolve().parents[1];data=Path(a.input).read_bytes();scratch=root/'minimize-input.tmp'
def fails(b):
 scratch.write_bytes(b)
 try:return subprocess.run([a.exe,'one',a.target,str(scratch)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=11).returncode!=0
 except subprocess.TimeoutExpired:return True
try:
 assert fails(data),'input does not fail current oracle'
 size=max(1,len(data)//2)
 while size:
  changed=False
  for i in range(0,len(data),size):
   candidate=data[:i]+data[i+size:]
   if fails(candidate):data=candidate;changed=True;break
  if not changed:size//=2
 path=root/'regressions'/a.target/(hashlib.sha256(data).hexdigest()[:12]+'.bin');path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data);print(path)
finally:scratch.unlink(missing_ok=True)
