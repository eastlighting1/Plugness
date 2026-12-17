// Actual M4 product checks. Use a freshly built, immutable bundle.
import { spawnSync } from 'node:child_process';
import { mkdirSync,mkdtempSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { resolve, join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
const implement=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const bundle=resolve(process.argv[2]??'');
assert(process.argv[2], 'bundle path required');
const exe=join(bundle,process.platform==='win32'?'plugness.exe':'plugness');
mkdirSync(join(implement,'target'),{recursive:true});
const root=mkdtempSync(join(implement,'target','m4-product-'));
const results=[];
function call(args,code=0){
  const r=spawnSync(exe,['--root',root,'--domain','default','--json',...args],{encoding:'utf8',timeout:120000,windowsHide:true,maxBuffer:16*1024*1024});
  assert.equal(r.error,undefined,`${args}: ${r.error}`);
  assert.equal(r.status,code,`${args}: ${r.stdout}\n${r.stderr}`);
  const v=JSON.parse(r.stdout); assert.equal(v.schema,1);
  results.push({args,exit:r.status,status:v.status,data:v.data});
  writeFileSync(join(root,'results.json'),JSON.stringify(results,null,2));
  return v;
}
call(['--help']);
call(['init','--frontend','yaml','--preset','starter']);
const listed=call(['read','list','--kind','Blueprint']);
assert.equal(listed.data.status,'ok');
assert(listed.data.result.items.length>0);
const name=listed.data.result.items[0].name;
assert.equal(call(['read','role','--role',name]).data.status,'ok');
assert.equal(call(['read','role','--role','missing-role'],1).data.cause,'absent');
assert.equal(existsSync(join(root,'.plugness/state/active.json')),false,'Reader cannot activate');
const source=join(root,'plugness.yaml');const before=readFileSync(source);
try {writeFileSync(source,'broken: [\n');assert.equal(call(['read','list','--kind','Blueprint'],3).data.cause,'config_error');} finally {writeFileSync(source,before);}
assert.equal(call(['read','list','--kind','Blueprint']).data.status,'ok');
const packs=call(['pack','list']);
const inventory=packs.data.packs??packs.data;
assert(Array.isArray(inventory)&&inventory.length>0);
const pack=inventory[0].name;
// Ejected policies may introduce host-extractor prerequisites; test this independent file operation last.
assert(call(['explain','--compile']).data.resources.length>0);
assert.deepEqual(call(['ledger','ls']).data.tasks,[]);
assert.equal(call(['live','get','--scope','domain','--id','default'],3).data.reason,'snapshot_absent');
call(['conformance','call','ledger.list','--params','{}','--clock','2000-01-01T00:00:00Z']);
const vector=join(root,'vector.json');const input={operation:'ledger.list',params:{},clock:'2000-01-01T00:00:00Z'};
writeFileSync(vector,JSON.stringify({description:'preserve',input,expected:{old:true}}));
const original=readFileSync(vector);
call(['conformance','bless','vector.json','--reason','M4 product regression','--dry-run']);
assert.deepEqual(readFileSync(vector),original);
call(['conformance','bless','vector.json','--reason','M4 product regression']);
assert.equal(JSON.parse(readFileSync(vector)).description,'preserve');
assert.deepEqual(JSON.parse(readFileSync(vector)).input,input);
let cases=0;
for(const backend of ['cache','queue','ledger','trail','artifact','live','notifier']){
 const report=call(['backend','test',backend]).data;assert.equal(report.passed,true,JSON.stringify(report));cases+=report.tests.length;
}
call(['pack','show',pack]);
call(['pack','eject',pack]);
call(['pack','eject',pack],1);
console.log(JSON.stringify({root,operations:results.length,backend_cases:cases,passed:true}));