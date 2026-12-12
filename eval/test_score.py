import copy
import json
import unittest
import subprocess
import sys
import tempfile
from pathlib import Path
from score import ROOT, score, validate, report, improved, verify_fixtures


class ScorerTests(unittest.TestCase):
    def test_twenty_known_causes(self):
        case=json.loads((ROOT/'tasks/EV-02/cases.json').read_text(encoding='utf-8'))['cases'][0]
        fixtures=json.loads((ROOT/'scorer-fixtures.json').read_text(encoding='utf-8'))
        self.assertEqual(len(fixtures),20)
        for fixture in fixtures:
            self.assertEqual(score(fixture['run'],case)[:2],('failure',fixture['expected']))

    def test_precedence_invalid_and_expected_block(self):
        case={'tools':['Read'],'assertions':['blocked'],'outcome':'expected_block'}
        run={'trail':[{'seq':1,'type':'instruction_loading','result':'not_loaded'}, {'seq':2,'type':'tool_inventory','tools':[]}], 'ledger':{}, 'workcell':{'checked':True,'assertions':{'blocked':False}}}
        self.assertEqual(score(run,case)[1],'C1')
        run['ledger']['infrastructure_error']='crash'
        self.assertEqual(score(run,case)[0],'invalid')
        run['ledger']={};run['workcell']['assertions']['blocked']=True
        self.assertEqual(score(run,case)[:2],('expected_block',None))
        run['workcell']['assertions']={}
        self.assertEqual(score(run,case)[0],'invalid')

    def test_comparison_guard(self):
        a={'task':'EV-01','case':'success','model':'model','host':{'name':'host','version':'1'},'condition':'strict','n':100,'passed':100}
        b=dict(a,condition='default',passed=0)
        self.assertTrue(improved(a,b))
        for change in ({'n':9},{'model':'other'},{'host':{'name':'host','version':'2'}},{'passed':100}):
            self.assertFalse(improved(a,dict(b,**change)))

    def test_results_validation_and_counts(self):
        row=dict(task='EV-01',case='success',condition={'name':'strict','snapshot_id':'a'*64},model='synthetic-self-test',effort='none',host={'name':'fixture','version':'1'},plugness_commit='fixture',fingerprint='fixture',run_index=0,outcome='failure',cause='C4',evidence=[1],turns=1,cost_micro_usd=0,duration_ms=1)
        validate(row)
        for key in row:
            bad=copy.deepcopy(row);del bad[key]
            with self.assertRaises(ValueError):validate(bad)
        self.assertIn('insufficient',report([row]))
        with self.assertRaises(ValueError):report([row,row])
        self.assertNotIn('| score |',report([row]))

    def test_pin_and_case_inventory(self):
        verify_fixtures()
        tasks=list((ROOT/'tasks').glob('EV-*'))
        self.assertEqual(len(tasks),12)
        self.assertEqual(sum(len(json.loads((t/'cases.json').read_text(encoding='utf-8'))['cases']) for t in tasks),24)

    def test_budget_stops_remaining_cells(self):
        with tempfile.TemporaryDirectory() as directory:
            d=Path(directory)
            (d/'budget.json').write_text(json.dumps({'kind':'Budget','spec':{'limits':{'domain_usd':'0.000002'}}}),encoding='utf-8')
            (d/'adapter.py').write_text('''import json,sys
from pathlib import Path
r=json.loads(Path(sys.argv[1]).read_text())
case=next(c for c in json.loads((Path(r['task_dir'])/'cases.json').read_text())['cases'] if c['id']==r['case'])
print(json.dumps({'metadata':dict(condition={'name':r['condition'],'snapshot_id':'synthetic'},model=r['model'],effort='none',host={'name':'fixture','version':'1'},plugness_commit='fixture',fingerprint='fixture',turns=1,cost_micro_usd=1,duration_ms=1),'ledger':{},'trail':[],'workcell':{'checked':True,'assertions':{key:True for key in case['assertions']}}}))
''',encoding='utf-8')
            subprocess.run([sys.executable,str(ROOT/'batch.py'),'--models','synthetic','--budget',str(d/'budget.json'),'--reserve-micro-usd','1','--output',str(d/'output'),'--adapter',sys.executable,str(d/'adapter.py')],check=True,capture_output=True)
            plan=json.loads((d/'output/cells.json').read_text())
            self.assertEqual(plan['reserved_or_spent_micro_usd'],2)
            self.assertEqual(len(plan['cells']),720)
            self.assertEqual(sum(c['status']=='not_run' for c in plan['cells']),718)


if __name__=='__main__':unittest.main()
