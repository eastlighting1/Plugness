"""DR-RDR-09: real production Reader calls, scoped successful content-open counters.

These are development workstation observations, not ENV-E acceptance evidence.
Metadata queries and reads inside frontend or rg child processes are excluded.
"""
import hashlib,json,os,shutil,statistics,subprocess,sys,time
from pathlib import Path
bundle,example,out=map(lambda s:Path(s).resolve(),sys.argv[1:])
out.mkdir(parents=True,exist_ok=True)
runtime=out/'runtime';runtime.mkdir(exist_ok=True)
for name in ['frontends.lock','plugness-frontend-yaml.exe','plugness-frontend-onto.exe']:
    shutil.copy2(bundle/name,runtime/name)
shutil.copytree(bundle/'hosts',runtime/'hosts',dirs_exist_ok=True)
shutil.copy2(example,runtime/'reader_measure.exe')
root=out/'project';root.mkdir(exist_ok=True)
def command(argv):
    value=subprocess.run(list(map(str,argv)),capture_output=True,text=True,encoding='utf-8',timeout=180,creationflags=0x08000000 if os.name=='nt' else 0)
    if value.returncode:raise RuntimeError(value.stderr+'\n'+value.stdout)
    return value.stdout
command([bundle/'plugness.exe','--root',root,'--json','init','--frontend','yaml','--preset','starter'])
briefs=root/'.plugness/briefs';briefs.mkdir(parents=True,exist_ok=True)
initial=len(list(root.rglob('*.yaml')))
for i in range(100-initial):
    (briefs/f'measure-{i}.yaml').write_text(json.dumps({'apiVersion':'plugness/v1alpha1','kind':'Brief','metadata':{'name':f'measure-{i}'},'spec':{'template':'Version 0'}}),encoding='utf-8')
assert len(list(root.rglob('*.yaml')))==100
change='.plugness/briefs/measure-0.yaml'
rows=[]
for operation in ['role','effective_config']:
    def sample(state,count,warmup,edit=False):
        argv=[runtime/'reader_measure.exe',root,operation,count,warmup]
        if edit:argv.append(change)
        output=command(argv)
        values=[json.loads(line) for line in output.splitlines()]
        assert len(values)==count
        rows.extend({'operation':operation,'state':state,**v} for v in values)
        (out/'samples.json').write_text(json.dumps(rows,indent=2),encoding='utf-8')
    sample('resident-first',1,0)
    sample('resident-repeat',100,1)
    sample('resident-source-change',1,1,True)
    for i in range(100):sample('new-process-repeat',1,0)
    sample('new-process-source-change',1,0,True)
baseline=[]
for _ in range(100):
    start=time.perf_counter_ns()
    raw=command(['rg','--files-with-matches','--hidden','-g','*.yaml','instructions|rules',root])
    paths=[Path(line) for line in raw.splitlines()]
    assembled=b'\n'.join(path.read_bytes() for path in paths)
    baseline.append({'elapsed_ns':time.perf_counter_ns()-start,'response_bytes':len(assembled),'assembly_content_reads':len(paths),'file_reads':None})
assert not (root/'.plugness/state/active.json').exists(),'Reader must not activate a snapshot'
summaries=[]
for operation in ['role','effective_config']:
    for state in sorted({r['state'] for r in rows}):
        subset=[r for r in rows if r['operation']==operation and r['state']==state]
        times=sorted(r['elapsed_ns']/1e6 for r in subset)
        summaries.append({'operation':operation,'state':state,'samples':len(subset),'median_ms':statistics.median(times),'p95_ms':times[min(len(times)-1,int(len(times)*.95))],'median_core_content_reads':statistics.median(r['file_reads'] for r in subset),'response_bytes':subset[0]['response_bytes']})
report={'passed':True,'source_files':100,'reader_calls':len(rows),'active_snapshot_created':False,'build':'development debug=0','binary_sha256':hashlib.sha256((runtime/'reader_measure.exe').read_bytes()).hexdigest(),'file_read_scope':'actual successful source_reader and snapshot_store content opens; metadata/frontend subprocess/rg internals excluded','filesystem_cache':'not cleared','acceptance_gate':False,'summaries':summaries,'rg_search_assemble':{'samples':len(baseline),'median_ms':statistics.median(r['elapsed_ns']/1e6 for r in baseline),'response_bytes':baseline[0]['response_bytes'],'file_reads':None,'assembly_content_reads':baseline[0]['assembly_content_reads'],'scope':'rg selects matching files; actual content reads assemble whole source files; rg internals excluded; not semantically equivalent Rule Builder output'}}
(out/'baseline.json').write_text(json.dumps(baseline,indent=2),encoding='utf-8')
(out/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
print(json.dumps(report))
