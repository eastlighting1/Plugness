// SPDX declaration review plus exact dependency license texts for distribution.
import {spawnSync} from 'node:child_process';
import {readFileSync,writeFileSync,readdirSync,statSync,mkdirSync} from 'node:fs';
import {resolve,dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
const root=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const packages=new Map();
for(const [workspace,dir] of [['plugness','.'],['fuzz','fuzz'],['fuzz/libfuzzer','fuzz/libfuzzer']]){
 const manifest=resolve(root,dir,'Cargo.toml');
 const checked=spawnSync(process.execPath,[resolve(root,'tools/audit/licenses.mjs'),manifest],{encoding:'utf8'});
 if(checked.status!==0)throw Error(checked.stderr);
 const r=spawnSync('cargo',['metadata','--offline','--locked','--format-version','1','--manifest-path',manifest],{encoding:'utf8',maxBuffer:32*1024*1024});
 if(r.status!==0)throw Error(r.stderr);
 for(const p of JSON.parse(r.stdout).packages){
  const key=p.name+'@'+p.version; if(p.source===null&&!p.manifest_path.includes('vendor'))continue;
  if(packages.has(key)) {packages.get(key).workspaces.push(workspace);continue;}
  const dir=dirname(p.manifest_path), texts=[];
  const candidates=new Set(readdirSync(dir).filter(n=>/^(LICENSE|LICENCE|COPYING|NOTICE|UNLICENSE|MIT-LICENSE|Apache-LICENSE)/i.test(n)));
  if(p.license_file)candidates.add(p.license_file);
  for(const name of [...candidates].sort()){
   const path=join(dir,name);if(!statSync(path).isFile())continue;
   const text=readFileSync(path,'utf8');texts.push({file:name,sha256:createHash('sha256').update(text).digest('hex'),text});
  }
  if(!texts.length){
   const upstream={oxrdf:'oxigraph-0a6f4b3',oxsdatatypes:'oxigraph-0a6f4b3',spargebra:'oxigraph-0a6f4b3',spareval:'oxigraph-716dfca',sparopt:'oxigraph-f4a45e1','winapi-i686-pc-windows-gnu':'winapi-0.3.9','winapi-x86_64-pc-windows-gnu':'winapi-0.3.9'}[p.name];
   if(upstream){const file=upstream+'-LICENSE-MIT';const text=readFileSync(resolve(root,'ci/notices',file),'utf8');texts.push({file,sha256:createHash('sha256').update(text).digest('hex'),text,provenance:'ci/notices/provenance.json'});}
   else if(['r-efi','unicode-casefold'].includes(p.name)){
    const text=readFileSync(resolve(root,'LICENSE-APACHE'),'utf8');texts.push({file:'Apache-2.0 standard license',sha256:createHash('sha256').update(text).digest('hex'),text,provenance:'Selected Apache-2.0 alternative explicitly declared by crate metadata. Crate has no separate license file; preserve package authors below. This is a standard license text, not a recovered upstream notice.'});
   }
  }
  packages.set(key,{authors:p.authors,name:p.name,version:p.version,license:p.license,source:p.source,workspaces:[workspace],texts});
 }
}
const entries=[...packages.values()].sort((a,b)=>(a.name+'@'+a.version).localeCompare(b.name+'@'+b.version));
const missing=entries.filter(p=>!p.texts.length).map(p=>p.name+'@'+p.version);
mkdirSync(resolve(root,'tracking'),{recursive:true});
const report=JSON.stringify({schema:1,scope:'locked build and test dependencies; includes platform-specific and development dependencies',missing,packages:entries},null,2);
writeFileSync(resolve(root,'tracking/M7-license-notices.json'),report);
writeFileSync(resolve(root,'ci/notices/THIRD-PARTY-NOTICES.json'),report);
console.log(JSON.stringify({packages:entries.length,missing}));process.exitCode=missing.length?1:0;
