import {spawnSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync,existsSync} from 'node:fs';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const implement=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
assert(process.argv[2],'bundle required');
const bundle=resolve(process.argv[2]),suffix=process.platform==='win32'?'.exe':'';
mkdirSync(join(implement,'target'),{recursive:true});
const root=mkdtempSync(join(implement,'target','m7-examples-'));
function run(exe,args,input){const r=spawnSync(join(bundle,exe+suffix),args,{input,encoding:'utf8',windowsHide:true,timeout:30000,maxBuffer:16*1024*1024});assert.ifError(r.error);assert.equal(r.status,0,r.stdout+r.stderr);return r.stdout;}
const results=[];
// Independent authored contract: do not derive these expectations from either
// frontend or the embedded preset list. Equal omissions must fail this test.
const expected={
 starter:{file:'assistant',roles:{assistant:{tools:['Read'],instructions:'Read the project and help answer the task.',fs:'read_only'}}},
 readonly:{file:'explorer',roles:{explorer:{tools:['Read'],instructions:'Explore the project and report findings without changing files.',fs:'read_only'}}},
 reviewer:{file:'reviewer',roles:{reviewer:{tools:['Read'],instructions:'Review the project and report findings, evidence, and unchecked items.',fs:'read_only'}}},
 'code-worker':{file:'coder',roles:{coder:{tools:['Bash','Read','Write'],instructions:'Fix the code so that the tests of the repository pass.',fs:'workcell'}}},
 'net-closed':{file:'offline-worker',roles:{'offline-worker':{tools:['Bash','Read','Write'],instructions:'Work on the project without network access.',fs:'workcell'}}},
 'shield-basic':{file:'guarded',roles:{guarded:{tools:['Read'],instructions:'Read the project and report findings while protecting sensitive content.',fs:'read_only'}}},
 'multi-agent':{file:'agents',roles:{lead:{tools:['Read'],instructions:'Split the task, delegate coding to the worker, and check the result.',fs:'read_only'},worker:{tools:['Bash','Read','Write'],instructions:'Make the change that the delegated task asks for and report what you did.',fs:'workcell'}}},
};
for(const preset of ['starter','readonly','reviewer','code-worker','net-closed','shield-basic','multi-agent']){
 const compiled=[];
 for(const frontend of ['yaml','onto']){
  const dir=join(root,frontend,preset);mkdirSync(dir,{recursive:true});
  run('plugness',['--root',dir,'--json','init','--frontend',frontend,'--preset',preset]);
  const contract=expected[preset];
  const source=frontend==='yaml'?`.plugness/blueprints/${contract.file}.yaml`:`.plugness/onto/blueprints/${contract.file}.ttl`;
  assert(existsSync(join(dir,source)),`${preset}/${frontend}: required authored Blueprint file ${source} missing`);
  assert(existsSync(join(dir,frontend==='yaml'?'plugness.yaml':'plugness.onto.ttl')));
  const input=[{jsonrpc:'2.0',id:1,method:'handshake',params:{protocol:1,irVersions:['plugness.dev/ir/v1alpha1'],core:{name:'plugness',version:'0.1.0'}}},{jsonrpc:'2.0',id:2,method:'compile',params:{root:dir}}].map(JSON.stringify).join('\n')+'\n';
  const replies=run('plugness-frontend-'+frontend,[],input).trim().split(/\r?\n/).map(JSON.parse);
  assert(!replies[1].error,JSON.stringify(replies[1]));assert(replies[1].result.ir,preset+"/"+frontend+": "+JSON.stringify(replies[1]));
  const resources=replies[1].result.ir.resources.map(({origin,...resource})=>resource);
  const blueprints=resources.filter(r=>r.kind==='Blueprint');
  assert.deepEqual(blueprints.map(r=>r.name).sort(),Object.keys(contract.roles).sort(),`${preset}/${frontend}: authored Blueprint inventory`);
  for(const blueprint of blueprints){
   const role=contract.roles[blueprint.name];
   assert.deepEqual([...blueprint.spec.tools].sort(),role.tools,`${preset}/${frontend}/${blueprint.name}: tool port`);
   assert.equal(blueprint.spec.instructions.trim(),role.instructions);
   assert.equal(blueprint.spec.fence.fs,role.fs);
   assert.equal(blueprint.spec.fence.net,'off');
  }
  if(preset==='reviewer'){
   const check=resources.find(r=>r.kind==='Check'&&r.name===blueprints[0].spec.check);
   assert(check,'reviewer must reference a defined Check');
   assert.deepEqual([...check.spec.schema.required].sort(),['evidence','findings','unchecked_items']);
  }
  if(preset==='shield-basic'){
   assert(blueprints[0].spec.shield.includes('shield-basic'));
   assert(resources.some(r=>r.kind==='Shield'&&r.name==='shield-basic'));
  }
  if(preset==='multi-agent'){
   const lead=blueprints.find(r=>r.name==='lead');
   assert.equal(lead.spec.handle,'lead@default');
   assert.equal(blueprints.find(r=>r.name==='worker').spec.handle,'worker@default');
   assert(lead.spec.delegate.some(r=>r.to==='worker'));
   assert(lead.spec.links.allow.some(r=>r.to==='worker'));
  }
  compiled.push(resources);
 }
 assert.deepEqual(compiled[0],compiled[1],preset);
 results.push({preset,frontends:['yaml','onto'],compile:true,equal_resources:true,independent_blueprint_contract:true});
}
writeFileSync(join(root,'results.json'),JSON.stringify(results,null,2));
console.log(JSON.stringify({root,projects:14,presets:7,passed:true}));
