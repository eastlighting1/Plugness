"""Verify that the nightly sanitizer runner detects a deliberately seeded defect."""
from pathlib import Path
import subprocess,tempfile,json
r=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory(prefix='fuzz-oracle-probe-') as temp:
 root=Path(temp);corpus=root/'corpus';corpus.mkdir();(corpus/'seed').write_bytes(b'A')
 result=subprocess.run(['cargo','+nightly','fuzz','run','fuzz_oracle_probe',str(corpus),'--','-max_total_time=5',f'-artifact_prefix={root}/'],cwd=r/'libfuzzer',capture_output=True,text=True,timeout=180)
 assert result.returncode!=0,'seeded defect was not detected'
 assert 'seeded oracle-control defect' in result.stderr,result.stderr
 assert list(root.glob('crash-*')),'failure did not produce a replay artifact'
 print(json.dumps({'seeded_defect_detected':True,'artifact_produced':True}))
