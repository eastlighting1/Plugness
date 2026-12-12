// Actual decision surfaces for a materialized, live native session fixture.
import {Plugness} from '../../bindings/node/index.mjs';
import {spawn,spawnSync} from 'node:child_process';
import {readFileSync,writeFileSync,mkdirSync,existsSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
import {difference} from './conformance-compare.mjs';
const [coreArg,pythonArg,requestArg,outArg]=process.argv.slice(2);assert(outArg,'CORE PYTHON REQUESTS OUT required');
const core=resolve(coreArg),python=resolve(pythonArg),out=resolve(outArg),rows=JSON.parse(readFileSync(requestArg));mkdirSync(out,{recursive:true});
function decision(value){
 const host=value?.data?.host_reply??value;
 const level=value?.data?.decision??value?.decision??host?.hookSpecificOutput?.permissionDecision;
 return {result:{decision:level==='block'?'deny':level??(host?.decision==='block'?'deny':null)}};
}
function cli(row){const result=spawnSync(core,['hook','claude',row.event??'PreToolUse'],{input:JSON.stringify(row.payload),encoding:'utf8',windowsHide:true,timeout:10000,env:{...process.env,PLUGNESS_ROOT:row.root,PLUGNESS_DOMAIN:row.domain??'default',PLUGNESS_SESSION:row.session,PLUGNESS_HOME:row.home}});assert.ifError(result.error);const value=JSON.parse(result.stdout);const actual=decision(value);if(actual.result.decision===null&&result.status===2)actual.result.decision='deny';assert.equal(result.status,actual.result.decision==='deny'?2:0);return actual;}
const script=join(dirname(fileURLToPath(import.meta.url)),'test-decision-vectors.py');
const outputs={rust:rows.map(row=>row.actual),node:[],daemon:[],cli:[],hook:[],python:[]};
for(const row of rows){
 // The native fixture owns a protected home and a deterministic ProcessClock.
 // An SDK auto-started home would not contain the all-features test clock.
 const home=resolve(row.home),tokenPath=join(home,'operator.token');
 const endpoint=process.platform==='win32'?'\\\\.\\pipe\\plugness-'+createHash('sha256').update(home.toLowerCase()).digest('hex').slice(0,16):join(home,'plugness.sock');
 const daemon=row.daemon_started?null:spawn(core,['--root',row.root,'--domain',row.domain??'default','serve'],{env:{...process.env,PLUGNESS_HOME:home},stdio:['ignore','ignore','pipe'],windowsHide:true});
 let daemonError='',spawnError;daemon?.stderr.on('data',bytes=>{daemonError=(daemonError+bytes).slice(-16384);});daemon?.on('error',error=>{spawnError=error;});
 let pg;
 const params={host:'claude',session:row.session,event:row.event??'PreToolUse',payload:row.payload};
 try {
  const deadline=Date.now()+30000;
  while(!pg){
   if(spawnError)throw spawnError;
   if(daemon)assert.equal(daemon.exitCode,null,`fixture daemon exited: ${daemonError}`);
   assert(Date.now()<deadline,`fixture daemon did not become ready: ${daemonError}`);
   if(existsSync(tokenPath)){try{pg=await Plugness.open(row.root,{endpoint,tokenPath,domain:row.domain??'default',timeoutMs:Math.max(1,deadline-Date.now())});}catch(error){if(!['ENOENT','ECONNREFUSED','EBUSY'].includes(error.code))throw error;}}
   if(!pg)await new Promise(resolve=>setTimeout(resolve,20));
  }
  try{outputs.node.push(decision({data:await pg.hook.decide(params)}));}catch(error){if(error.data?.host_reply)outputs.node.push(decision({data:error.data}));else throw error;}
  const response=await pg.request('hook.decide',params);outputs.daemon.push(decision(response));
  await pg.close();pg=null;
  const pythonRequest=join(out,'python-request.json');
  writeFileSync(pythonRequest,JSON.stringify([{...row,endpoint,token_path:tokenPath}]));
  const child=spawnSync(python,[script,core,pythonRequest],{encoding:'utf8',windowsHide:true,timeout:240000,maxBuffer:64*1024*1024});assert.ifError(child.error);assert.equal(child.status,0,child.stderr);outputs.python.push(...JSON.parse(child.stdout));
 }finally{
  if(pg)await pg.close();
  if(daemon&&daemon.exitCode===null&&daemon.signalCode===null){const exited=once(daemon,'exit');daemon.kill();await exited;}
  writeFileSync(join(out,'daemon.stderr.log'),daemonError);
 }
 outputs.cli.push(cli(row));outputs.hook.push(cli(row));
 if(typeof row.payload==='string'){
  const malformed=spawnSync(core,['hook','claude',row.event??'PreToolUse'],{input:'{',encoding:'utf8',windowsHide:true,timeout:10000,env:{...process.env,PLUGNESS_ROOT:row.root,PLUGNESS_DOMAIN:row.domain??'default',PLUGNESS_SESSION:row.session,PLUGNESS_HOME:row.home}});
  assert.ifError(malformed.error);assert.equal(malformed.status,2,'raw malformed hook JSON must fail closed');
  writeFileSync(join(out,'malformed-raw-cli.json'),JSON.stringify({surface:'cli',input_hex:'7b',exit_code:malformed.status,reply:JSON.parse(malformed.stdout)},null,2)+'\n');
 }
}
const failures=[];
for(const [surface,values] of Object.entries(outputs)){
 assert.equal(values.length,rows.length);
 for(let i=0;i<rows.length;i++){
  const row=rows[i],file=join(out,surface,row.id+'.json');mkdirSync(dirname(file),{recursive:true});writeFileSync(file,JSON.stringify(values[i],null,2)+'\n');
  const d=difference(values[i],row.expect,row.match==='subset')??difference(values[i],outputs.rust[i]);if(d)failures.push({id:row.id,surface,...d});
 }
}
const report={passed:!failures.length,executed_vectors:rows.length,ids:rows.map(r=>r.id),surfaces:Object.keys(outputs),failures};writeFileSync(join(out,'result.json'),JSON.stringify(report,null,2)+'\n');if(failures.length){console.error(JSON.stringify(failures));process.exitCode=1;}
