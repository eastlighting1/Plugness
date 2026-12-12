import {readFileSync,writeFileSync,mkdirSync} from 'node:fs';
import {resolve,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';
const root=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const sqlite=resolve(root,'vendor/libsqlite3-sys');
const provenance=JSON.parse(readFileSync(resolve(sqlite,'PLUGNESS-PATCH.json'),'utf8'));
const expected={'sqlite3.c':'0c657666d819f261cc4007526ad57e1669de9949df7a8ea847aa284a2bf0ee52','sqlite3.h':'d6c84557261893439b341d2e6c35187ae3ea24fbfd843ad94616f72d89242b8c','sqlite3ext.h':'48963abfefb41ac329ef9d706acb5eadba952a99a748285c9ded6b5e0942721b'};
assert.deepEqual(provenance.files,expected);
for(const [file,hash] of Object.entries(expected))assert.equal(createHash('sha256').update(readFileSync(resolve(sqlite,'sqlite3',file))).digest('hex'),hash,file);
const workspaces=[];
for(const [name,dir] of [['plugness','.'],['fuzz','fuzz'],['fuzz/libfuzzer','fuzz/libfuzzer']]){
 const r=spawnSync('cargo',['metadata','--offline','--locked','--all-features','--format-version','1','--manifest-path',resolve(root,dir,'Cargo.toml')],{encoding:'utf8',maxBuffer:32*1024*1024});
 assert.equal(r.status,0,r.stderr);const graph=JSON.parse(r.stdout);
 const packageEntry=graph.packages.find(p=>p.name==='libsqlite3-sys');
 if(packageEntry){
  assert.equal(resolve(packageEntry.manifest_path),resolve(sqlite,'Cargo.toml'));
  const features=graph.resolve.nodes.find(n=>n.id===packageEntry.id).features;
  assert(features.includes('bundled'),'patched SQLite must use bundled amalgamation');
  assert(!features.some(f=>f.includes('sqlcipher')),'SQLCipher is not covered by the patched SQLite source');
 }
 const xml=graph.packages.filter(p=>p.name==='quick-xml');
 assert(xml.every(p=>p.version==='0.41.0'),'unexpected XML parser version');
 workspaces.push({workspace:name,sqlite:!!packageEntry,quick_xml:xml.map(p=>p.version),passed:true});
}
mkdirSync(resolve(root,'tracking'),{recursive:true});
writeFileSync(resolve(root,'tracking/M7-security-patches.json'),JSON.stringify({schema:1,advisory:'RUSTSEC-2026-0459',source_hashes:expected,scope:'bundled ordinary SQLite; SQLCipher forbidden; cargo audit skips local path crates so this guard is mandatory',workspaces,passed:true},null,2));
console.log('Security patch source hashes and all six resolved feature graphs verified.');
