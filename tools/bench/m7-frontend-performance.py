"""Real CLI/FEP sampling on both frontends. All fixtures remain reviewable.
Environment qualification is separate; new-process samples with warm disk caches
must not be described as cold. --cold-wait implements the 60-second quiet rule.
"""
import argparse,json,subprocess,tempfile,time,os,copy
from pathlib import Path
BASE=Path(__file__).resolve().parents[2]
def main():
 p=argparse.ArgumentParser();p.add_argument("bundle",type=Path);p.add_argument("--samples",type=int,default=20);p.add_argument("--warmup",type=int,default=100);p.add_argument("--cold-wait",action="store_true");p.add_argument("--output",type=Path,required=True);p.add_argument("--pilot",action="store_true");p.add_argument("--scenario",action="append");a=p.parse_args()
 assert a.samples>0 and a.warmup>0
 if not a.pilot:assert a.warmup>=max(100,a.samples//10)
 bundle=a.bundle.resolve();suffix=".exe" if os.name=="nt" else "";core=bundle/("plugness"+suffix)
 (BASE/"target").mkdir(exist_ok=True);work=Path(tempfile.mkdtemp(prefix="m7-frontend-perf-",dir=BASE/"target"))
 def run(exe,args,cwd,input=None):
  r=subprocess.run([str(exe),*args],cwd=cwd,input=input,capture_output=True,encoding="utf-8",timeout=90)
  if r.returncode:
   try:pending=json.loads(r.stdout).get("data",{}).get("reason")=="validation evidence incomplete"
   except ValueError:pending=False
   if not ("validate" in args and pending):raise RuntimeError(r.stdout+"\n"+r.stderr)
  return r.stdout
 def fep(lang,method,params,root):
  req=[{"jsonrpc":"2.0","id":1,"method":"handshake","params":{"protocol":1,"irVersions":["plugness.dev/ir/v1alpha1"],"core":{"name":"plugness","version":"0.1.0"}}},{"jsonrpc":"2.0","id":2,"method":method,"params":params}]
  rows=run(bundle/("plugness-frontend-"+lang+suffix),[],root,"\n".join(map(json.dumps,req))+"\n").splitlines();r=json.loads(rows[1])
  if "error" in r:raise RuntimeError(str(r))
  return r["result"]
 source=work/"seed";source.mkdir();run(core,["--root",str(source),"init","--frontend","yaml","--preset","code-worker"],source)
 ir=fep("yaml","compile",{"root":str(source)},source)["ir"]
 extra={"Brief":{"template":"Review documents."},"Check":{"schema":{"type":"object"}},"Connector":{"type":"command","tools":[{"name":"run","description":"fixture","returns":["stdout"],"input":{"type":"object"},"argv":["echo"]}]},"Egress":{"allow":[],"ports":[]},"Routes":{"intent":{"task_types":{"review":"coder"}}},"Budget":{"limits":{"session_usd":"1"},"pricing":{"version":"v1","models":{"m":{"input_per_mtok":"1","output_per_mtok":"2"}}}},"Operations":{"dispatch":{"max_concurrent":2}},"Knowledge":{"sources":[{"id":"files","paths":["**"],"exclude":[]}]},"Cache":{"task_types":["review"],"ttl":"1h"},"Watch":{"export":{"otlp":{"enabled":False}}}}
 all_ir=copy.deepcopy(ir)
 for kind,spec in extra.items():all_ir["resources"].append({"kind":kind,"name":"sample","spec":spec,"origin":{"spec":{"layer":"project","source":"plugness.yaml","line":1,"column":1}}})
 large=copy.deepcopy(all_ir)
 while len(large["resources"])<200:
  large["resources"].append({"kind":"Shield","name":"padding-"+str(len(large["resources"])),"spec":{"on_flag":"mark"},"origin":{"spec":{"layer":"project","source":"plugness.yaml","line":1,"column":1}}})
 rows=[]
 for scenario,document in [("code-worker-basic",ir),("all-kinds",all_ir),("100-file",large)]:
  if a.scenario and scenario not in a.scenario:continue
  for lang in ("yaml","onto"):
   root=work/(scenario+"-"+lang);root.mkdir()
   exported=fep(lang,"export",{"ir":document},root)["files"]
   if scenario=="100-file":
    main="plugness.yaml" if lang=="yaml" else "plugness.onto.ttl"
    head=next(f for f in exported if f["path"]==main);others=[f["content"] for f in exported if f["path"]!=main]
    if lang=="yaml":
     # Export may group resources; construct canonical JSON-as-YAML docs directly.
     others=[json.dumps({"apiVersion":"plugness/v1alpha1","kind":r["kind"],"metadata":{"name":r["name"]},"spec":r["spec"]}) for r in document["resources"] if r["kind"]!="Project"]
    groups=[[] for _ in range(99)]
    for index,text in enumerate(others):groups[index%99].append(text)
    exported=[head]+[{"path":(".plugness/shields/" if lang=="yaml" else ".plugness/onto/")+str(i)+(".yaml" if lang=="yaml" else ".ttl"),"content":("\n---\n" if lang=="yaml" else "\n").join(group)} for i,group in enumerate(groups)]
    for f in exported:
     if len(f["content"].encode())<4096:f["content"]+="\n#"+"x"*(4096-len(f["content"].encode())-2)+"\n"
   for f in exported:
    target=root/f["path"];target.parent.mkdir(parents=True,exist_ok=True);target.write_text(f["content"],encoding="utf-8",newline="\n")
   compiled=fep(lang,"compile",{"root":str(root)},root)
   if "ir" not in compiled:raise RuntimeError(str(compiled))
   if scenario=="100-file":assert len(compiled["ir"]["resources"])==200
   for operation in ("compile","validate"):
    samples=[]
    for index in range(a.warmup+a.samples):
     if a.cold_wait:time.sleep(60)
     start=time.perf_counter_ns()
     if operation=="compile":
      r=fep(lang,"compile",{"root":str(root)},root);assert "ir" in r
     else:run(core,["--root",str(root),"--json","validate"],root)
     elapsed=time.perf_counter_ns()-start
     if index>=a.warmup:samples.append(elapsed)
    rows.append({"case":scenario+"-"+lang+"-"+operation,"unit":"ns","state":("cold-process" if os.name=="nt" else "cold-nocache-drop") if a.cold_wait else "warm-filesystem-new-process","warmup":a.warmup,"samples":samples,"target_ms":500 if operation=="validate" else None,"source_files":len(exported),"source_bytes":sum(len(f["content"].encode()) for f in exported),"resources":len(compiled["ir"]["resources"]),"fixture":str(root),"pilot":a.pilot,"validation_acceptance":"host evidence may remain pending; timed command is not acceptance","bundle":str(bundle),"scope":"new frontend/core process; filesystem cache warm unless --cold-wait; development bundle"})
    a.output.write_text("\n".join(map(json.dumps,rows))+"\n",encoding="utf-8")
    print(rows[-1]["case"],len(samples),flush=True)
 print(work)
if __name__=="__main__":main()
