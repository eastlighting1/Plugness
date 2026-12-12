"""Check target inventory, seed minima, hash names and synthetic-data markers."""
from pathlib import Path
import hashlib,json,re
r=Path(__file__).resolve().parents[1];m=json.loads((r/'targets.json').read_text());counts={}
# Synthetic values are permitted; private keys, service credential shapes and
# configured scanner sentinels are not. This is not a claim of DLP completeness.
secret=re.compile(rb'-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|AKIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{30,}|sk-[A-Za-z0-9]{32,}|TESTSECRET[-:]')
for t in m['targets']:
 assert (r/'libfuzzer/fuzz_targets'/f'{t}.rs').is_file(),t
 d=r/'dict'/f'{t}.dict';assert d.is_file() and d.read_text().strip(),t
 for line in d.read_text().splitlines():assert isinstance(json.loads(line),str)
 files=sorted((r/'corpus'/t).glob('*'));counts[t]=len(files)
 assert len(files)>=m['minimum_seeds'].get(t,1),(t,len(files))
 for p in files+sorted((r/'regressions'/t).glob('*')):
  b=p.read_bytes();assert not secret.search(b),str(p)
  if p.parent.parent.name=='regressions':assert p.stem==hashlib.sha256(b).hexdigest()[:12],str(p)
print(json.dumps({'targets':len(m['targets']),'seed_counts':counts,'passed':True},sort_keys=True))
