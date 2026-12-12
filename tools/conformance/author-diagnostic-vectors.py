"""Author one config.explain identity/shape oracle per normative Annex B code.

The runner additionally requires nonempty cause/resolution/example and compares
the complete response across real surfaces. It never captures expected prose.
"""
import json
from pathlib import Path
root=Path(__file__).resolve().parents[2]
errors=json.loads((root/'spec/errors/error-catalog.json').read_text(encoding='utf-8'))['errors']
rows=[{'id':f'diag/{e["code"].lower()}-{i+1:03d}','verifies':['IR-52','NFR-DC-05'],'op':'config.explain','platforms':['any'],'surfaces':['rust','node','python','cli','daemon'],'input':{'code':e['code']},'expect':{'result':{'code':e['code']}},'match':'subset','normalize':[]} for i,e in enumerate(errors)]
path=root/'conformance/core/diag/diag-v1.json';path.parent.mkdir(parents=True,exist_ok=True)
path.write_text(json.dumps({'vectorFormat':1,'set':'diag','setVersion':'1.0.0','vectors':rows},indent=2)+'\n',encoding='utf-8')
print(f'{len(rows)} diagnostic vectors authored')
