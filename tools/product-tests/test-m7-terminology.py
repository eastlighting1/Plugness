"""Executable document inspections for exact PHI terminology criteria."""
import hashlib,json,re
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
files=[ROOT/'docs/design/SRS.md',*sorted((ROOT/'docs/design/SRS-Annexes').glob('*.md'))]
texts={p:p.read_text(encoding='utf-8') for p in files}
def hits(pattern,subset=None):
 return [{'path':p.relative_to(ROOT).as_posix(),'line':i,'text':line} for p in (subset or files) for i,line in enumerate(texts[p].splitlines(),1) if re.search(pattern,line,re.I)]
results=[]
a1=ROOT/'docs/design/SRS-Annexes/A1-components-space-boundary.md'
wrong=[h for h in hits(r'allow list',[a1]) if re.search(r'\bhost\b',h['text']) and not re.search(r'host name|HostPattern|host program|manifest',h['text'])]
wrong+=hits('network host')
results.append({'id':'TC-PHI-099','status':'pass' if not wrong else 'fail','findings':wrong})
wrong=[]
for pattern in [r'live (config(uration)? )?version',r'approval of (the|a) (result|attempt|task)',r'accept(ance)? of (the|a) (request|ask)',r'decision of the (agent|model)']:wrong+=hits(pattern)
results.append({'id':'TC-PHI-110','status':'pass' if not wrong else 'fail','findings':wrong})
templates={}
for line in texts[ROOT/'docs/design/SRS-Annexes/B-ir-and-resource-specification.md'].splitlines():
 cells=[x.strip() for x in re.split(r'(?<!\\)\|',line)[1:-1]]
 if not cells:continue
 if cells[0] in [f'PLG-{n}' for n in list(range(7001,7011))+list(range(9001,9022))]:templates[cells[0]]=cells[3] if cells[0].startswith('PLG-7') else cells[2]
wrong=[{'id':code,'template':message} for code,message in templates.items() if re.search(r'actual level|real level|current level|effective level|verdict|ruling|judg',message,re.I)]
if len(templates)!=31:wrong.append({'count':len(templates),'expected':31})
for code,word in [('PLG-7001','required'),('PLG-7002','measured level'),('PLG-7003','measured level')]:
 if word not in templates.get(code,''):wrong.append({'id':code,'missing':word})
results.append({'id':'TC-PHI-109','status':'pass' if not wrong else 'fail','templates':31,'findings':wrong})
allowed=set('DOM WCL TPT HDL DSP WEB EGR PCN LNK HUB FNC POL ISH OSH CRB BPT BRF CLS INS RTR DSC RCH SCL OCK WKC SVL SWS ART LDG KIX WCH TRL CTL ATT BUD RBL RDR LIV FPR'.split())
wrong=[h for h in hits(r'AC-[A-Z]+-[0-9]+',files[1:]) if any(m not in allowed for m in re.findall(r'AC-([A-Z]+)-[0-9]+',h['text']))]
wrong+=hits(r'"(acceptance_criteria|ac)"',[ROOT/'docs/design/SRS-Annexes/C-interface-specification.md'])
results.append({'id':'TC-PHI-107','status':'partial-pass' if not wrong else 'fail','findings':wrong,'remaining':'Actual MCP delegate call with acceptance_criteria must return invalid_input.'})
report={'source_hashes':{p.relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest() for p in files},'cases':results}
(ROOT/'tracking/M7-COVERAGE-terminology.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8',newline='\n')
print(json.dumps(results,indent=2))
raise SystemExit(any(x['status']=='fail' for x in results))
