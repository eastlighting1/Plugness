import copy,hashlib,importlib.machinery,importlib.util,json,tempfile,unittest
from pathlib import Path
loader=importlib.machinery.SourceFileLoader("gate",str(Path(__file__).with_name("release-gate")));spec=importlib.util.spec_from_loader("gate",loader);m=importlib.util.module_from_spec(spec);loader.exec_module(m)
class Gate(unittest.TestCase):
 def doc(self):return {"schema":"plugness.release-gate/1","gates":[{"id":f"RG-{i:02}","state":"missing","reason":"not run","evidence":[]} for i in range(1,21)]}
 def test_missing_never_passes(self):
  d=self.doc();r=m.evaluate(d);self.assertFalse(r["releasable"]);self.assertEqual(len(r["gates"]),20)
  for row in d["gates"]:row["state"]="green"
  self.assertTrue(all(r["state"]=="missing" for r in m.evaluate(d)["gates"]))
 def test_exact_catalogue(self):
  d=self.doc();d["gates"].pop()
  with self.assertRaises(ValueError):m.evaluate(d)
  d=self.doc();d["gates"][-1]=d["gates"][0]
  with self.assertRaises(ValueError):m.evaluate(d)
 def test_hash_changes_and_traversal(self):
  with tempfile.TemporaryDirectory() as t:
   root=Path(t);p=root/"e.json";p.write_text("{}",encoding="utf-8");item={"path":"e.json","sha256":m.digest(p)}
   inv=root/"inventory.json";inv.write_text(json.dumps({"files":[item]}),encoding="utf-8");stamp={"path":"inventory.json","sha256":m.digest(inv)}
   d=self.doc();d["gates"][0].update(state="green",verifier="unit-tests",complete_scope=True,evidence=[item],source_inventory=stamp)
   self.assertEqual(m.evaluate(d,root)["gates"][0]["state"],"green")
   p.write_text("changed",encoding="utf-8");self.assertEqual(m.evaluate(d,root)["gates"][0]["state"],"red")
   item["path"]="../outside"
   with self.assertRaises(ValueError):m.evaluate(d,root)
 def test_stale_nightly(self):
  with tempfile.TemporaryDirectory() as t:
   root=Path(t);p=root/"e";p.write_text("ok",encoding="utf-8");item={"path":"e","sha256":m.digest(p)}
   d=self.doc();d["gates"][7].update(state="green",verifier="real-host",complete_scope=True,evidence=[item],source_inventory=item,observed_at="2000-01-01T00:00:00Z")
   self.assertEqual(m.evaluate(d,root)["gates"][7]["state"],"missing")
if __name__=="__main__":unittest.main()
