// VT-CNF-02: 50 independent documents, actual Rust/Node/Python/CLI/daemon paths.
import {Plugness} from '../../bindings/node/index.mjs';
import {spawnSync} from 'node:child_process';
import {mkdirSync,mkdtempSync,writeFileSync} from 'node:fs';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const base=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const [exeArg,rustArg,pythonArg]=process.argv.slice(2);assert(exeArg&&rustArg&&pythonArg,'core executable, Rust direct example, Python executable required');
const exe=resolve(exeArg),rust=resolve(rustArg),python=resolve(pythonArg);
mkdirSync(join(base,'target'),{recursive:true});
const root=mkdtempSync(join(base,'target','closure-normalizers-'));
const times=['time','ts','created','updated','started','ended','expires','lease_expires','not_before','now','duration_ms','elapsed_ms','latency_ms'];
const rows=Array.from({length:50},(_,i)=>{
 const time=times[i%times.length];
 return {names:['paths','rand','pid','time'],root,value:{[time]:i%2===0?i:'2024-02-29T09:00:00+09:00',pid:i,token:'supplied-'+i,nonce:'generated-'+i,session:'s-0123456789ab-'+i.toString(16).padStart(8,'0'),path:join(root,'nested','file'+i),message:'unchanged-'+i,not_a_time:'2024-02-29T00:00:00Z',ignored:{'a/b':i}},input:{request:{token:'supplied-'+i}},ignore:['/ignored/a~1b'],expect:{[time]:'<TIME>',pid:'<PID>',token:'supplied-'+i,nonce:'<RAND>',session:'s-0123456789ab-<RAND8>',path:'<ROOT>/nested/file'+i,message:'unchanged-'+i,not_a_time:'2024-02-29T00:00:00Z',ignored:{}}};
});
const fixtures=join(root,'documents.json');writeFileSync(fixtures,JSON.stringify(rows));
function run(executable,args,input){const r=spawnSync(executable,args,{input,encoding:'utf8',windowsHide:true,timeout:120000,maxBuffer:16*1024*1024});assert.ifError(r.error);assert.equal(r.status,0,r.stderr+'\n'+r.stdout);return r.stdout;}
const surfaces={rust:run(rust,[],rows.map(JSON.stringify).join('\n')+'\n').trim().split(/\r?\n/).map(JSON.parse)};
const pg=await Plugness.open(root,{executable:exe});
try {
 surfaces.node=[];surfaces.daemon=[];
 for(const r of rows){
  surfaces.node.push(await pg.conformance.normalize(r.value,r.names,{input:r.input,ignore:r.ignore}));
  const envelope=await pg.request('conformance.normalize',{value:r.value,names:r.names,input:r.input,ignore:r.ignore});assert.equal(envelope.status,'ok');surfaces.daemon.push(envelope.data.value);
 }
 await assert.rejects(pg.conformance.normalize({},['unknown']));
 await assert.rejects(pg.conformance.normalize({},['time','time']));
 await assert.rejects(pg.conformance.normalize({},[],{ignore:['/bad~2/leaf']}));
}finally{await pg.close();}
surfaces.python=JSON.parse(run(python,[join(base,'tools','conformance','test-conformance-normalizers.py'),root,exe,fixtures]));
surfaces.cli=rows.map(r=>{const result=JSON.parse(run(exe,['--root',root,'--domain','default','--json','conformance','call','conformance.normalize','--params',JSON.stringify({value:r.value,names:r.names,input:r.input,ignore:r.ignore}),'--no-normalize']));assert.equal(result.status,'ok');return result.data.envelope.data.value;});
for(const [name,actual] of Object.entries(surfaces)){
 assert.equal(actual.length,50,name);
 for(let i=0;i<rows.length;i++)assert.deepEqual(actual[i],rows[i].expect,`${name}/normalization-${i}`);
 writeFileSync(join(root,name+'.json'),JSON.stringify(actual));
}
writeFileSync(join(root,'result.json'),JSON.stringify({passed:true,documents:50,surfaces:Object.keys(surfaces),python_sync_async:true,source:'actual product binding and service; pure Rust direct API',scope:'normalization only; not all operation vectors'},null,2));
console.log(JSON.stringify({root,passed:true,documents:50,surfaces:Object.keys(surfaces)}));
