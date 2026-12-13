"""Regression: authored hidden preset/config fixtures must survive source packaging."""
import hashlib, importlib.machinery, importlib.util, json, tarfile, unittest
from pathlib import Path
loader=importlib.machinery.SourceFileLoader('distribution',str(Path(__file__).with_name('source-distribution.py')));spec=importlib.util.spec_from_loader(loader.name,loader);m=importlib.util.module_from_spec(spec);loader.exec_module(m)
class Distribution(unittest.TestCase):
 def test_all_authored_preset_assets_included(self):
  selected={p.relative_to(m.ROOT).as_posix() for p in m.sources()}
  assets=[p for p in (m.ROOT/'plugness-iac/presets').rglob('*') if p.is_file()]
  self.assertEqual(len(assets),14)
  self.assertEqual(sum('.plugness/blueprints/' in p.relative_to(m.ROOT).as_posix() for p in assets),7)
  for asset in assets:self.assertIn(asset.relative_to(m.ROOT).as_posix(),selected)
 def test_authored_documentation_and_evaluation_inputs_included(self):
  selected={p.relative_to(m.ROOT).as_posix() for p in m.sources()}
  for name in ['docs/development/traceability.md','docs/development/test-gaps.md','docs/development/inspections.md','eval/budget.json','eval/score.py','eval/tasks/EV-01/task.md']:self.assertIn(name,selected)
 def test_only_build_cache_directories_excluded(self):
  selected=[p.relative_to(m.ROOT).as_posix() for p in m.sources()]
  self.assertFalse(any('/target/' in p or '/target-linux/' in p or '__pycache__/' in p for p in selected))
  self.assertTrue(any('/.plugness/' in p for p in selected))
 def test_relocated_docs_and_packaging_entrypoints_included(self):
  selected={p.relative_to(m.ROOT).as_posix() for p in m.sources()}
  for name in ['README.md','.gitignore','docs/README.md','docs/design/SRS.md','docs/history/WBS.md',
               'docs/design/SRS-Annexes/B-ir-and-resource-specification.md',
               'docs/design/contracts/frontend-lock.md','docs/reference/cli-and-schema.md','docs/design/rfcs/README.md',
               'docs/development/testing/Test-Cases.md','docs/development/testing/Ecosystem/Test-Cases.md',
               'docs/reference/agent-ecosystem.md','bindings/python/plugness/pyproject.toml',
               'bindings/python/plugness-core/pyproject.toml',
               'bindings/node/package.json']:
   self.assertIn(name,selected)
  self.assertFalse(any(p.startswith(('dist/','artifacts/','Test/.runs/','guides/','SRS-Annexes/')) for p in selected))
if __name__=='__main__':unittest.main()
