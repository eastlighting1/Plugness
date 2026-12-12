// Real Reader query surfaces; all expectations are versioned, never generated from actual output.
import {Plugness} from '../../bindings/node/index.mjs';
import {spawnSync} from 'node:child_process';
import {mkdirSync,readFileSync,writeFileSync} from 'node:fs';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const base=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const [exeArg,rustArg,pythonArg,corpusArg,outArg]=process.argv.slice(2);
assert(outArg,'CORE RUST_MATERIALIZER PYTHON CORPUS OUTPUT required');
const exe=resolve(exeArg),rust=resolve(rustArg),python=resolve(pythonArg),corpus=resolve(corpusArg),out=resolve(outArg);
mkdirSync(out,{recursive:true});
function run(executable,args,readerCli=false){const r=spawnSync(executable,args,{encoding:'utf8',windowsHide:true,timeout:180000,maxBuffer:32*1024*1024});assert.ifError(r.error);const parsed=JSON.parse(r.stdout);assert(r.status===0||(readerCli&&r.status===(parsed.data?.cause==='config_error'?3:1)&&parsed.data?.status==='error'),r.stderr+'\n'+r.stdout);return parsed;}
run(python,[join(base,'tools','conformance','conformance-manifest.py'),dirname(dirname(corpus))]);
const rows=process.env.PLUGNESS_READER_MATERIALIZED?JSON.parse(readFileSync(rust)):run(rust,[corpus,join(out,'projects'),'run']);
const rowsPath=join(out,'requests.json');writeFileSync(rowsPath,JSON.stringify(rows));
const surfaces={rust:rows.map(r=>r.actual),node:[],daemon:[],cli:[]};
for(const row of rows){
 const pg=await Plugness.open(row.root,{executable:exe,timeoutMs:30000});
 try {
  surfaces.node.push({result:await pg.reader.query(row.input)});
  const response=await pg.request('reader.query',row.input);assert.equal(response.status,'ok',row.id);
  surfaces.daemon.push({result:response.data});
 }finally{await pg.close();}
 const params={...row.input};delete params.operation;
 const response=run(exe,['--root',row.root,'--domain','default','--json','read',row.input.operation,'--params',JSON.stringify(params)],true);
 assert.equal(response.status,'ok',row.id);surfaces.cli.push({result:response.data});
}
surfaces.python=run(python,[join(base,'tools','conformance','test-reader-vectors.py'),exe,rowsPath]);
function subset(actual,expected,path){
 if(Array.isArray(expected)){assert.deepEqual(actual,expected,path);}
 else if(expected!==null&&typeof expected==='object'){assert(actual!==null&&typeof actual==='object',path);for(const [k,v] of Object.entries(expected))subset(actual[k],v,path+'/'+k);}
 else assert.deepEqual(actual,expected,path);
}
for(const [surface,actual] of Object.entries(surfaces)){
 assert.equal(actual.length,rows.length,surface);
 for(let i=0;i<rows.length;i++){
  subset(actual[i],rows[i].expect,surface+'/'+rows[i].id);
  if(actual[i].result?.status==='error')assert.deepEqual(actual[i].result.result,{},surface+'/'+rows[i].id+'/no-success-result');
  assert.deepEqual(actual[i],surfaces.rust[i],surface+'/'+rows[i].id+'/parity');
 }
 writeFileSync(join(out,surface+'.json'),JSON.stringify(actual,null,2));
}
const report={passed:true,stored_vectors:JSON.parse(readFileSync(corpus)).vectors.length,executed_vectors:rows.length,surfaces:Object.keys(surfaces),python_sync_async:true,scope:rows.every(r=>r.input.operation==='run_config')?'admitted native session attempt projections':'operator pinned snapshot projections'};
writeFileSync(join(out,'result.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report));
