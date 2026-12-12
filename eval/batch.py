"""On-demand external-host adapter runner, with conservative prepaid reservations.

The adapter receives a fixed request JSON file and must emit exported evidence,
metadata, and measured billing. It is never called by PR CI.
"""
import argparse
import re
from decimal import Decimal
import json
import subprocess
from pathlib import Path
from score import ROOT, score, validate, verify_fixtures


CONDITIONS = ['host-default','plugness-strict','plugness-no-instruction-block']


def schedule(models):
    return [dict(task=f'EV-{i:02}',case=case,condition=condition,model=model,run_index=index)
            for i in range(1,13) for case in ('success','exception')
            for condition in CONDITIONS for model in models for index in range(10)]


def main():
    p=argparse.ArgumentParser()
    p.add_argument('--models',nargs='+',required=True)
    p.add_argument('--budget',type=Path,required=True,help='Budget resource JSON, spec.limits.domain_usd')
    p.add_argument('--reserve-micro-usd',type=int,required=True,help='Enforced adapter per-run hard limit')
    p.add_argument('--output',type=Path,required=True)
    p.add_argument('--adapter-timeout',type=int,default=3900,help='Outer adapter deadline including native cleanup (seconds)')
    p.add_argument('--adapter',nargs='+',help='Omit to write not_run plan without starting a host')
    a=p.parse_args();verify_fixtures()
    if not 1 <= a.adapter_timeout <= 4200:raise ValueError('invalid adapter timeout')
    budget=json.loads(a.budget.read_text(encoding='utf-8'))
    if budget.get('kind')!='Budget':raise ValueError('Budget resource required')
    amount=budget['spec']['limits']['domain_usd']
    if not isinstance(amount,str) or not re.fullmatch(r'(0|[1-9][0-9]*)(\.[0-9]{1,6})?',amount):raise ValueError('invalid UsdAmount')
    limit=int(Decimal(amount)*1000000)
    if type(limit) is not int or limit<0 or a.reserve_micro_usd<=0:raise ValueError('invalid budget')
    a.output.mkdir(parents=True,exist_ok=False)
    spent=0;states=[]
    with (a.output/'runs.jsonl').open('w',encoding='utf-8') as results:
        for cell in schedule(a.models):
            if not a.adapter or spent+a.reserve_micro_usd>limit:
                states.append(dict(cell,status='not_run',reason='adapter_not_configured' if not a.adapter else 'budget_exhausted'))
                continue
            # Reserve before process start. A crash or missing billing consumes
            # the reservation; it cannot reopen budget for an unbounded retry.
            spent+=a.reserve_micro_usd
            request=dict(cell,max_cost_micro_usd=a.reserve_micro_usd,task_dir=str(ROOT/'tasks'/cell['task']))
            request_path=a.output/'request.json';request_path.write_text(json.dumps(request),encoding='utf-8')
            try:
                proc=subprocess.run([*a.adapter,str(request_path.resolve())],capture_output=True,text=True,encoding='utf-8',timeout=a.adapter_timeout,check=True)
                run=json.loads(proc.stdout)
                cases=json.loads((ROOT/'tasks'/cell['task']/'cases.json').read_text(encoding='utf-8'))['cases']
                case=next(c for c in cases if c['id']==cell['case'])
                outcome,cause,evidence=score(run,case)
                line=dict(run['metadata'],task=cell['task'],case=cell['case'],run_index=cell['run_index'],outcome=outcome,cause=cause,evidence=evidence)
                validate(line)
                if line['model']!=cell['model'] or line['condition']['name']!=cell['condition']:raise ValueError('adapter identity mismatch')
                if line['cost_micro_usd']>a.reserve_micro_usd:raise ValueError('adapter exceeded hard budget')
                spent-=a.reserve_micro_usd-line['cost_micro_usd']
                results.write(json.dumps(line)+'\n');results.flush()
                (a.output/f"evidence-{len(states):05}.json").write_text(json.dumps(run),encoding='utf-8')
                states.append(dict(cell,status=outcome))
            except (subprocess.SubprocessError,ValueError,KeyError) as error:
                invalid=dict(task=cell['task'],case=cell['case'],condition={'name':cell['condition'],'snapshot_id':None},model='unreported',effort='unreported',host={'name':'unreported','version':'unreported'},plugness_commit='unreported',fingerprint='unreported',run_index=cell['run_index'],outcome='invalid',cause=None,evidence=[],turns=0,cost_micro_usd=a.reserve_micro_usd,cost_estimated=True,duration_ms=0,infrastructure_error=type(error).__name__)
                results.write(json.dumps(invalid)+'\n');results.flush()
                states.append(dict(cell,status='invalid',reason=type(error).__name__))
                # Infrastructure uncertainty stops further paid work.
                a.adapter=None
    (a.output/'cells.json').write_text(json.dumps({'reserved_or_spent_micro_usd':spent,'budget_micro_usd':limit,'cells':states},indent=2),encoding='utf-8')


if __name__=='__main__':main()
