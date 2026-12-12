// Executes mandatory audit tools. Missing tools/findings are failures, never passes.
import {spawnSync} from 'node:child_process';
import {writeFileSync,mkdirSync} from 'node:fs';
import {resolve,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
const root=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const guard=spawnSync(process.execPath,[resolve(root,'tools/audit/security-patches.mjs')],{encoding:'utf8'});
if(guard.status!==0)throw Error(guard.stderr);
const records=[];
for(const [workspace,dir] of [['plugness','.'],['fuzz','fuzz'],['fuzz/libfuzzer','fuzz/libfuzzer']]) {
 for(const [tool,args] of [
  ['deny',['deny','--manifest-path',resolve(root,dir,'Cargo.toml'),'--config',resolve(root,'ci/deny.toml'),'check']],
  ['audit',['audit','--file',resolve(root,dir,'Cargo.lock'),'--json']]
 ]) {
  const r=spawnSync('cargo',args,{cwd:root,encoding:'utf8',timeout:300000,maxBuffer:16*1024*1024,windowsHide:true});
  records.push({workspace,tool,exit:r.status,error:r.error?.message??null,stdout:r.stdout??'',stderr:r.stderr??'',passed:r.status===0});
 }
}
mkdirSync(resolve(root,'tracking'),{recursive:true});
writeFileSync(resolve(root,'tracking/M7-dependency-audit.json'),JSON.stringify({schema:1,records,passed:records.every(r=>r.passed)},null,2));
console.log(JSON.stringify(records.map(({workspace,tool,exit,passed})=>({workspace,tool,exit,passed})),null,2));
process.exitCode=records.every(r=>r.passed)?0:1;
