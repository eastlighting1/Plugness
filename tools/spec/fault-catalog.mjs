// F6 coverage is a structural check, never an executable PASS claim.
import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {resolve,dirname} from 'node:path';
import assert from 'node:assert/strict';
const root=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const specification=readFileSync(resolve(root,'docs/design/SRS-Annexes/F-verification-specification.md'),'utf8');
const rows=[...specification.matchAll(/^\| VT-FLT-(\d+) \|([^\n]+)$/gm)].map(m=>({id:Number(m[1]),columns:m[2].split('|').map(s=>s.trim())}));
assert.equal(rows.length,49);
const faults=rows.filter(r=>r.id>=4&&r.id<=48).map(r=>({id:`VT-FLT-${String(r.id).padStart(2,'0')}`,set:/\bPR\b/.test(r.columns[1])?'PR':'N',parameters:r.columns[1]}));
assert.equal(faults.filter(r=>r.set==='PR').length,30);
assert.equal(faults.filter(r=>r.set==='N').length,15);
const matrix={F1:[10],F2:[14],F3:[15],F4:[6,16],F5:[17],F6:[13],F7:[18],F8:[19,20,21],F9:[22],F10:[8,9],F11:[24],F12:[23],F13:[25],F14:[11],F15:[12,26]};
for(const ids of Object.values(matrix))for(const id of ids)assert(faults.some(f=>f.id===`VT-FLT-${String(id).padStart(2,'0')}`));
const set=process.argv[2]??'all';assert(['all','PR','N'].includes(set));
console.log(JSON.stringify({structural_check:true,executable_verdict:false,matrix, faults:faults.filter(r=>set==='all'||r.set===set)},null,2));
