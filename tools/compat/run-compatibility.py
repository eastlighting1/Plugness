"""Execute every compatibility row against its OWN core and frontend bundle.

The matrix uses YAML's JSON subset to keep the release runner dependency-free.
Artifact provenance is recorded separately from local functional pass/fail.
"""
import argparse
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

ROOT=Path(__file__).resolve().parents[2]
SMOKE={'ET-BPT','ET-POL','ET-TRL'}


def digest(path):
    h=hashlib.sha256()
    with Path(path).open('rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''):h.update(chunk)
    return h.hexdigest()


def read(path):return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def version_matches(expected,actual):
    if not re.fullmatch(r'\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?',actual):return False
    if expected=='main':return True
    if re.fullmatch(r'\d+\.\d+\.x',expected):return actual.startswith(expected[:-1])
    return expected==actual


def validate_matrix(matrix):
    if set(matrix)!={'schema','platforms','rows'} or matrix['schema']!=1 or matrix['platforms']!=['windows-x64','linux-x64']:
        raise ValueError('matrix schema/platforms')
    seen=set()
    for row in matrix['rows']:
        if set(row)!={'id','kind','core','protocol','irVersion','yaml','onto','conformance'} or not re.fullmatch(r'[a-z0-9.-]+',row['id']) or row['id'] in seen:
            raise ValueError('matrix row identity')
        if row['kind'] not in ('latest','pinned') or row['protocol']!=1 or not row['irVersion'] or type(row['conformance']) is not int or row['conformance']<1:
            raise ValueError('matrix row contract')
        if row['kind']=='pinned' and 'main' in (row['core'],row['yaml'],row['onto']):
            raise ValueError('pinned row cannot use latest core')
        seen.add(row['id'])
    if not seen or not any(r['kind']=='latest' for r in matrix['rows']) or not any(r['kind']=='pinned' for r in matrix['rows']):
        raise ValueError('latest and pinned rows required')


def run(argv,log,cwd=ROOT,timeout=1800,extra_env=None):
    env=dict(os.environ)
    env.pop('PLUGNESS_PARITY_FILTER',None)
    if extra_env:
        env.update({key:str(value) for key,value in extra_env.items()})
    with Path(log).open('wb') as output:
        p=subprocess.run([str(a) for a in argv],cwd=cwd,env=env,stdout=output,stderr=subprocess.STDOUT,timeout=timeout)
    if p.returncode:raise ValueError(f'command exit {p.returncode}: {Path(log).name}')
    return {'argv':[str(a) for a in argv],'exit_code':p.returncode,'log':str(Path(log).resolve()),'log_sha256':digest(log)}


def validate_smoke_output(text):
    summaries=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed;',text)
    if not summaries or sum(int(a) for a,b in summaries)<1 or any(int(b) for a,b in summaries):
        raise ValueError('smoke must execute at least one passing test')


def parity_pending(rows):
    pending=[]
    for row in rows:
        if row.get('status')=='passed':continue
        network=row.get('workflow',{}).get('network',{})
        if (row.get('scenario')=='SC-err-frontend-faults'
                and row.get('status')=='internal_passed'
                and row.get('workflow',{}).get('passed') is True
                and network.get('status') in ('external_condition','pending_verification')):
            pending.append({'scenario':row['scenario'],'condition':network})
        else:
            raise ValueError('parity incomplete')
    return pending


def execute_row(row,artifact,args,target):
    suffix='.exe' if os.name=='nt' else ''
    bundle=Path(artifact['bundle']).resolve(strict=True)
    core=bundle/('plugness'+suffix)
    version=subprocess.check_output([str(core),'--version'],timeout=30,text=True,encoding='utf-8').strip()
    if not version_matches(row['core'],version):raise ValueError('row core version mismatch')
    lock=read(bundle/'frontends.lock')
    frontends={}
    for name in ('yaml','onto'):
        entries=[e for e in lock['frontends'] if e['name']==name and e['platform']==args.platform]
        if len(entries)!=1 or not version_matches(row[name],entries[0]['version']):raise ValueError('row frontend version mismatch')
        exe=bundle/('plugness-frontend-'+name+suffix)
        if digest(exe)!=entries[0]['sha256']:raise ValueError('row frontend hash mismatch')
        frontends[name]=exe
    if artifact['protocol']!=row['protocol'] or artifact['irVersion']!=row['irVersion'] or artifact['conformance']!=row['conformance']:
        raise ValueError('artifact protocol/IR/corpus mismatch')
    if set(artifact['smoke'])!=SMOKE:raise ValueError('three named ET smoke binaries required')
    source=artifact['source_sha256']
    if not re.fullmatch('[0-9a-f]{64}',source) or artifact['smoke_source_sha256']!=source:
        raise ValueError('smoke and row core must come from identical source')
    target.mkdir()
    parity=target/'parity.json'
    steps=[run([args.parity,frontends['yaml'],frontends['onto'],parity,'--core',core,'--runtime',artifact['runtime'],'--corpus',args.scenarios],target/'parity.log',extra_env={
        'PLUGNESS_PARITY_SESSION_TESTS':artifact['session_tests'],
        'PLUGNESS_PARITY_FRONTEND_TESTS':artifact['frontend_tests'],
    })]
    p=read(parity)
    if p.get('schema')!=1 or p.get('coreHash')!=digest(core) or not p.get('rows'):
        raise ValueError('parity incomplete or different core')
    pending=parity_pending(p['rows'])
    expected={read(f)['id'] for f in Path(args.scenarios).glob('*/scenario.json')}
    if {r['scenario'] for r in p['rows']}!=expected:raise ValueError('parity omitted scenario')
    cnf=target/'conformance'
    steps.append(run(['node',ROOT/'tools/conformance/conformance-cross.mjs','--core',core,'--rust',artifact['rust_runner'],'--reader-rust',artifact['reader_rust'],'--session-tests',artifact['session_tests'],'--hook-core',artifact['hook_core'],'--python',args.python,'--validator',artifact['validator'],'--corpus',args.corpus,'--out',cnf],target/'conformance.log'))
    c=read(cnf/'result.json')
    if c.get('schema')!=1 or c.get('passed') is not True or c.get('failures') or not c.get('sets'):
        raise ValueError('conformance incomplete')
    if c.get('source',{}).get('binary_sha256')!=digest(core):
        raise ValueError('conformance used a different row core')
    if set(c['sets'])!={'decision','snapshot-id','cjson','reader','fingerprint','live','hook','cmp','ledger','diag'}:
        raise ValueError('conformance omitted set')
    for name,test in sorted(artifact['smoke'].items()):
        if not test.get('filter') or not Path(test['executable']).is_absolute():raise ValueError('explicit smoke binary/filter required')
        log=target/(name+'.log')
        steps.append(run([test['executable'],'--exact',test['filter'],'--nocapture'],log,cwd=Path(artifact['source_root'])))
        validate_smoke_output(log.read_text(encoding='utf-8',errors='replace'))
    return {'id':row['id'],'kind':row['kind'],'platform':args.platform,'status':'pending_conditions' if pending else 'passed','pending_conditions':pending,'coreVersion':version,'coreHash':digest(core),'source_sha256':source,'frontendHashes':{n:digest(p) for n,p in frontends.items()},'steps':steps,'parity':str(parity),'conformance':str(cnf/'result.json'),'provenance':artifact.get('provenance','local artifacts; independent publication not asserted')}


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--matrix',type=Path,default=ROOT/'hosts/compat/matrix.yaml')
    parser.add_argument('--artifacts',type=Path,required=True,help='rows keyed by matrix ID; each supplies its own bundle, source identity and compiled smoke tests')
    parser.add_argument('--parity',type=Path,required=True)
    parser.add_argument('--corpus',type=Path,default=ROOT/'conformance/core')
    parser.add_argument('--scenarios',type=Path,default=ROOT/'conformance/scenarios')
    parser.add_argument('--python',default=sys.executable)
    parser.add_argument('--out',type=Path,required=True)
    args=parser.parse_args();args.platform=('windows' if os.name=='nt' else 'linux')+'-x64'
    if platform.machine().lower() not in ('amd64','x86_64'):raise ValueError('unsupported architecture')
    matrix=read(args.matrix);validate_matrix(matrix);artifacts=read(args.artifacts)
    if set(artifacts['rows'])!={r['id'] for r in matrix['rows']}:raise ValueError('all and only matrix rows required')
    args.out.mkdir(parents=True,exist_ok=False);results=[]
    for row in matrix['rows']:
        try:results.append(execute_row(row,artifacts['rows'][row['id']],args,args.out/row['id']))
        except (OSError,ValueError,KeyError,subprocess.SubprocessError) as error:
            results.append({'id':row['id'],'kind':row['kind'],'platform':args.platform,'status':'failed','reason':str(error)})
    result={'schema':1,'platform':args.platform,'matrix_sha256':digest(args.matrix),'artifact_plan_sha256':digest(args.artifacts),'rows':results,'passed':all(r['status']=='passed' for r in results),'release_blocked':any(r['kind']=='pinned' and r['status']!='passed' for r in results),'latest_failure_report_required':any(r['kind']=='latest' and r['status']!='passed' for r in results)}
    (args.out/'result.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
    print(json.dumps(result));return 0 if result['passed'] else 1

if __name__=='__main__':sys.exit(main())
