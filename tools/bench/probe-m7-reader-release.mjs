// Development observations with production Reader counters; no acceptance claim.
import {readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {resolve,join,dirname} from 'node:path';
import {spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';
assert(process.argv.length>=6 && process.argv.length<=8,
  'bundle, existing fixture root, result path, reader-measure executable, [count=2], [warmup=1] required');
const bundle=resolve(process.argv[2]);
const root=resolve(process.argv[3]);
const executable=join(bundle,'plugness'+(process.platform==='win32'?'.exe':''));
const measure=resolve(process.argv[5]);
assert.equal(dirname(measure),bundle,'measurement harness must reside beside locked frontends/hosts');
const count=Number(process.argv[6]??2),warmup=Number(process.argv[7]??1);
assert(Number.isSafeInteger(count)&&count>0&&count<=100000);
assert(Number.isSafeInteger(warmup)&&warmup>=0&&warmup<=100000);
const rows=[];
for(const operation of ['role','effective_config']){
 const run=spawnSync(measure,[root,operation,String(count),String(warmup)],
   {encoding:'utf8',timeout:300000,maxBuffer:64*1024*1024,windowsHide:true});
 assert(!run.error,run.error?.message);
 assert.equal(run.status,0,`Reader measurement failed: ${run.stderr}`);
 const observations=run.stdout.trim().split(/\r?\n/).filter(Boolean).map(line=>JSON.parse(line));
 assert.equal(observations.length,count);
 for(const value of observations){
  for(const field of ['core_source_reads','core_artifact_reads','file_reads','elapsed_ns'])
   assert(Number.isSafeInteger(value[field])&&value[field]>=0,`missing or invalid ${field}`);
  assert.equal(value.file_reads,value.core_source_reads+value.core_artifact_reads);
  rows.push({operation,...value,elapsed_ms:value.elapsed_ns/1e6});
 }
}
const hash=path=>createHash('sha256').update(readFileSync(path)).digest('hex');
const report={schema:2,classification:'development_observation',
 executable_sha256:hash(executable),measurement_executable_sha256:hash(measure),fixture:root,count,warmup,
 scope:'Production shared Reader service; successful core content opens only. Metadata probes and frontend subprocess reads excluded. Filesystem cache not cleared. No qualified release, percentile acceptance, or improvement claim.',rows};
writeFileSync(process.argv[4],JSON.stringify(report,null,2));
console.log(JSON.stringify(report));
