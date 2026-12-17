// Actual private-endpoint Reader observations. No cache/read-count inference.
import {spawnSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync} from 'node:fs';
import {join,resolve,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {performance} from 'node:perf_hooks';
import assert from 'node:assert/strict';
import {Plugness} from '../../bindings/node/index.mjs';
const implement=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
assert(process.argv[2],'bundle required');
const executable=join(resolve(process.argv[2]),'plugness'+(process.platform==='win32'?'.exe':''));
const full=process.argv.includes('--full');
const counts=full?{first:100,repeated:10000,after:100,warmup:1000}:{first:3,repeated:10,after:3,warmup:1};
mkdirSync(join(implement,'target'),{recursive:true});
const base=mkdtempSync(join(implement,'target','m7-reader-'));
const rows=[];
function save(){writeFileSync(join(base,'measurements.json'),JSON.stringify({protocol:'VT-PRF-09',full_budget:full,counts,scope:'actual IPC; first-load means fresh daemon, filesystem cache not cleared',file_reads:null,file_read_status:'not instrumented; production has no file-access counter',build_profile:process.argv.includes('--release')?'release':'development',rows},null,2));}
function resource(root,folder,kind,name,spec){const p=join(root,'.plugness',folder,name+'.yaml');mkdirSync(dirname(p),{recursive:true});writeFileSync(p,JSON.stringify({apiVersion:'plugness/v1alpha1',kind,metadata:{name},spec}));return p;}
async function timed(pg,operation,fixture,state){const start=performance.now();const value=await pg.reader.query({operation,role:'assistant'});const elapsed=performance.now()-start;assert.equal(value.status,'ok',JSON.stringify(value));return {fixture,operation,state,elapsed_ms:elapsed,returned_bytes:Buffer.byteLength(JSON.stringify(value)),file_reads:null};}
for(const fixture of ['all-kinds','500-roles']){
 const root=join(base,fixture);mkdirSync(root);
 const init=spawnSync(executable,['--root',root,'--json','init','--frontend','yaml','--preset','starter'],{encoding:'utf8',windowsHide:true,timeout:30000});assert.equal(init.status,0,init.stdout+init.stderr);
 const doctor=spawnSync(executable,['--root',root,'--json','doctor'],{encoding:'utf8',windowsHide:true,timeout:30000});const health=JSON.parse(doctor.stdout);assert.equal(health.data.test_support,false,'production binary required');assert.equal(health.data.failpoints,false);
 const specs=[['briefs','Brief',{template:'Review {{goal}}',types:{goal:'string'}}],['checks','Check',{schema:{type:'object'}}],['connectors','Connector',{type:'command',tools:[{name:'run',description:'fixture',input:{type:'object'},argv:['echo'],returns:['stdout']}]}],['egress','Egress',{allow:[],ports:[]}],['routes','Routes',{intent:{task_types:{review:'assistant'}}}],['budgets','Budget',{limits:{session_usd:'1'},pricing:{version:'v1',models:{synthetic:{input_per_mtok:'1',output_per_mtok:'2'}}}}],['operations','Operations',{dispatch:{max_concurrent:2}}],['knowledge','Knowledge',{sources:[{id:'files',paths:['docs/*.txt']}]}],['caches','Cache',{task_types:['review'],ttl:'1h'}],['watch','Watch',{export:{otlp:{enabled:false}}}]];
 for(const [folder,kind,spec] of specs)resource(root,folder,kind,'sample',spec);
 if(fixture==='500-roles')for(let i=1;i<500;i++)resource(root,'blueprints','Blueprint','role-'+i,{instructions:'Synthetic Reader benchmark '+i,tools:['Read']});
 const change=resource(root,'briefs','Brief','changing',{template:'Version 0'});
 const validation=spawnSync(executable,['--root',root,'--json','validate'],{encoding:'utf8',windowsHide:true,timeout:120000});assert.equal(validation.status,0,validation.stdout+validation.stderr);
 for(const operation of ['role','effective_config']){
  for(let i=0;i<counts.first;i++){const pg=await Plugness.open(root,{executable,domain:'default',timeoutMs:120000});try{rows.push(await timed(pg,operation,fixture,'first-load-process'));}finally{await pg.close();}}
  const pg=await Plugness.open(root,{executable,domain:'default',timeoutMs:120000});
  try{
   for(let i=0;i<counts.warmup;i++)await timed(pg,operation,fixture,'discarded');
   for(let i=0;i<counts.repeated;i++){rows.push(await timed(pg,operation,fixture,full?'warm-repeated':'pilot-repeated'));if(i%100===0)save();}
   for(let i=0;i<counts.after;i++){writeFileSync(change,JSON.stringify({apiVersion:'plugness/v1alpha1',kind:'Brief',metadata:{name:'changing'},spec:{template:'Version '+(i+1)}}));rows.push(await timed(pg,operation,fixture,'after-source-change'));}
  }finally{await pg.close();}
  save();console.log(JSON.stringify({fixture,operation,samples:rows.length}));
 }
}
save();console.log(JSON.stringify({root:base,passed:true,samples:rows.length,full_budget:full}));
