import importlib.util, unittest
from pathlib import Path
spec=importlib.util.spec_from_file_location("perf",Path(__file__).with_name("m7-performance.py")); m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
class Performance(unittest.TestCase):
 def test_known_thousand(self):
  r=m.summarize(list(range(1,1001))); self.assertEqual([r[k] for k in ("p50","p95","p99","max")],[500,950,990,1000]); self.assertEqual(r,m.summarize(list(range(1,1001)))); self.assertLess(r["p95_ci95"][0],950);self.assertGreater(r["p95_ci95"][1],950)
 def test_seven_and_warmup(self):
  r=m.summarize([3,1,4,1,5,9,2]);self.assertEqual((r["p50"],r["p95"]),(3,9))
  self.assertEqual(len(m.discard_warmup(list(range(1500)))),1350)
  self.assertEqual(len(m.discard_warmup(list(range(800)))),700)
 def test_every_missing_environment_field(self):
  env={k:"recorded" for k in m.FIELDS}
  row={"case":"test","state":"warm","unit":"ms","warmup":100,"samples":[1]}
  self.assertFalse(m.report([row],env)["qualified_reference_run"])
  for field in m.FIELDS:
   bad=dict(env);del bad[field]
   with self.assertRaisesRegex(ValueError,field):m.report([row],bad)
 def test_invalid_and_constant(self):
  for a in ([],[float("nan")],[-1],[True]):
   with self.assertRaises(ValueError):m.summarize(a)
  self.assertEqual(m.summarize([7]*1000)["p95_ci95"],[7,7])
 def test_two_night_slowdown_and_identity(self):
  def r(v):return {"environment":{"runner_class":"rig-a","build_profile":"release"},"results":[{"case":"decide","state":"warm","unit":"ns","p95":v}]}
  self.assertEqual(m.regress(r(100),r(126),r(126))["failed"],["decide"])
  self.assertFalse(m.regress(r(100),r(125),r(126))["failed"])
  self.assertFalse(m.regress(r(100),r(126),r(125))["failed"])
  bad=r(100);bad["environment"]["runner_class"]="other"
  with self.assertRaises(ValueError):m.regress(bad,r(126),r(126))
 def test_bad_nightly_data_and_dates(self):
  def r(v,day,run):return {"environment":{"runner_class":"rig","build_profile":"release"},"run_date":day,"run_id":run,"results":[{"case":"x","state":"warm","unit":"ns","p95":v}]}
  b=r(100,"2026-11-29","base");p=r(130,"2026-11-30","a");c=r(130,"2026-12-01","b")
  self.assertTrue(m.regress(b,p,c)["qualified_nightly_verdict"])
  for value in (float("nan"),-1,True):
   bad=r(value,"2026-12-01","b")
   with self.assertRaises(ValueError):m.regress(b,p,bad)
  bad=r(130,"2026-12-02","c")
  with self.assertRaises(ValueError):m.regress(b,p,bad)
  bad=r(130,"2026-12-01","b");bad["results"]*=2
  with self.assertRaises(ValueError):m.regress(b,p,bad)
 def test_qualification_is_not_invented(self):
  env={k:"unknown" for k in m.FIELDS};env.update(dedicated=False,other_load=True,build_profile="development")
  row={"case":"test","state":"warm","unit":"ms","warmup":100,"samples":[2]*100,"target_ms":1}
  r=m.report([row],env);self.assertFalse(r["qualified_reference_run"]);self.assertEqual(r["results"][0]["target_status"],"missed")
  with self.assertRaises(ValueError):m.report([row],{})
  row["warmup"]=0
  with self.assertRaises(ValueError):m.report([row],env)
if __name__=="__main__":unittest.main()
