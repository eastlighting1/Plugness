// VT-PRF-06/07/13 real IPC/process sampler. Requires an already admitted
// disposable fake-host session; never creates or fabricates admission evidence.
import {readFileSync,writeFileSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {Plugness} from '../../bindings/node/index.mjs';
import assert from 'node:assert/strict';
import {join} from 'node:path';
const [configPath,output]=process.argv.slice(2);assert(configPath&&output,'config JSON and output JSONL required');
const c=JSON.parse(readFileSync(configPath,'utf8'));
for(const key of ['root','executable','session','domain','payload'])assert(c[key],key+' required');
assert(c.disposable_fixture===true,'only disposable measurement fixtures are supported');
const count=c.samples??20000;assert(Number.isSafeInteger(count)&&count>0);const warmup=Math.max(100,Math.ceil(count/10));
const rows=[];const options=c.endpoint?{endpoint:c.endpoint,tokenPath:c.tokenPath,domain:c.domain,timeoutMs:15000}:{executable:c.executable,domain:c.domain,timeoutMs:15000};
const owner=await Plugness.open(c.root,options);const clients=[owner];
const save=()=>writeFileSync(output,rows.map(JSON.stringify).join('\n')+'\n');
const params={host:'claude',event:'PreToolUse',payload:c.payload,session:c.session};
async function decision(pg){const r=await pg.hook.decide(params);assert(Number.isSafeInteger(r.trail_seq)&&r.trail_seq>0,'admitted recorded decision required');assert(['allow','ask','deny'].includes(r.decision));return r;}
async function parallel(n,total,timed){let next=0;const samples=[];const seq=new Set();await Promise.all(clients.slice(0,n).map(async pg=>{while(next++<total){const start=process.hrtime.bigint();const r=await decision(pg);if(timed)samples.push(Number(process.hrtime.bigint()-start));assert(!seq.has(r.trail_seq),'duplicate decision record');seq.add(r.trail_seq);}}));return samples;}
try{
 // Probe must fail before any large campaign if host/session prerequisites fail.
 await decision(owner);
 for(let i=1;i<16;i++)clients.push(await Plugness.open(c.root,owner.callbackOptions));
 if(c.correlation_probes){assert(c.correlation_probes.length>=2);const receipts=await Promise.all(clients.map(async(pg,i)=>{const probe=c.correlation_probes[i%c.correlation_probes.length];const r=await pg.hook.decide({...params,payload:probe.payload});assert.equal(r.decision,probe.decision,'concurrent reply must match its request');if(probe.reason)assert.equal(r.reason,probe.reason);return r.trail_seq;}));assert.equal(new Set(receipts).size,receipts.length,'parallel calls must retain their own receipt');}
 for(const n of [1,4]){await parallel(n,warmup,false);const samples=await parallel(n,count,true);rows.push({case:'daemon-'+n+'-clients',unit:'ns',state:'warm',samples,warmup,target_ms:10,scope:'real authenticated IPC and committed decisions'});save();}
 const seconds=c.throughput_seconds??30;assert(seconds>0);
 const throughput=[];
 for(const n of [1,4,16]){
  let completed=0,failed=0;const errors={},sequences=new Set();const start=performance.now();
  await Promise.all(clients.slice(0,n).map(async pg=>{
   while(performance.now()-start<seconds*1000){
    try{const receipt=await decision(pg);assert(!sequences.has(receipt.trail_seq),'duplicate throughput receipt');sequences.add(receipt.trail_seq);completed++;}
    catch(error){const reason=error.data?.host_reply?.hookSpecificOutput?.permissionDecisionReason;if(error.data?.reason!=='hook_admission_failed'||!['PLG-9001 decision_timeout','PLG-9001 ledger_unavailable'].includes(reason))throw error;failed++;errors[reason]=(errors[reason]??0)+1;}
   }
  }));
  const elapsed=(performance.now()-start)/1000;
  throughput.push({clients:n,seconds:elapsed,decisions:completed,unique_receipts:sequences.size,failed_requests:failed,errors,all_requests_succeeded:failed===0,decisions_per_second:completed/elapsed,trail_records_per_second:completed/elapsed,trail_basis:'unique successful committed trail_seq responses; fail-closed overloads reported separately; synchronous FULL must be independently recorded'});
  writeFileSync(output+'.throughput.json',JSON.stringify({rows:throughput,qualification:false},null,2));
 }
 if(c.one_shot){
  // The throughput phase owns all 16 daemon slots. A one-shot hook is a
  // separate connection; release the surplus clients before measuring it.
  // Keep the owner for independent before/after committed-Trail probes.
  await Promise.all(clients.splice(1).map(pg=>pg.close()));
  assert(c.verify_one_shot_trail===true,'one-shot needs explicit Trail verification contract');
  const beforeProbe=await decision(owner);let lastSequence=beforeProbe.trail_seq;
  const samples=[];const total=c.one_shot_samples??1000;
  const base={...c.payload,description:''};const padding=5120-Buffer.byteLength(JSON.stringify(base));assert(padding>=0);const payload=JSON.stringify({...base,description:'x'.repeat(padding)});assert.equal(Buffer.byteLength(payload),5120);
  for(let i=0;i<100+total;i++){if(c.refresh_clock){assert(c.clock_home);writeFileSync(join(c.clock_home,'test-clock.json'),JSON.stringify({now_ms:Date.now(),advance_ms_per_call:0}));}const start=process.hrtime.bigint();const r=spawnSync(c.executable,['hook','claude','PreToolUse'],{input:payload,encoding:'utf8',windowsHide:true,timeout:5000,env:{...process.env,PLUGNESS_ROOT:c.root,PLUGNESS_DOMAIN:c.domain,PLUGNESS_SESSION:c.session,...(c.clock_home?{PLUGNESS_HOME:c.clock_home}:{})}});assert(!r.error);assert.equal(r.status,c.expected_hook_exit??0,`unexpected hook exit: ${r.stdout} ${r.stderr}`);const data=JSON.parse(r.stdout);assert(data.hookSpecificOutput);assert(['allow','deny','ask'].includes(data.hookSpecificOutput.permissionDecision));assert(!/PLG-900[123]/.test(r.stdout),'hook admission failed');const elapsed=Number(process.hrtime.bigint()-start);const afterProbe=await decision(owner);assert.equal(afterProbe.trail_seq,lastSequence+2,'one hook and one probe decision must be committed; use isolated fixture');lastSequence=afterProbe.trail_seq;if(i>=100)samples.push(elapsed);}
  rows.push({case:'one-shot-hook',unit:'ns',state:'warm-filesystem-new-process',samples,warmup:100,target_ms:50,payload_bytes:Buffer.byteLength(payload),scope:'new process with warm filesystem cache; cold quiet-60-second campaign separate'});save();
 }
}finally{await Promise.allSettled(clients.slice(1).map(pg=>pg.close()));await owner.close();}
