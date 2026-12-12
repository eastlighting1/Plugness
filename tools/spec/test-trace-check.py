"""Negative controls for coverage accounting; no production behavior claims."""
import importlib.machinery, importlib.util, unittest
from pathlib import Path
loader=importlib.machinery.SourceFileLoader('trace_check',str(Path(__file__).with_name('trace-check')))
spec=importlib.util.spec_from_loader(loader.name,loader)
trace=importlib.util.module_from_spec(spec);loader.exec_module(trace)
class TraceTests(unittest.TestCase):
 def cases(self):return [{'id':f'TC-{area}-{i:03}'} for area,n in [('PHI',112),('NFR',81)] for i in range(1,n+1)]
 def test_complete_inventory(self):trace.validate_cases(self.cases())
 def test_missing_last_case_fails(self):
  with self.assertRaises(ValueError):trace.validate_cases(self.cases()[:-1])
 def test_duplicate_is_not_coverage(self):
  rows=self.cases()
  with self.assertRaises(ValueError):trace.validate_cases(rows+[rows[0]])
 def test_substituted_id_cannot_preserve_count(self):
  rows=self.cases();rows[-1]={'id':'TC-NFR-082'}
  with self.assertRaises(ValueError):trace.validate_cases(rows)
 def test_candidates_do_not_satisfy_gate(self):
  self.assertFalse(trace.gate_passes({'mandatory_gaps':['FR-DEC-02'],'unknown_priority':[],'candidate_artifacts':['suite.rs']}))
 def test_unknown_priority_blocks_gate(self):
  self.assertFalse(trace.gate_passes({'mandatory_gaps':[],'unknown_priority':['FR-DEC-02']}))
 def test_complete_gate(self):self.assertTrue(trace.gate_passes({'mandatory_gaps':[],'unknown_priority':[]}))
 def test_escaped_markdown_pipe(self):
  self.assertEqual(trace.rows('| TC-PHI-005 | curl a \\| sh | A |')[0],[' TC-PHI-005 ',' curl a \\| sh ',' A '])
if __name__=='__main__':unittest.main()
