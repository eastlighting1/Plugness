"""VT-PRF report validation, nearest-rank/seeded bootstrap and nightly regression.
No machine or profile qualification is inferred from a successful benchmark.
"""
import argparse, json, math, random
from datetime import date, timedelta
from pathlib import Path
FIELDS = ("cpu_model", "physical_cores", "logical_cores", "base_frequency_mhz", "maximum_frequency_mhz", "ram_bytes", "storage_type", "filesystem", "os_build", "rust", "plugness", "build_profile", "git", "sqlite", "antivirus", "power_plan", "runner_class", "dedicated", "other_load")
def rank(values, q):
    if not values or not 0 < q <= 1:
        raise ValueError("nonempty samples and 0<q<=1 required")
    return values[math.ceil(q * len(values))-1]
def discard_warmup(samples):
    return samples[max(100, len(samples)//10):]
def summarize(samples, seed=1760000000):
    if not samples or any(isinstance(x,bool) or not isinstance(x,(int,float)) or not math.isfinite(x) or x<0 for x in samples):
        raise ValueError("samples must be finite nonnegative durations")
    values=sorted(samples); n=len(values); k=math.ceil(.95*n)
    rng=random.Random(seed)
    # The kth order statistic of n uniform draws is Beta(k,n+1-k).
    # Mapping its bucket to the empirical CDF gives exactly the bootstrap
    # nearest-rank statistic without materializing n*1000 resampled values.
    bootstrap=sorted(values[min(n-1,int(rng.betavariate(k,n+1-k)*n))] for _ in range(1000))
    return {"count":n, "p50":rank(values,.5),"p95":rank(values,.95),"p99":rank(values,.99),"max":values[-1],"p95_ci95":[rank(bootstrap,.025),rank(bootstrap,.975)],"bootstrap_resamples":1000,"seed":seed,"percentile_method":"nearest-rank"}
def report(rows, environment):
    if not rows: raise ValueError("empty measurement report")
    missing=[key for key in FIELDS if key not in environment]
    if missing: raise ValueError("missing environment fields: "+", ".join(missing))
    qualified=environment["dedicated"] is True and environment["other_load"] is False and environment["build_profile"]=="release" and environment["power_plan"] in ("performance","high performance") and all(environment[k] not in (None,"unknown","") for k in FIELDS)
    qualified=qualified and all(r.get("state")!="warm-filesystem-new-process" for r in rows)
    results=[]
    for row in rows:
        if row["state"] not in ("warm","cold-process","cold-nocache-drop","cold","warm-filesystem-new-process"): raise ValueError("invalid cache state")
        if row["unit"] not in ("ns","ms"): raise ValueError("invalid duration unit")
        if row["state"]=="warm" and row.get("warmup",0)<max(100,len(row["samples"])//10): raise ValueError("insufficient warm-up")
        stats=summarize(row["samples"])
        factor=1e6 if row["unit"]=="ns" else 1
        threshold=row.get("target_ms")
        if threshold is not None and (isinstance(threshold,bool) or not isinstance(threshold,(int,float)) or not math.isfinite(threshold) or threshold<0): raise ValueError("invalid target")
        results.append({**{k:v for k,v in row.items() if k!="samples"},**stats,"target_status":"not-set" if threshold is None else "met" if stats["p95"]/factor<=threshold else "missed"})
    return {"schema":1,"environment":environment,"qualified_reference_run":qualified,"results":results}
def regress(baseline, previous, current):
    identity=lambda r:(r["case"],r["state"],r["unit"])
    env=lambda r:(r["environment"]["runner_class"],r["environment"]["build_profile"])
    if not env(baseline)==env(previous)==env(current): raise ValueError("runner class/profile mismatch")
    for doc in (baseline,previous,current):
        seen=set()
        for row in doc["results"]:
            if identity(row) in seen:raise ValueError("duplicate measurement")
            seen.add(identity(row))
            value=row["p95"]
            if isinstance(value,bool) or not isinstance(value,(int,float)) or not math.isfinite(value) or value<0:raise ValueError("invalid p95")
        if not seen:raise ValueError("empty measurement report")
    b={identity(r):r for r in baseline["results"]}; p={identity(r):r for r in previous["results"]}
    if set(b)!=set(p):raise ValueError("measurement set differs")
    dated=all("run_date" in r for r in (previous,current))
    if dated and date.fromisoformat(current["run_date"])-date.fromisoformat(previous["run_date"])!=timedelta(days=1):raise ValueError("runs are not consecutive nights")
    failed=[]
    for row in current["results"]:
        key=identity(row)
        if key not in b or key not in p: raise ValueError("missing baseline/previous measurement")
        if row["p95"]>b[key]["p95"]*1.25 and p[key]["p95"]>b[key]["p95"]*1.25: failed.append(row["case"])
    if {identity(r) for r in current["results"]} != set(b): raise ValueError("measurement set differs")
    return {"failed":failed,"threshold":1.25,"consecutive_nights":2,"baseline_updated":False,"qualified_nightly_verdict":dated and previous.get("run_id")!=current.get("run_id") and bool(previous.get("run_id")) and bool(current.get("run_id"))}
def read(path): return json.loads(Path(path).read_text(encoding="utf-8"))
def main():
    p=argparse.ArgumentParser(); sub=p.add_subparsers(dest="command",required=True)
    a=sub.add_parser("report"); a.add_argument("raw");a.add_argument("environment");a.add_argument("output")
    a=sub.add_parser("compare");a.add_argument("baseline");a.add_argument("previous");a.add_argument("current");a.add_argument("output")
    a=p.parse_args()
    if a.command=="report": result=report([json.loads(x) for x in Path(a.raw).read_text(encoding="utf-8-sig").splitlines() if x.strip()],read(a.environment))
    else: result=regress(read(a.baseline),read(a.previous),read(a.current))
    Path(a.output).write_text(json.dumps(result,indent=2)+"\n",encoding="utf-8")
    if result.get("failed"): raise SystemExit(1)
if __name__=="__main__": main()
