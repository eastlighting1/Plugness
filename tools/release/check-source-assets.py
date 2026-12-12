"""Verify source archive membership against independently named authored assets."""
import hashlib,json,sys,tarfile
from pathlib import Path
root=Path(__file__).resolve().parents[2]
blueprints={'starter':'assistant','readonly':'explorer','reviewer':'reviewer','code-worker':'coder','net-closed':'offline-worker','shield-basic':'guarded','multi-agent':'agents'}
required=['docs/development/traceability.md','docs/development/test-gaps.md','docs/development/inspections.md','eval/budget.json','eval/score.py']
for preset,name in blueprints.items():required.extend([f'plugness-iac/presets/{preset}/plugness.yaml',f'plugness-iac/presets/{preset}/.plugness/blueprints/{name}.yaml'])
for number in range(1,13):required.extend(f'eval/tasks/EV-{number:02}/{name}' for name in ['task.md','scenario.json','cases.json','score.py'])
with tarfile.open(sys.argv[1]) as archive:
 for path in required:
  stream=archive.extractfile('Implement/'+path)
  if stream is None:raise ValueError('Missing regular source asset: '+path)
  if stream.read()!=(root/path).read_bytes():raise ValueError('Archived asset differs: '+path)
print(json.dumps({'archive':sys.argv[1],'required_assets':len(required),'preset_projects':7,'blueprint_assets':7,'evaluation_tasks':12,'passed':True}))
