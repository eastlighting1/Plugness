"""Collect actual Cargo/libtest observations without fabricating timing or IDs.
A wrapper must supply its observed exit code; omitting it preserves incompleteness.
"""
import argparse,hashlib,json,re,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
ANSI=re.compile(r'\x1b\[[0-9;]*m')
SUMMARY=re.compile(r'test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in ([0-9.]+)s')
RESULT=re.compile(r'^test (.+?) \.\.\. (ok|FAILED|ignored)(?:, (.*))?(?: <([0-9.]+)s>)?$')
REQ=re.compile(r'(?<![\w-])(?:(?:FR|NFR|DR|RS|IF|YF|OF|RT|VT)-[A-Z0-9]+-\d+|(?:IR|CHK|CON|EI)-\d+)(?![\w-])')
def source_index(root):
 index={}
 for repo in ['plugness','plugness-iac','plugness-onto']:
  for path in sorted((root/repo/'crates').rglob('*.rs')):
   text=path.read_text(encoding='utf-8-sig')
   comments=[];is_test=False
   for number,line in enumerate(text.splitlines(),1):
    stripped=line.strip()
    if stripped.startswith('//'):comments.append(stripped);continue
    if stripped.startswith('#['):
     if stripped=='#[test]':is_test=True
     continue
    if not stripped:continue
    match=re.match(r'(?:async )?fn (\w+)',stripped)
    if not match or not is_test:comments=[];is_test=False;continue
    name=match[1];tags=[]
    for comment in comments:
     if 'verifies:' in comment:tags+=REQ.findall(comment.split('verifies:',1)[1])
    parts=name.split('_')
    if len(parts)>2 and parts[0] in ('yf','of','vt'):
     family=parts[0].upper()+'-'+parts[1].upper()
     for part in parts[2:]:
      if not part.isdigit():break
      tags.append(family+f'-{int(part):02}')
    index.setdefault(name,[]).append({'path':path.relative_to(root).as_posix(),'line':number,'requirements':sorted(set(tags)),'sha256':hashlib.sha256(path.read_bytes()).hexdigest(),'binding':'current source mapping; run-source binding requires the separate source inventory'})
    comments=[];is_test=False
 return index

def resolve_source(test,suite,index):
 name=test.split('::')[-1];candidates=index.get(name,[])
 header=suite.replace('\\','/')
 integration=re.search(r'(?:^|[ /])tests/([^/ ]+)\.rs',header)
 if integration:candidates=[r for r in candidates if r['path'].endswith('/tests/'+integration[1]+'.rs')]
 else:
  crate=re.search(r'/([a-z_]+)-[a-f0-9]+(?:\.exe)?\)',header)
  if crate:candidates=[r for r in candidates if '/'+crate[1].replace('_','-')+'/' in r['path']]
 return candidates[0] if len(candidates)==1 else None

def collect(text,platform,exit_code=None,index=None,frontend='unknown',host='unknown',mode='unknown'):
 suites=[];current=None;diagnostics=[];tests=[];index=index or {}
 def start(header,line):
  nonlocal current
  if current is not None and current['summary'] is None:diagnostics.append('suite has no terminal summary: '+current['name'])
  current={'name':header,'line':line,'tests':[],'summary':None};suites.append(current)
 for n,raw in enumerate(text.splitlines(),1):
  line=ANSI.sub('',raw).strip()
  if line.startswith('Running ') or line.startswith('Doc-tests '):start(line,n);continue
  match=RESULT.match(line)
  if match:
   if current is None:start('unidentified libtest suite',n);diagnostics.append('test without Cargo suite identity')
   name=match[1];should_panic=name.endswith(' - should panic')
   if should_panic:name=name[:-len(' - should panic')]
   if any(t['name']==name for t in current['tests']):diagnostics.append('duplicate test observation: '+current['name']+'::'+name)
   source=resolve_source(name,current['name'],index)
   duration=float(match[4])*1000 if match[4] else None
   result={'ok':'pass','FAILED':'fail','ignored':'ignored'}[match[2]]
   item={'name':name,'suite':current['name'],'observation_line':n,'requirements':source['requirements'] if source else [],'requirement_mapping':'explicit source tag or requirement-named test' if source and source['requirements'] else 'unresolved; no requirement ID inferred','level':'unit' if 'Running unittests ' in current['name'] else 'doc' if current['name'].startswith('Doc-tests ') else 'integration' if 'tests/' in current['name'].replace('\\','/') else 'unknown','platform':platform,'frontend':frontend,'host':host,'mode':mode,'result':result,'duration_ms':duration,'duration_status':'observed' if duration is not None else 'unavailable: stable libtest text has no per-test duration','ignore_reason':match[3] if result=='ignored' else None,'should_panic':should_panic,'source':source}
   current['tests'].append(item);tests.append(item);continue
  match=SUMMARY.search(line)
  if match:
   if current is None:start('unidentified summary',n);diagnostics.append('summary without Cargo suite identity')
   if current['summary'] is not None:diagnostics.append('duplicate suite summary')
   summary=dict(zip(['passed','failed','ignored','measured','filtered_out'],map(int,match.groups()[1:6])));summary['duration_ms']=float(match[7])*1000
   current['summary']=summary
   actual={result:sum(t['result']==result for t in current['tests']) for result in ['pass','fail','ignored']}
   if [actual['pass'],actual['fail'],actual['ignored']]!=[summary['passed'],summary['failed'],summary['ignored']]:diagnostics.append('named test observations disagree with summary: '+current['name'])
 if current is not None and current['summary'] is None:diagnostics.append('last suite has no terminal summary: '+current['name'])
 if not suites:diagnostics.append('no libtest suite observations')
 if exit_code is None:diagnostics.append('wrapper exit code unavailable; log may be live or truncated')
 failed=any(t['result']=='fail' for t in tests) or exit_code not in (None,0)
 state='failed' if failed else 'incomplete' if diagnostics else 'complete'
 return {'schema':'vt-report/1','collection_state':state,'wrapper_exit_code':exit_code,'platform':platform,'test_count':len(tests),'counts':{r:sum(t['result']==r for t in tests) for r in ['pass','fail','ignored']},'diagnostics':diagnostics,'suite_summaries':[{k:v for k,v in s.items() if k!='tests'} for s in suites],'tests':tests,'scope':'Observed libtest executions only; unknown metadata and unavailable test durations are explicit. No catalogue IDs or real-host verdicts are fabricated.'}

def validate(report):
 if report.get('schema')!='vt-report/1' or report.get('collection_state') not in ('complete','incomplete','failed'):raise ValueError('invalid report envelope')
 if report['test_count']!=len(report['tests']):raise ValueError('test count mismatch')
 if report.get('platform') not in ('windows-x64','linux-x64'):raise ValueError('invalid platform')
 actual={r:sum(t.get('result')==r for t in report['tests']) for r in ['pass','fail','ignored']}
 if actual!=report.get('counts'):raise ValueError('result count mismatch')
 if report['collection_state']=='complete' and (report['wrapper_exit_code']!=0 or report['diagnostics'] or actual['fail']):raise ValueError('false complete result')
 for test in report['tests']:
  for field in ['name','suite','requirements','level','platform','frontend','host','mode','result','duration_ms','duration_status']:
   if field not in test:raise ValueError('missing test field '+field)
  if test['level'] not in ('unit','integration','doc','unknown'):raise ValueError('invalid test level')
  if test['platform']!=report['platform']:raise ValueError('mixed test platform')
  for field in ['name','suite','frontend','host','mode','duration_status']:
   if not isinstance(test[field],str) or not test[field]:raise ValueError('invalid string field '+field)
  if test['result'] not in ('pass','fail','ignored'):raise ValueError('invalid test result')
  if not isinstance(test['requirements'],list) or any(not isinstance(k,str) or not REQ.fullmatch(k) for k in test['requirements']):raise ValueError('invalid requirement IDs')
  if test['duration_ms'] is None:
   if not test['duration_status'].startswith('unavailable:'):raise ValueError('missing duration explanation')
  elif isinstance(test['duration_ms'],bool) or not isinstance(test['duration_ms'],(int,float)) or not 0<=test['duration_ms']<float('inf'):raise ValueError('invalid duration')
 return report

def aggregate(reports):
    effective={};history=[];superseded=[]
    for position,report in enumerate(reports):
        validate(report)
        if report['collection_state']=='incomplete' or report['diagnostics']:raise ValueError('cannot merge an incomplete/inconsistent log')
        history.append({'run':position,'log':report.get('log'),'collection_state':report['collection_state'],'wrapper_exit_code':report['wrapper_exit_code'],'counts':report['counts']})
        for test in report['tests']:
            suite=re.sub(r'-[a-f0-9]{8,64}(?=\.exe|\))','-<artifact>',test['suite'].replace('\\','/'))
            key=(test['platform'],suite,test['name'])
            if key in effective:
                prior=effective[key]
                superseded.append({'platform':test['platform'],'suite':suite,'name':test['name'],'prior_run':prior['run'],'prior_result':prior['test']['result'],'new_run':position,'new_result':test['result'],'same_cargo_artifact_name':prior['test']['suite']==test['suite']})
            effective[key]={'run':position,'test':test}
    counts={status:sum(x['test']['result']==status for x in effective.values()) for status in ['pass','fail','ignored']}
    return {'schema':'vt-aggregate/1','effective_counts':counts,'effective_test_count':len(effective),'runs':history,'superseded':superseded,'tests':list(effective.values()),'scope':'Latest exact named test outcome by platform/suite. Distinct source/build configurations may occur; this is not a single immutable-binary full-suite pass. Original failed runs remain in history. No ignored result becomes a pass.'}
def merge_main(argv):
    p=argparse.ArgumentParser();p.add_argument('reports',nargs='+',type=Path);p.add_argument('--output',type=Path,required=True);a=p.parse_args(argv)
    result=aggregate([json.loads(path.read_text(encoding='utf-8')) for path in a.reports]);a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8',newline='\n');print(json.dumps({'effective_test_count':result['effective_test_count'],'effective_counts':result['effective_counts'],'superseded':len(result['superseded'])}));return int(result['effective_counts']['fail']>0)

def main():
 p=argparse.ArgumentParser();p.add_argument('log',type=Path);p.add_argument('--platform',choices=['windows-x64','linux-x64'],required=True);p.add_argument('--exit-code',type=int);p.add_argument('--frontend',default='unknown');p.add_argument('--host',default='unknown');p.add_argument('--mode',default='unknown');p.add_argument('--output',type=Path,default=ROOT/'target/vt-report.json');a=p.parse_args()
 before=a.log.read_bytes();report=collect(before.decode('utf-8-sig'),a.platform,a.exit_code,source_index(ROOT),a.frontend,a.host,a.mode)
 if a.log.read_bytes()!=before:raise ValueError('log changed during collection; wait until run completes')
 report['log']={'path':str(a.log.resolve()),'sha256':hashlib.sha256(before).hexdigest()};validate(report)
 a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
 print(json.dumps({k:report[k] for k in ['collection_state','test_count','counts','diagnostics']}))
 return 0 if report['collection_state']=='complete' else 1
if __name__=='__main__':raise SystemExit(merge_main(sys.argv[2:]) if len(sys.argv)>1 and sys.argv[1]=='merge' else main())
