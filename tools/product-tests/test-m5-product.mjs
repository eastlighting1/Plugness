// Executable CLI + real IPC checks against an immutable M5 bundle.
import {spawnSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync} from 'node:fs';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
import {Plugness} from '../../bindings/node/index.mjs';
const implement=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
assert(process.argv[2],'bundle required');
const executable=join(resolve(process.argv[2]),process.platform==='win32'?'plugness.exe':'plugness');
mkdirSync(join(implement,'target'),{recursive:true});
const root=mkdtempSync(join(implement,'target','m5-product-'));
const results=[];
function call(args,code=0){
 const r=spawnSync(executable,['--root',root,'--domain','default','--json',...args],{encoding:'utf8',windowsHide:true,timeout:120000,maxBuffer:16*1024*1024});
 assert.equal(r.error,undefined);assert.equal(r.status,code,`${args}: ${r.stdout}\n${r.stderr}`);
 const v=JSON.parse(r.stdout);results.push({args,exit:r.status,result:v});writeFileSync(join(root,'results.json'),JSON.stringify(results,null,2));return v.data;
}
call(['init','--frontend','yaml','--preset','starter']);
const doctor=spawnSync(executable,['--root',root,'--json','doctor'],{encoding:'utf8',windowsHide:true,timeout:30000});
assert.equal(doctor.error,undefined);assert([0,4,5].includes(doctor.status));
const diagnostic=JSON.parse(doctor.stdout);assert.equal(diagnostic.data.failpoints,false);assert.equal(diagnostic.data.test_support,false);
results.push({production_doctor:true,failpoints:false,test_support:false});
mkdirSync(join(root,'docs'));writeFileSync(join(root,'docs','guide.txt'),'Orchid deployment guide\nKeep the original version available.\n');
mkdirSync(join(root,'.plugness','knowledge'),{recursive:true});
writeFileSync(join(root,'.plugness','knowledge','docs.yaml'),'apiVersion: plugness/v1alpha1\nkind: Knowledge\nmetadata: {name: docs}\nspec:\n  sources:\n    - id: manuals\n      paths: ["docs/*.txt"]\n');
mkdirSync(join(root,'.plugness','watch'),{recursive:true});
writeFileSync(join(root,'.plugness','watch','main.yaml'),'apiVersion: plugness/v1alpha1\nkind: Watch\nmetadata: {name: main}\nspec:\n  alarms:\n    - id: smoke\n      metric: decisions_deny\n      op: gte\n      threshold: 0\n');
for(const name of ['m5-classifier','m5-python-classifier']){
 const directory=join(root,'plugness_ext',name);mkdirSync(directory,{recursive:true});
 writeFileSync(join(directory,'extension.yaml'),`apiVersion: plugness/v1alpha1\nkind: Extension\nmetadata: {name: ${name}}\nspec:\n  type: classifier\n  protocol: 1\n  run: [callback-only]\n  timeout: 2s\n`);
}
const first=call(['knowledge','build','docs']);assert.equal(first.documents,1);assert(first.chunks>0);
assert.equal(call(['knowledge','search','Orchid','-k','1']).results.length,1);
assert.equal(call(['knowledge','search','" OR * NEAR(','-k','1']).results.length,0);
writeFileSync(join(root,'docs','guide.txt'),'Lavender replacement guide\nA later index version.\n');
const second=call(['knowledge','build','docs']);assert.notEqual(second.index_version,first.index_version);
assert.equal(call(['knowledge','search','Orchid','--index-version',first.index_version]).results.length,1);
assert.equal(call(['knowledge','search','Orchid']).results.length,0);
const watch=call(['watch','--name','plugness.queue.length','--window','15m']);assert(Array.isArray(watch.metrics));assert(Array.isArray(watch.alarms));
// Knowledge build is not host apply: an unactivated Watch must not start alarms.
assert.equal(watch.alarms.length,0);
let backendCases=0;
for(const name of ['index','metrics','secret','scanner']){const report=call(['backend','test',name]);assert.equal(report.passed,true,JSON.stringify(report));backendCases+=report.tests.length;}
const pg=await Plugness.open(root,{executable,domain:'default',timeoutMs:10000});
try{
 const hits=await pg.knowledge.search({query:'Orchid',index_version:first.index_version,k:1});assert.equal(hits.results.length,1);
 assert(Array.isArray((await pg.watch.metrics({names:['plugness.queue.length']})).metrics));
 for(const params of [{query:'x',k:'1'},{query:'x',index_version:false},{query:'x',session:42}])await assert.rejects(pg.knowledge.search(params),e=>e.code===-32602);
 await assert.rejects(pg.watch.metrics({names:'not-an-array'}),e=>e.code===-32602);
 let calls=0;const close=await pg.extensions.classifier('m5-classifier',()=>{calls++;return {scores:{injection:100}};});
 const report=await pg.call('ext.test',{name:'m5-classifier'});assert.equal(report.passed,true,JSON.stringify(report));assert(calls>0);await close();
 results.push({ipc:true,knowledge:true,watch:true,classifier_calls:calls,invalid_params_rejected:4});
}finally{await pg.close();}
writeFileSync(join(root,'results.json'),JSON.stringify(results,null,2));
console.log(JSON.stringify({root,operations:results.length,backend_cases:backendCases,passed:true}));
