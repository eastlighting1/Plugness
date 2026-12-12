"""Index every ONT catalogue row against concrete implementation/test suites.

This is a coverage review index, not an automated PASS generator. Exact composite
case verdicts require their specified environment and assertions, not ID matches.
"""
from pathlib import Path
import json,re
root=Path(__file__).resolve().parents[2]
text=(root/'docs/development/testing/cases/TC-ONT.md').read_text(encoding='utf8')
rows=[];section=''
def suites(n):
 if n<=34:return ['onto-graph','plugness-frontend-onto/src/loader.rs','plugness-frontend-onto/tests/m6_catalog_security.rs']
 if n<=49:return ['onto-graph','onto-project','onto-shacl']
 if n<=69:return ['onto-project','onto-shacl']
 if n<=77:return ['plugness-frontend-onto/src/compile.rs','plugness-frontend-onto/src/profiles.rs']
 if n<=105:return ['onto-infer','plugness-frontend-onto/tests/m6_properties.rs']
 if n<=127:return ['onto-ground','plugness-frontend-onto/tests/m6_properties.rs']
 if n<=145:return ['onto-project','plugness-frontend-onto/tests/dual_frontend.rs','plugness-frontend-onto/tests/shared_scenarios.rs']
 if n<=154:return ['onto-shacl']
 if n<=170:return ['onto-query','plugness-frontend-onto/tests/query_m6.rs','plugness-frontend-onto/src/query_cli.rs']
 if n<=186:return ['plugness-frontend-onto/src/profiles.rs','plugness-frontend-onto/tests/shared_scenarios.rs']
 if n<=194:return ['onto-graph','plugness-frontend-onto/tests/m3_determinism.rs']
 if n<=202:return ['plugness-frontend-onto/src/diagnostics.rs','plugness-frontend-onto/tests/m6_integration.rs','plugness-frontend-onto/src/operations.rs']
 if n<=213:return ['onto-project/src/export.rs','plugness-frontend-onto/tests/dual_frontend.rs']
 if n<=219:return ['plugness-frontend-onto/src/protocol.rs','plugness-frontend-onto/src/operations.rs']
 if n<=226:return ['plugness-frontend-onto/tests/m6_properties.rs','plugness-frontend-onto/tests/m6_catalog_security.rs','plugness-frontend-onto/examples/m6_scaling.rs','onto-project/tests/field_corpus.rs']
 return ['onto-project/tests/field_corpus.rs','onto-project/src/lib.rs']
for line in text.splitlines():
 if line.startswith('### '):section=line[4:]
 if not line.startswith('| TC-ONT-'):continue
 c=[x.strip() for x in re.split(r'(?<!\\)\|',line)[1:-1]];n=int(c[0].split('-')[-1]);refs=[]
 for name in suites(n):
  p=root/'crates'/name
  if p.exists():refs.append(p.relative_to(root).as_posix())
 rows.append({'id':c[0],'title':c[1],'trace':c[2],'priority':c[3],'scenario':section,'preconditions':c[5],'expected':c[8],'execution':c[9],'suite_locations':refs,'verdict':'review-required','reason':'Suite locations are evidence pointers; the complete catalogue row is not certified solely by a suite pass.'})
assert len(rows)==230 and {x['id'] for x in rows}=={f'TC-ONT-{i:03}' for i in range(1,231)}
# These are exact newly asserted subcriteria, not whole-row verdicts.
explicit={8:['m6_catalog_security::tc_008_invalid_utf8_reports_byte_offset'],13:['m6_catalog_security::tc_013_literal_and_iri_limits_preserve_exact_boundary'],14:['m6_catalog_security::tc_014_collections_length_and_nesting_limits'],94:['m6_properties::thousand_random_graphs_terminate_and_agree_with_independent_shuffled_closure'],116:['m6_properties::thousand_policy_orders_grounding_idempotence_and_rule_id_validity'],124:['m6_properties::thousand_policy_orders_grounding_idempotence_and_rule_id_validity'],224:['m6_catalog_security::tc_224_catalog_dtd_entities_remote_and_escape_are_rejected','../fuzz/src/lib.rs: all twenty parser oracles'],226:['examples/m6_scaling.rs']}
for row in rows:
 n=int(row['id'].split('-')[-1])
 if n in explicit:row['new_executable_subcriteria']=explicit[n]
report={'schema':1,'date':'2026-12-02','meaning':'Every catalogue row indexed; suite pointers and passing subcriteria are not unconditional composite case verdicts.','case_count':len(rows),'priorities':{p:sum(x['priority']==p for x in rows) for p in ['P1','P2','P3']},'cases':rows}
(root/'tracking/M6-ONT-CATALOG.json').write_text(json.dumps(report,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
print(json.dumps({'case_count':len(rows),'priorities':report['priorities'],'all_ids_accounted_for':True,'executable_verdict':False}))
