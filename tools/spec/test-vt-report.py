import importlib.util,unittest
from pathlib import Path
spec=importlib.util.spec_from_file_location('vt',Path(__file__).with_name('vt-report.py'));m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
GOOD="""Running tests/example.rs (target/debug/deps/example-123abc)
running 2 tests
test a ... ok
test b ... ignored, needs native host
test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 1.50s
"""
class Collector(unittest.TestCase):
 def test_preserves_names_unknown_metadata_and_ignored(self):
  r=m.validate(m.collect(GOOD,'linux-x64',0));self.assertEqual(r['collection_state'],'complete');self.assertEqual(r['counts'],{'pass':1,'fail':0,'ignored':1});self.assertEqual(r['tests'][1]['ignore_reason'],'needs native host');self.assertEqual(r['tests'][0]['requirements'],[]);self.assertIsNone(r['tests'][0]['duration_ms']);self.assertEqual(r['suite_summaries'][0]['summary']['duration_ms'],1500)
 def test_missing_exit_code_cannot_pass(self):self.assertEqual(m.collect(GOOD,'linux-x64')['collection_state'],'incomplete')
 def test_truncated_tail_cannot_pass(self):self.assertEqual(m.collect(GOOD+'Running tests/later.rs (target/debug/deps/later-123abc)\n','linux-x64',0)['collection_state'],'incomplete')
 def test_failed_result_and_wrapper_are_preserved(self):
  bad=GOOD.replace('test a ... ok','test a ... FAILED').replace('ok. 1 passed; 0 failed','FAILED. 0 passed; 1 failed');r=m.collect(bad,'linux-x64',101);self.assertEqual(r['collection_state'],'failed');self.assertEqual(r['counts']['fail'],1)
 def test_counts_must_match_named_tests(self):self.assertEqual(m.collect(GOOD.replace('1 passed;','2 passed;'),'linux-x64',0)['collection_state'],'incomplete')
 def test_duplicate_named_results_are_not_extra_coverage(self):self.assertEqual(m.collect(GOOD.replace('test a ... ok','test a ... ok\ntest a ... ok'),'linux-x64',0)['collection_state'],'incomplete')
 def test_timing_is_only_observed(self):
  r=m.collect(GOOD.replace('test a ... ok','test a ... ok <0.012s>'),'linux-x64',0);self.assertEqual(r['tests'][0]['duration_ms'],12)
 def test_should_panic_name_kept(self):
  r=m.collect(GOOD.replace('test a ... ok','test a - should panic ... ok'),'linux-x64',0);self.assertEqual(r['tests'][0]['name'],'a');self.assertTrue(r['tests'][0]['should_panic'])
 def test_exact_source_disambiguation(self):
  idx={'a':[{'path':'crates/c/tests/example.rs','line':2,'requirements':['FR-POL-01'],'sha256':'0'*64},{'path':'crates/c/tests/other.rs','line':2,'requirements':['FR-POL-02'],'sha256':'0'*64}]}
  self.assertEqual(m.collect(GOOD,'linux-x64',0,idx)['tests'][0]['requirements'],['FR-POL-01'])
 def test_schema_rejects_fabricated_durations_and_ids(self):
  r=m.collect(GOOD,'linux-x64',0);r['tests'][0]['duration_ms']=-1
  with self.assertRaises(ValueError):m.validate(r)
  r=m.collect(GOOD,'linux-x64',0);r['tests'][0]['requirements']=['TC-PHI-001']
  with self.assertRaises(ValueError):m.validate(r)
 def test_merge_replaces_only_exact_test_and_retains_failed_run(self):
  bad=GOOD.replace('test a ... ok','test a ... FAILED').replace('ok. 1 passed; 0 failed','FAILED. 0 passed; 1 failed')
  first=m.collect(bad,'linux-x64',101);rerun=m.collect(GOOD.replace('example-123abc','example-123abc99'),'linux-x64',0)
  merged=m.aggregate([first,rerun]);self.assertEqual(merged['runs'][0]['collection_state'],'failed');self.assertEqual(merged['effective_counts']['fail'],1)
  merged=m.aggregate([first,m.collect(GOOD,'linux-x64',0)]);self.assertEqual(merged['effective_counts'],{'pass':1,'fail':0,'ignored':1});self.assertEqual(len(merged['superseded']),2)
 def test_merge_never_hides_incomplete_log(self):
  with self.assertRaises(ValueError):m.aggregate([m.collect(GOOD,'linux-x64')])
 def test_schema_counts_and_false_complete_are_rejected(self):
  r=m.collect(GOOD,'linux-x64',0);r['counts']['pass']=2
  with self.assertRaises(ValueError):m.validate(r)
  r=m.collect(GOOD,'linux-x64',0);r['wrapper_exit_code']=1
  with self.assertRaises(ValueError):m.validate(r)
if __name__=='__main__':unittest.main()
