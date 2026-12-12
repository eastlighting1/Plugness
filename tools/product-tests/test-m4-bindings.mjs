import assert from 'node:assert/strict';
import {mkdir,readFile} from 'node:fs/promises';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {Plugness} from '../../bindings/node/index.mjs';
const implement=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'../..');
const root=path.join(implement,'tracking','m4-bindings-project');await mkdir(root,{recursive:true});
const executable=path.join(implement,'plugness','target','m4-bindings',process.platform==='win32'?'plugness.exe':'plugness');
const pg=await Plugness.open(root,{executable,domain:'d',timeoutMs:10000});
try {
 const all=await Promise.all(Array.from({length:8},()=>pg.call('ledger.list',{})));
 assert(all.every(v=>Array.isArray(v.tasks)));
 await assert.rejects(pg.call('ledger.list',{extra:true}),e=>e.code===-32602);
 const status=await pg.call('serve.start',{});assert.equal(status.started,false);assert(status.pid>0);
 let callbackCalls=0;let scannerCalls=0;
 const unregister=await pg.extensions.rule('binding-rule',()=>{callbackCalls++;return {decision:'allow',reason:'library callback'};});
 const unregisterScanner=await pg.extensions.scanner('binding-scanner',()=>{scannerCalls++;return {findings:[]};});
 assert.equal((await pg.call('ext.test',{name:'binding-rule'})).passed,true);assert.equal(callbackCalls,3);
 assert.equal((await pg.call('ext.test',{name:'binding-scanner'})).passed,true);assert.equal(scannerCalls,3);
 await unregister();await unregisterScanner();
 const cacheData=new Map();
 const cache={interface:'CacheStore',handshake(request){if(request.protocol!==1)throw new Error('invalid_argument');return {protocol:1,interface:'CacheStore',name:'binding-cache',version:'1',capabilities:[]};},fixtures:{stall:ms=>new Promise(r=>setTimeout(r,ms))},create(){let closed=false;return {close(){closed=true;},call(domain,operation,p,deadlineMs){const invalid=()=>{throw Object.assign(new Error('invalid_argument'),{reason:'invalid_argument'});};if(closed||deadlineMs<=0||domain!=='conformance')invalid();if(operation==='put'){if(typeof p.key!=='string'||!Number.isInteger(p.ttl_seconds)||p.ttl_seconds<=0)invalid();cacheData.set(p.key,{value:p.value,meta:p.meta,created:p.now,expires:p.now+p.ttl_seconds*1000});return {ok:true};}if(operation==='get'){const v=cacheData.get(p.key);return !v||p.now>=v.expires?null:v;}if(operation==='purge'){let purged=0;for(const [k,v] of cacheData){if((!p.filter.blueprint_hash||p.filter.blueprint_hash===v.meta.blueprint_hash)&&(!p.filter.older_than||v.created<p.filter.older_than)){cacheData.delete(k);purged++;}}return {purged};}if(operation==='stats')return {entries:cacheData.size,bytes:0};invalid();}};}};
 const backend=await pg.backends.use('binding-cache',cache);assert.equal(backend.report.passed,true);assert.equal(backend.report.tests.length,13);await backend.close();
 await assert.rejects(pg.backends.use('missing-stall',{...cache,fixtures:{}}),e=>e instanceof Error);
 const fixture=JSON.parse(await readFile(path.join(root,'binding-sessions.json'),'utf8')).node;
 const session=pg.session(fixture.session);assert.equal((await session.result()).status,'cancelled');
 const eventStream=session.events();let confirmed=false;for(let n=0;n<20;n++){const next=await eventStream.next();if(next.value?.type==='state_change'&&next.value.data.to==='cancelled'){confirmed=true;break;}}assert(confirmed);await eventStream.return();
 const approvalSession=pg.session(JSON.parse(await readFile(path.join(root,'binding-sessions.json'),'utf8'))['node-approval'].session);
 let approvalCalls=0;approvalSession.startApprovals(req=>{approvalCalls++;if(req.summary==='throws')throw new Error('fixture callback failure');});
 const until=Date.now()+5000;while(Date.now()<until){const pending=await pg.approvals.list({session:approvalSession.id,status:'pending'});if(approvalCalls>=2&&!pending.requests.length)break;await new Promise(r=>setTimeout(r,20));}
 assert.equal((await pg.approvals.list({session:approvalSession.id,status:'pending'})).requests.length,0);assert.equal(approvalCalls,2);assert.equal((await pg.approvals.list({session:approvalSession.id,status:"denied"})).requests.length,1);assert.equal((await pg.approvals.list({session:approvalSession.id,status:"timed_out"})).requests.length,1);await approvalSession.close();await session.close();
 const explain=await pg.call('config.explain',{code:'PLG-3101'});assert(explain);
 console.log(JSON.stringify({status:'pass',parallel_requests:8,strict_params:true,actual_daemon:true,explain:true,rule_callbacks:callbackCalls,scanner_callbacks:scannerCalls,cache_backend_cases:backend.report.tests.length,missing_stall_rejected:true,session_events:true,confirmed_state:true,approval_exception_timeout:true}));
}finally{await pg.close();}
