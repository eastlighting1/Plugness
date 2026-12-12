import {difference} from './conformance-compare.mjs';
// Annex F actual surface execution. No operation is substituted with a canned result.
import {Plugness} from '../../bindings/node/index.mjs';
import {spawnSync} from 'node:child_process';
import {readFileSync,writeFileSync,mkdirSync} from 'node:fs';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
const options={};for(let i=2;i<process.argv.length;i+=2){assert(process.argv[i].startsWith('--')&&process.argv[i+1]);options[process.argv[i].slice(2)]=process.argv[i+1];}
for(const name of ['core','rust','python','validator','corpus','out'])assert(options[name],`--${name} required`);
const base=resolve(dirname(fileURLToPath(import.meta.url)),'../..'),out=resolve(options.out),corpus=resolve(options.corpus),core=resolve(options.core),root=join(out,'project');mkdirSync(root,{recursive:true});
const platform=process.platform==='win32'?'windows':'linux',report={schema:1,passed:false,platform,sets:{},failures:[],source:{manifest_sha256:createHash('sha256').update(readFileSync(join(corpus,'MANIFEST.json'))).digest('hex'),binary_sha256:createHash('sha256').update(readFileSync(core)).digest('hex')}};
function child(exe,args,input){const r=spawnSync(exe,args,{input,encoding:'utf8',windowsHide:true,timeout:240000,maxBuffer:64*1024*1024});assert.ifError(r.error);return r;}
function checked(exe,args,input){const r=child(exe,args,input);assert.equal(r.status,0,r.stderr+'\n'+r.stdout);return r.stdout;}
const names={[-32700]:'parse_error',[-32600]:'invalid_request',[-32601]:'method_not_found',[-32602]:'invalid_params',[-32603]:'internal_error'};
function failure(message,code=-32602){return {error:{code:message.startsWith('PLG-')?message:(names[code]??message),reason:message}};}

try{
 checked(resolve(options.validator),[corpus]);checked(resolve(options.python),[join(base,'tools','conformance','conformance-manifest.py'),corpus]);
 const manifest=JSON.parse(readFileSync(join(corpus,'MANIFEST.json')));let rows=[];
 for(const file of manifest.files){const doc=JSON.parse(readFileSync(join(corpus,file.path)));if(options.set&&doc.set!==options.set)continue;for(const vector of doc.vectors){if(!vector.platforms.includes('any')&&!vector.platforms.includes(platform))continue;rows.push({...vector,root,core});report.sets[doc.set]??={vectors:0,executed:0,surfaces:[]};report.sets[doc.set].vectors++;}}
 assert(rows.length,'no selected vectors');
 const minimum={decision:222,'snapshot-id':60,cjson:40,reader:60,fingerprint:34,live:70,hook:24,cmp:50,ledger:106};
 const inventory={};for(const file of manifest.files){const doc=JSON.parse(readFileSync(join(corpus,file.path)));inventory[doc.set]=(inventory[doc.set]??0)+doc.vectors.filter(v=>v.platforms.includes('any')||v.platforms.includes(platform)).length;}
 report.scope=options.set?'selected stored set':'all required sets';
 report.required_set_gaps=Object.entries(minimum).filter(([name,count])=>(inventory[name]??0)<count).map(([name,count])=>({set:name,required:count,stored:inventory[name]??0}));
 report.complete_required_inventory=report.required_set_gaps.length===0&&Boolean(inventory.diag);
 if(!options.set)assert(report.complete_required_inventory,'required conformance set inventory incomplete: '+JSON.stringify(report.required_set_gaps));
 const decisionRows=rows.filter(r=>r.id.startsWith('decision/')&&r.op==='hook.decide');
 if(decisionRows.length){
  for(const name of ['session-tests','hook-core'])assert(options[name],`--${name} required for native decision fixtures`);
  const nativeOut=join(out,'decision-native');mkdirSync(nativeOut,{recursive:true});
  const native=spawnSync(resolve(options['session-tests']),['--exact','conformance_cases::decision_vectors::stored_decision_pipeline_native_surfaces','--nocapture'],{encoding:'utf8',windowsHide:true,timeout:1800000,maxBuffer:64*1024*1024,env:{...process.env,PLUGNESS_DECISION_VECTORS_OUT:nativeOut,PLUGNESS_DECISION_PYTHON:resolve(options.python),PLUGNESS_DECISION_CORE:resolve(options['hook-core']),...(options.bwrap?{PLUGNESS_DECISION_BWRAP:resolve(options.bwrap),PLUGNESS_DECISION_BWRAP_SHA256:options['bwrap-sha256']??''}:{})}});
  writeFileSync(join(nativeOut,'native.stdout.log'),native.stdout??'');writeFileSync(join(nativeOut,'native.stderr.log'),native.stderr??'');assert.ifError(native.error);assert.equal(native.status,0,native.stderr+'\n'+native.stdout);
  const summary=JSON.parse(readFileSync(join(nativeOut,'result.json')));assert.equal(summary.passed,true);assert.deepEqual(summary.ids.sort(),decisionRows.map(r=>r.id).sort());assert.equal(summary.executed_vectors,decisionRows.length);assert.deepEqual([...summary.surfaces].sort(),['cli','daemon','hook','node','python','rust']);
  for(const row of decisionRows)for(const surface of summary.surfaces){const actual=JSON.parse(readFileSync(join(nativeOut,surface,row.id+'.json')));const mismatch=difference(actual,row.expect,row.match==='subset');assert(!mismatch,JSON.stringify({id:row.id,surface,...mismatch}));const file=join(out,surface,row.id+'.json');mkdirSync(dirname(file),{recursive:true});writeFileSync(file,JSON.stringify(actual,null,2)+'\n');}
  report.sets.decision.executed=decisionRows.length;report.sets.decision.surfaces=summary.surfaces;rows=rows.filter(r=>!(r.id.startsWith('decision/')&&r.op==='hook.decide'));
 }
 const hookRows=rows.filter(r=>r.id.startsWith('hook/'));
 if(hookRows.length){
  for(const name of ['session-tests','hook-core'])assert(options[name],`--${name} required for native hook fault fixtures`);
  const nativeOut=join(out,'hook-native');mkdirSync(nativeOut,{recursive:true});
  report.source.hook_fixture_binary_sha256=createHash('sha256').update(readFileSync(resolve(options['hook-core']))).digest('hex');
  const native=spawnSync(resolve(options['session-tests']),['--exact','conformance_cases::hook_vectors::stored_hook_vectors_native_surfaces','--nocapture'],{encoding:'utf8',windowsHide:true,timeout:240000,maxBuffer:64*1024*1024,env:{...process.env,PLUGNESS_HOOK_VECTORS_OUT:nativeOut,PLUGNESS_HOOK_CORE:resolve(options['hook-core'])}});
  writeFileSync(join(nativeOut,'native.stdout.log'),native.stdout??'');writeFileSync(join(nativeOut,'native.stderr.log'),native.stderr??'');assert.ifError(native.error);assert.equal(native.status,0,native.stderr+'\n'+native.stdout);
  const summary=JSON.parse(readFileSync(join(nativeOut,'result.json')));assert.equal(summary.passed,true);assert.deepEqual(summary.ids.sort(),hookRows.map(r=>r.id).sort());assert.equal(summary.executed_vectors,hookRows.length);assert.deepEqual([...summary.surfaces].sort(),['cli','daemon','hook']);
  for(const row of hookRows)for(const surface of summary.surfaces){const actual=JSON.parse(readFileSync(join(nativeOut,surface,row.id+'.json')));const mismatch=difference(actual,row.expect,row.match==='subset');assert(!mismatch,JSON.stringify({id:row.id,surface,...mismatch}));const file=join(out,surface,row.id+'.json');mkdirSync(dirname(file),{recursive:true});writeFileSync(file,JSON.stringify(actual,null,2)+'\n');}
  report.sets.hook.executed=hookRows.length;report.sets.hook.surfaces=summary.surfaces;rows=rows.filter(r=>!r.id.startsWith('hook/'));
 }
 const readerRows=rows.filter(r=>r.id.startsWith('reader/'));
 if(readerRows.length){
  for(const name of ['reader-rust','session-tests'])assert(options[name],`--${name} required for Reader fixtures`);
  const readerFile=manifest.files.find(f=>JSON.parse(readFileSync(join(corpus,f.path))).set==='reader');
  assert(readerFile,'Reader corpus missing');
  const pinned=join(out,'reader-pinned'),session=join(out,'reader-session');
  checked(process.execPath,[join(base,'tools','conformance','test-reader-vectors.mjs'),core,resolve(options['reader-rust']),resolve(options.python),join(corpus,readerFile.path),pinned]);
  mkdirSync(session,{recursive:true});
  const native=spawnSync(resolve(options['session-tests']),['--exact','reader_vectors::reader_stored_session_vectors_and_authenticated_visibility','--nocapture'],{encoding:'utf8',windowsHide:true,timeout:240000,maxBuffer:64*1024*1024,env:{...process.env,PLUGNESS_READER_VECTORS_OUT:session,PLUGNESS_READER_PYTHON:resolve(options.python),PLUGNESS_READER_CORE:core}});
  writeFileSync(join(session,'native.stdout.log'),native.stdout??'');writeFileSync(join(session,'native.stderr.log'),native.stderr??'');assert.ifError(native.error);assert.equal(native.status,0,native.stderr+'\n'+native.stdout);
  const seen=new Set();
  for(const folder of [pinned,session]){
   const summary=JSON.parse(readFileSync(join(folder,'result.json')));assert.equal(summary.passed,true);assert.deepEqual([...summary.surfaces].sort(),['cli','daemon','node','python','rust']);
   const requests=JSON.parse(readFileSync(join(folder,'requests.json')));assert.equal(summary.executed_vectors,requests.length);
   for(const row of requests){assert(!seen.has(row.id),`duplicate Reader fixture ${row.id}`);seen.add(row.id);}
   for(const surface of summary.surfaces){const actual=JSON.parse(readFileSync(join(folder,surface+'.json')));assert.equal(actual.length,requests.length);for(let i=0;i<requests.length;i++){const file=join(out,surface,requests[i].id+'.json');mkdirSync(dirname(file),{recursive:true});writeFileSync(file,JSON.stringify(actual[i],null,2)+'\n');}}
  }
  assert.deepEqual([...seen].sort(),readerRows.map(r=>r.id).sort());
  report.sets.reader.executed=seen.size;report.sets.reader.surfaces=['rust','node','daemon','cli','python'];
  rows=rows.filter(r=>!r.id.startsWith('reader/'));
 }
 if(rows.length){
 const pure=new Set(['canonicalize','snapshot.id','blueprint.hash','fingerprint.hash','combine','cmp.cost','cmp.cachekey','cmp.scale','cmp.retry','cmp.claim-order','task.transition','live.effective','live.set','config.explain']);
 for(const row of rows)assert(pure.has(row.op),`fixture_adapter_required: ${row.id} (${row.op})`);
 if(rows.some(r=>r.op==='config.explain'))writeFileSync(join(root,'plugness.onto.ttl'),'@prefix plg: <https://plugness.dev/onto#> . <urn:conformance> a plg:Project .\n');
 const requests=join(out,'requests.json');writeFileSync(requests,JSON.stringify(rows));
 const outputs={rust:checked(resolve(options.rust),[],rows.map(JSON.stringify).join('\n')+'\n').trim().split(/\r?\n/).map(JSON.parse),node:[],daemon:[],cli:[]};
 const pg=await Plugness.open(root,{executable:core,timeoutMs:30000});const expected=[];
 try{
  for(let i=0;i<rows.length;i++){
   const row=rows[i],parameters={operation:row.op,params:row.input,normalize:false};
   const normalize=value=>pg.conformance.normalize(value,row.normalize??['time','pid','rand','paths'],{input:row.input,ignore:row.ignore??[]});
   outputs.rust[i]=await normalize(outputs.rust[i]);expected.push(await normalize(row.expect));
   try{outputs.node.push(await normalize({result:(await pg.conformance.call(parameters)).envelope.data}));}catch(e){if(typeof e.code!=='number')throw e;outputs.node.push(await normalize(failure(e.message,e.code)));}
   try{const r=await pg.request('conformance.call',parameters);assert.equal(r.status,'ok');outputs.daemon.push(await normalize({result:r.data.envelope.data}));}catch(e){if(typeof e.code!=='number')throw e;outputs.daemon.push(await normalize(failure(e.message,e.code)));}
   const cli=child(core,row.op==='config.explain'?['--root',root,'--domain','default','--json','explain',row.input.code]:['--root',root,'--domain','default','--json','conformance','call',row.op,'--params',JSON.stringify(row.input),'--no-normalize']);const value=JSON.parse(cli.stdout);
   if(value.status==='ok'){assert.equal(cli.status,0);outputs.cli.push(await normalize({result:row.op==='config.explain'?value.data:value.data.envelope.data}));}
   else{assert.notEqual(cli.status,0);outputs.cli.push(await normalize(failure(value.data.reason)));}
   if((i+1)%25===0||i+1===rows.length)console.error(`Rust/Node/daemon/CLI operations ${i+1}/${rows.length}; Python and comparisons follow`);
  }
 }finally{await pg.close();}
 outputs.python=JSON.parse(checked(resolve(options.python),[join(base,'tools','conformance','conformance-cross.py'),core,root,requests]));
 for(const [surface,actual] of Object.entries(outputs)){
  assert.equal(actual.length,rows.length);
  for(let i=0;i<rows.length;i++){
   const row=rows[i];if(!row.surfaces.includes(surface))continue;
   const file=join(out,surface,row.id+'.json');mkdirSync(dirname(file),{recursive:true});writeFileSync(file,JSON.stringify(actual[i],null,2)+'\n');
   if(row.op==='config.explain')for(const key of ['cause','resolution','example'])assert(typeof actual[i]?.result?.[key]==='string'&&actual[i].result[key].trim().length>0,row.id+'/'+surface+'/'+key);
   const d=difference(actual[i],expected[i],row.match==='subset')??difference(actual[i],outputs.rust[i]);
   if(d){const failure={id:row.id,surface,platform,...d};report.failures.push(failure);console.error(JSON.stringify(failure));}
   const set=report.sets[row.id.split('/')[0]];if(!set.surfaces.includes(surface))set.surfaces.push(surface);
  }
 }
 for(const row of rows)report.sets[row.id.split('/')[0]].executed++;
 }
 report.passed=report.failures.length===0;report.python_sync_async=true;
}catch(error){report.failures.push({id:'runner',surface:'runner',platform,pointer:'',actual:String(error),expected:'successful fixture materialization and operation execution'});console.error(String(error));}
writeFileSync(join(out,'result.json'),JSON.stringify(report,null,2)+'\n');console.log(JSON.stringify(report));if(!report.passed)process.exitCode=1;
