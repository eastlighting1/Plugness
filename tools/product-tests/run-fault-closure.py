#!/usr/bin/env python3
"""Execute every mapped fault case; missing routes and zero-test runs fail closed.

These Rust executables belong to the current checkout and retain Cargo fixture
paths. Do not relocate them and call the result independent artifact evidence.
"""
import argparse, hashlib, json, os, re, subprocess, sys
from pathlib import Path

def digest(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        for block in iter(lambda:f.read(1024*1024),b''):h.update(block)
    return h.hexdigest()

def validate(document):
    cases=document.get('cases',[])
    if document.get('schema')!=1 or len(cases)!=45 or {r.get('id') for r in cases}!={f'VT-FLT-{n:02}' for n in range(4,49)}:
        raise ValueError('exactly VT-FLT-04 through VT-FLT-48 required')
    for row in cases:
        if not isinstance(row.get('executions'),list) or not row['executions']:raise ValueError('nonempty executable routes required')
        for run in row['executions']:
            if set(run)!={'suite','test'} or run['suite'] not in ('campaign','session','library') or not re.fullmatch(r'[A-Za-z_][A-Za-z0-9_:]*',run['test']):raise ValueError('invalid execution')
    return cases

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--manifest',type=Path,default=Path(__file__).resolve().parents[2]/'tracking/fault-closure-executions.json')
    for name in ['campaign','session','library','core']:p.add_argument('--'+name,required=True,type=Path)
    p.add_argument('--fixture',action='append',type=Path,default=[],help='Additional native fixture binary to bind into the execution digest manifest');p.add_argument('--out',required=True,type=Path);args=p.parse_args()
    raw=args.manifest.read_bytes();cases=validate(json.loads(raw));args.out.mkdir(parents=True,exist_ok=False)
    binaries={name:getattr(args,name).resolve(strict=True) for name in ['campaign','session','library','core']};before={name:digest(path) for name,path in binaries.items()};fixture_before={str(path.resolve(strict=True)):digest(path.resolve(strict=True)) for path in args.fixture}
    env=os.environ.copy();env['PLUGNESS_FAULT_REPORT_DIR']=str((args.out/'observations').resolve());results={};rows=[]
    for row in cases:
        attached=[]
        for run in row['executions']:
            key=(run['suite'],run['test'])
            if key not in results:
                env['PLUGNESS_FAULT_CASES']=','.join(case['id'] for case in cases if run in case['executions'])
                log=args.out/(run['suite']+'-'+run['test'].replace('::','_')+'.log');command=[str(binaries[run['suite']]),'--exact',run['test'],'--nocapture']
                try:
                    completed=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=120,env=env)
                    data=completed.stdout;code=completed.returncode;reason=None
                except subprocess.TimeoutExpired as failure:data=(failure.stdout or b'')+b'\nHARNESS_TIMEOUT\n';code=None;reason='timeout'
                log.write_bytes(data);text=data.decode('utf-8','replace')
                matches=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;',text)
                exact=bool(re.search(r'^test '+re.escape(run['test'])+r' \.\.\. ok\s*$',text,re.M))
                passed=code==0 and matches and matches[-1]==('1','0','0') and exact
                unchanged=all(digest(path)==before[name] for name,path in binaries.items()) and all(digest(Path(path))==expected for path,expected in fixture_before.items())
                results[key]={'command':command,'exit_code':code,'passed':bool(passed and unchanged),'reason':reason or ('binary_changed' if not unchanged else None),'log':log.name,'log_sha256':digest(log)}
            attached.append(results[key])
        evidence=[];evidence_error=None
        for path in sorted((args.out/'observations').glob(row['id']+'-*.json')):
            try:
                document=json.loads(path.read_text(encoding='utf-8'))
                observations=document.get('observations',{})
                if document.get('case')!=row['id'] or not isinstance(observations,dict) or not all(isinstance(observations.get('I'+str(n)),dict) for n in range(1,7)):
                    raise ValueError('missing executed I1-I6 observations')
                i1,i3,i4,i5,i6=(observations['I'+str(n)] for n in (1,3,4,5,6))
                effects=i1.get('observed_effect_ids')
                if effects is not None:
                    if not isinstance(effects,list) or len(effects)!=len(set(effects)):raise ValueError('duplicate or invalid actual effects')
                elif type(i1.get('effects')) is not int or i1['effects']!=i1.get('distinct_keys'):raise ValueError('effect uniqueness not observed')
                count=i3.get('verified_records',i3.get('records'))
                if type(count) is not int or count<0:raise ValueError('actual Trail verification required')
                if not isinstance(i4.get('live'),dict) or not re.fullmatch(r'[0-9a-f]{64}',str(i4.get('snapshot',i4.get('active','')))):raise ValueError('actual Snapshot/Live observation required')
                if type(i5.get('denied_seq')) is not int or i5['denied_seq']<1:raise ValueError('actual recorded denial required')
                if i6.get('temporary_files')!=[] or i6.get('pending_live_journal',i6.get('pending_journal')) is not False:raise ValueError('cleanup assertions required')
                if document.get('test') is not None and document['test'] not in [run['test'] for run in row['executions']]:raise ValueError('postcondition test identity mismatch')
                evidence.append({'path':str(path.relative_to(args.out)),'sha256':digest(path),'observations':observations})
            except (ValueError,OSError) as error:evidence_error=str(error)
        rows.append({'id':row['id'],'passed':bool(attached) and bool(evidence) and evidence_error is None and not row.get('unresolved') and all(r['passed'] for r in attached),'unresolved':row.get('unresolved'),'criterion':row.get('criterion'),'scope_disposition':row.get('scope_disposition'),'executions':attached,'postconditions':evidence,'postcondition_error':evidence_error or (None if evidence else 'no executed invariant observations')})

    report={'schema':1,'manifest_sha256':hashlib.sha256(raw).hexdigest(),'binary_sha256':before,'fixture_sha256':fixture_before,'scope':'current-checkout native tests; compiled Cargo fixture paths','passed':all(row['passed'] for row in rows),'cases':rows}
    (args.out/'result.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
    print(json.dumps({'passed':report['passed'],'passed_cases':sum(r['passed'] for r in rows),'total':45,'result':str(args.out/'result.json')}))
    return 0 if report['passed'] else 1
if __name__=='__main__':
    try:raise SystemExit(main())
    except (ValueError,OSError) as error:print(str(error),file=sys.stderr);raise SystemExit(2)
