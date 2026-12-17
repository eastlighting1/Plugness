// Actual immutable-bundle CLI, FEP and authenticated IPC integration.
import {spawnSync} from 'node:child_process';
import {mkdirSync,mkdtempSync,readFileSync,writeFileSync,existsSync} from 'node:fs';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
import {Plugness} from '../../bindings/node/index.mjs';
const implement=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
assert(process.argv[2],'bundle required');const bundle=resolve(process.argv[2]);
const suffix=process.platform==='win32'?'.exe':'';
const core=join(bundle,'plugness'+suffix),onto=join(bundle,'plugness-onto'+suffix),frontend=join(bundle,'plugness-frontend-onto'+suffix);
mkdirSync(join(implement,'target'),{recursive:true});
const root=mkdtempSync(join(implement,'target','m6-product-'));
const records=[];
function run(exe,args,code=0,input){const r=spawnSync(exe,args,{cwd:root,input,encoding:'utf8',windowsHide:true,timeout:90000,maxBuffer:32*1024*1024});assert.equal(r.error,undefined);assert.equal(r.status,code,`${args}\n${r.stdout}\n${r.stderr}`);records.push({exe:exe.split(/[\\/]/).pop(),args,code});return r;}
run(core,['--root',root,'--json','init','--frontend','onto','--preset','starter']);
const explained=JSON.parse(run(core,['--root',root,'--json','explain','PLG-5203']).stdout);assert(explained.data.resolution?.length>0,JSON.stringify(explained));
const source=readFileSync(join(root,'plugness.onto.ttl'));
function compile(){const requests=[{jsonrpc:'2.0',id:1,method:'handshake',params:{protocol:1,irVersions:['plugness.dev/ir/v1alpha1'],core:{name:'plugness',version:'0.1.0'}}},{jsonrpc:'2.0',id:2,method:'compile',params:{root,selector:{},args:{}}}];const r=run(frontend,[],0,requests.map(JSON.stringify).join('\n')+'\n');const replies=r.stdout.trim().split(/\r?\n/).map(JSON.parse);assert(!replies[0].error,JSON.stringify(replies));const result=replies[1].result;assert(result?.ir,JSON.stringify(replies));assert.equal((r.stderr.match(/^inference /gm)||[]).length,1);return result.ir;}
const before=compile();
const listed=JSON.parse(run(onto,['query','--list','--json']).stdout);assert.equal(listed.data.queries.length,12);
const query='PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }';
const command=['query','--root',root,'--sparql',query,'--json'];
const first=run(onto,command).stdout;assert.equal(run(onto,command).stdout,first);assert(JSON.parse(first).data.rows.length>0);
assert.equal(JSON.parse(run(onto,['query','--root',root,'--sparql','INSERT DATA { <urn:a> <urn:b> <urn:c> }','--json'],2).stdout).diagnostics[0].code,'PLG-5301');
const blueprint=before.resources.find(r=>r.kind==='Blueprint');assert(blueprint);
assert(run(onto,['explain',`Blueprint/${blueprint.name}:instructions`,'--root',root,'--json']).stdout.includes('origin'));
const pg=await Plugness.open(root,{executable:core,domain:'default',timeoutMs:15000});
try{
 const result=await pg.ir.query({sparql:query,limit:100});assert(result.rows.length>0,JSON.stringify(result));assert.deepEqual(result.variables,['b']);
 const ask=await pg.ir.query({sparql:'ASK { ?s ?p ?o }',graph:'source'});assert.equal(ask.boolean,true);
 await assert.rejects(pg.ir.query({sparql:query,limit:0}));
 await assert.rejects(pg.ir.query({sparql:query,select:{kind:'Blueprint'}}));
 await assert.rejects(pg.ir.query({sparql:'DELETE WHERE { ?s ?p ?o }'}));
 records.push({ipc_query:true,read_only_rejections:3});
}finally{await pg.close();}
assert.deepEqual(compile(),before,'query must not change compiled IR');
assert.deepEqual(readFileSync(join(root,'plugness.onto.ttl')),source);
assert.equal(existsSync(join(root,'.plugness/state/active.json')),false);
writeFileSync(join(root,'results.json'),JSON.stringify(records,null,2));
console.log(JSON.stringify({root,operations:records.length,passed:true}));
