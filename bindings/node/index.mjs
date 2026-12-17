import {prepareRuntime} from './runtime.mjs';
import net from 'node:net';
import {readFile,mkdtemp,chmod,rm,realpath} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import {spawn} from 'node:child_process';
export class PlugnessError extends Error {
 constructor(envelope){super(envelope.diagnostics?.[0]?.message??envelope.data?.reason??'Plugness operation failed');this.name='PlugnessError';this.code=envelope.diagnostics?.[0]?.code??'PLG-9056';this.diagnostics=envelope.diagnostics??[];this.data=envelope.data;}
}
const MAX_LINE=8*1024*1024;
// The executable inside the package does not work without its frontends beside it.
const own=async file=>{try{return await realpath(file)===await realpath(fileURLToPath(new URL('./bin/plugness.exe',import.meta.url)));}catch{return false;}};
export class Plugness {
 static async open(root,options={}) {
  const timeoutMs=options.timeoutMs??10000;
  if(!Number.isSafeInteger(timeoutMs)||timeoutMs<=0||timeoutMs>2147483647)throw new TypeError('timeoutMs must be a positive integer no greater than 2147483647');
  const pg=new Plugness();pg.root=await realpath(root);let endpoint=options.endpoint,tokenPath=options.tokenPath;
  try {
   if(!endpoint){pg.directory=await mkdtemp(path.join(tmpdir(),'plugness-'));if(!options.executable||await own(options.executable))options={...options,executable:prepareRuntime()};if(process.platform!=='win32')await chmod(pg.directory,0o700);pg.home=path.join(pg.directory,'run');tokenPath=path.join(pg.home,'operator.token');pg.child=spawn(options.executable,['--root',pg.root,'--domain',options.domain??'default','serve'],{env:{...process.env,PLUGNESS_HOME:pg.home},stdio:'ignore',windowsHide:true});pg.child.on('error',e=>pg.fail(e));}
   if(!tokenPath)throw new TypeError('tokenPath must be explicitly supplied for an existing endpoint');
   const deadline=Date.now()+timeoutMs;let token;
   while(true){try{token=(await readFile(tokenPath,'utf8')).trim();break;}catch(e){if(!pg.child||Date.now()>=deadline)throw e;await new Promise(r=>setTimeout(r,20));}}
   if(!/^[0-9a-f]{64}$/.test(token))throw new Error('invalid operator token file');
   if(pg.child) endpoint=process.platform==='win32'?'\\\\.\\pipe\\plugness-'+createHash('sha256').update((await realpath(pg.home)).toLowerCase()).digest('hex').slice(0,16):path.join(pg.home,'plugness.sock');
   let timer;
   try {
    await Promise.race([
     new Promise((_,reject)=>{timer=setTimeout(()=>reject(new Error('IPC connection handshake timed out')),Math.max(0,deadline-Date.now()));}),
     (async()=>{
      // A managed daemon may write its token before the pipe starts listening.
      while (!pg.closed) {
       const socket = net.createConnection(endpoint);
       pg.socket = socket;
       try {
        await new Promise((resolve,reject)=>{
         socket.once('connect',resolve);
         socket.once('error',reject);
         socket.once('close',()=>reject(new Error('IPC connection closed')));
        });
        break;
       } catch (error) {
        socket.destroy();
        if (!pg.child || pg.child.exitCode !== null || Date.now() >= deadline ||
            !['ENOENT','ECONNREFUSED'].includes(error.code)) throw error;
        await new Promise(resolve=>setTimeout(resolve,25));
       }
      }
      if (pg.closed) throw new Error('IPC connection closed');
      pg.socket.on('data',bytes=>pg.receive(bytes));pg.socket.on('error',e=>pg.fail(e));pg.socket.on('close',()=>pg.fail(new Error('IPC connection closed')));
      await pg.request('ipc.hello',{protocol:1,role:'operator',token,client:{name:'plugness-node',version:'0.1.6',language:'node'}});
     })()
    ]);
   }finally{clearTimeout(timer);token='';}
   pg.callbackOptions={endpoint,tokenPath,domain:options.domain};return pg;
  }catch(e){await pg.close();throw e;}
 }
 constructor(){this.pending=new Map();this.sequence=0;this.buffer=Buffer.alloc(0);this.eventQueue=[];this.eventWaiters=[];this.closed=false;this.sessions=new Set();this.callbackTasks=new Set();this.backendClosers=new Set();this.callbackActive=0;this.backends={use:(name,impl)=>this.registerBackend(name,impl)};this.extensions={rule:(name,fn)=>this.registerCallback(name,'rule',fn),scanner:(name,fn)=>this.registerCallback(name,'scanner',fn),classifier:(name,fn)=>this.registerCallback(name,'classifier',fn)};}
 fail(error){if(!this.closed)this.streamError=error;for(const p of this.pending.values())p.reject(error);this.pending.clear();for(const waiter of this.eventWaiters.splice(0))waiter(this.streamError&&!this.closed?{error:this.streamError}:{done:true});}
 receive(bytes){this.buffer=Buffer.concat([this.buffer,bytes]);while(true){const end=this.buffer.indexOf(10);if(end<0){if(this.buffer.length>MAX_LINE)this.socket.destroy(new Error('IPC line limit'));return;}if(end+1>MAX_LINE){this.socket.destroy(new Error('IPC line limit'));return;}const line=this.buffer.subarray(0,end);this.buffer=this.buffer.subarray(end+1);let value;try{value=JSON.parse(line);}catch{this.socket.destroy(new Error('invalid IPC JSON'));return;}for(const message of Array.isArray(value)?value:[value]){if(message.method==='event'){const item={value:message.params.event,done:false};const waiter=this.eventWaiters.shift();if(waiter)waiter(item);else if(this.eventQueue.length<1024)this.eventQueue.push(item);else this.socket.destroy(new Error('event backpressure'));continue;}const p=this.pending.get(message.id);if(!p)continue;this.pending.delete(message.id);p.cleanup();if(message.error)p.reject(Object.assign(new Error(message.error.message),message.error));else p.resolve(message.result);}}}
 request(method,params={},signal){if(this.closed)return Promise.reject(new Error('closed'));const id=++this.sequence;return new Promise((resolve,reject)=>{const cancel=()=>{if(this.pending.has(id))this.socket.write(JSON.stringify({jsonrpc:'2.0',method:'ipc.cancel',params:{id}})+'\n');};this.pending.set(id,{resolve,reject,cleanup:()=>signal?.removeEventListener('abort',cancel)});signal?.addEventListener('abort',cancel,{once:true});const wire=JSON.stringify({jsonrpc:'2.0',id,method,params})+'\n';if(Buffer.byteLength(wire)>MAX_LINE){this.pending.delete(id);reject(new Error('IPC line limit'));return;}this.socket.write(wire);if(signal?.aborted)cancel();});}
 async call(method,params={},options={}){const envelope=await this.request(method,params,options.signal);if(envelope.status==='error')throw new PlugnessError(envelope);return envelope.data;}
 async *events(){while(!this.closed){const item=this.eventQueue.shift()??await new Promise(resolve=>this.eventWaiters.push(resolve));if(item.error)throw item.error;if(item.done)return;yield item.value;}}
 async validate(params={},options={}){return this.call('config.validate',params,options);}
 async plan(params={},options={}){return this.call('config.plan',params,options);}
 async apply(params={},options={}){return this.call('config.apply',params,options);}
 async run(blueprint,params={},options={}){let request;if(typeof blueprint==='object'){request={...blueprint};options={...params,onApproval:request.onApproval,signal:request.signal};delete request.onApproval;delete request.signal;}else{request={...params,blueprint};}if(typeof request.blueprint!=='string'||(!request.brief&&!request.brief_file))throw new PlugnessError({diagnostics:[{code:'PLG-9056',message:'invalid_params'}],data:{reason:'invalid_params'}});const data=await this.call('session.run',request,options);const session=new Session(this,data);if(options.onApproval)session.startApprovals(options.onApproval);if(options.signal){const stop=()=>{session.cancel().catch(()=>{});};options.signal.addEventListener('abort',stop,{once:true});session.abortCleanup=()=>options.signal.removeEventListener('abort',stop);if(options.signal.aborted)stop();}return session;}
 async close(){if(this.closed||this.closing)return;this.closing=true;await Promise.allSettled([...this.sessions].map(session=>session.close()));await Promise.allSettled([...this.backendClosers].map(close=>Promise.race([close(),new Promise(resolve=>setTimeout(resolve,5000).unref())])));this.closed=true;await this.callbackPump?.close();this.socket?.destroy();this.fail(new Error('closed'));if(this.child&&this.child.exitCode===null){this.child.kill();await new Promise(resolve=>{this.child.once('exit',resolve);setTimeout(resolve,2000).unref();});}if(this.directory)await rm(this.directory,{recursive:true,force:true,maxRetries:30,retryDelay:100}).catch(()=>{});}
}
for(const [property,prefix] of Object.entries({reader:'reader',ir:'ir',live:'live',control:'control',approvals:'approval',ledger:'ledger',tasks:'task',hub:'hub',knowledge:'knowledge',watch:'watch',trail:'trail',cache:'cache',hook:'hook',conformance:'conformance'}))Object.defineProperty(Plugness.prototype,property,{get(){return new Proxy({}, {get:(_,method)=>prefix==='conformance'&&method==='normalize'?async(value,names,options={})=>(await this.call('conformance.normalize',{value,names,...(options.input===undefined?{}:{input:options.input}),...(options.ignore===undefined?{}:{ignore:options.ignore})},options)).value:async(params={},options={})=>this.call(prefix+'.'+String(method).replace(/[A-Z]/g,c=>'_'+c.toLowerCase()),params,options)});}});
for (const [name, method] of Object.entries({drift:'config.drift',explain:'config.explain',diff:'config.diff',freeze:'config.freeze',convert:'config.convert',goldenVerify:'golden.verify',doctor:'doctor.run',serve:'serve.start'})) Plugness.prototype[name]=async function(params={},options={}){return this.call(method,params,options);};

Plugness.prototype.registerCallback=async function(name,kind,fn){
 if(typeof fn!=='function')throw new TypeError('callback function required');
 this.callbackPumpPromise??=Plugness.open(this.root,this.callbackOptions);
 this.callbackPump=await this.callbackPumpPromise;
 const {registration}=await this.call('library.callback.register',{name,kind});
 let active=true;
 const task=(async()=>{while(active&&!this.closed){const job=await this.callbackPump.call('library.callback.next',{registration});if(!job){await new Promise(r=>setTimeout(r,20));continue;}if(this.callbackActive>=8){await this.callbackPump.call('library.callback.complete',{registration,id:job.id,response:null});continue;}this.callbackActive++;let response=null;try{response=await fn(job.request);}catch{}finally{this.callbackActive--;}if(!this.closed)await this.callbackPump.call('library.callback.complete',{registration,id:job.id,response});}})().catch(()=>{});
 this.callbackTasks.add(task);task.finally(()=>this.callbackTasks.delete(task));
 const unregister=async()=>{active=false;await this.call('library.callback.unregister',{registration});};unregister.registration=registration;return unregister;};

Plugness.prototype.registerBackend=async function(name,impl){
 if(impl?.interface!=='CacheStore'||typeof impl.create!=='function'||typeof impl.handshake!=='function')throw new TypeError('CacheStore interface, handshake and instance factory required');
 const instances=new Map();let next=0;
 const invoke=async job=>{
  if(job.action==='handshake')return await impl.handshake(job.request);
  if(job.action==='create'){const adapter=await impl.create();if(typeof adapter?.call!=='function'||typeof adapter.close!=='function')throw new TypeError('call and close required');const instance=String(++next);instances.set(instance,adapter);return {instance};}
  if(job.action==='close'){const adapter=instances.get(job.instance);if(!adapter)throw new Error('unknown instance');instances.delete(job.instance);await adapter.close();return {closed:true};}
  if(job.action==='stall'){if(typeof impl.fixtures?.stall!=='function')return null;await impl.fixtures.stall(job.duration_ms);return {finished:true};}
  if(job.action==='secret_probe'){
   let stdout='',stderr='',error='';const out=process.stdout.write,err=process.stderr.write;
   process.stdout.write=function(chunk,...args){stdout+=(String(chunk)).slice(0,4096);const cb=args.find(v=>typeof v==='function');cb?.();return true;};
   process.stderr.write=function(chunk,...args){stderr+=(String(chunk)).slice(0,4096);const cb=args.find(v=>typeof v==='function');cb?.();return true;};
   try{const a=await impl.create();try{await a.call('conformance','__conformance_secret_probe',{sentinel:job.sentinel},500);}catch(e){error=String(e);}finally{await a.close();}}catch(e){error=String(e);}finally{process.stdout.write=out;process.stderr.write=err;}return {stdout,stderr,error};
  }
  if(job.action==='call'){const adapter=instances.get(job.instance);if(!adapter)return {error:{reason:'backend_unavailable'}};try{return {ok:await adapter.call(job.domain,job.operation,job.params,job.deadline_ms)};}catch(e){return {error:{reason:e.reason??'backend_unavailable'}};}}
  return null;
 };
 const unregister=await this.registerCallback(name,'backend',invoke);
 const close=async()=>{this.backendClosers.delete(close);for(const adapter of instances.values())await adapter.close();instances.clear();await unregister();};
 try{const report=await this.call('library.backend.admit',{registration:unregister.registration,interface:impl.interface});this.backendClosers.add(close);return {report,close};}catch(e){await close();throw e;}
};
export class Session {
 constructor(pg,data){this.pg=pg;this.id=data.session_id;this.taskId=data.task_id;this.attemptId=data.attempt_id;this.clients=new Set();this.approvals=new Set();this.closed=false;pg.sessions.add(this);this.control={stop:()=>this.command('stop'),pause:()=>this.command('pause'),resume:(params={})=>this.command('resume',params),steer:text=>this.command('steer',{text}),changeClass:value=>this.command('change-class',{class:value})};}
 command(command,params={}){return this.pg.call('control.send',{session:this.id,command,...params});}
 cancel(){return this.control.stop();}
 /* Short questions keep the connection free for approvals and commands. */ async result({wait=true,timeout_ms,...params}={}){const end=timeout_ms===undefined?Infinity:Date.now()+timeout_ms;for(;;){const value=await this.pg.call('session.result',{session_id:this.id,...params,wait:false});if(!wait||value.final||value.awaiting_acceptance||Date.now()>=end)return value;await new Promise(resolve=>setTimeout(resolve,Math.min(200,Math.max(0,end-Date.now()))));}}
 async *events(){const client=await Plugness.open(this.pg.root,this.pg.callbackOptions);this.clients.add(client);try{await client.call('events.subscribe',{session:this.id,from_seq:0});for await(const event of client.events()){if(event.session===this.id)yield event;}}finally{this.clients.delete(client);await client.close();}}
 startApprovals(callback){this.approvalTask=(async()=>{for await(const event of this.events()){if(event.type==='approval_request')this.handleApproval(event.data,callback).catch(()=>{});}})().catch(()=>{});}
 async handleApproval(data,callback){let settled=false;let finish;const answered=new Promise(resolve=>finish=resolve);const answer=async(decision,reason)=>{if(settled)return;settled=true;try{await this.pg.call('approval.decide',{request_id:data.request_id,decision,...(reason?{reason}:{})});}finally{finish();}};this.approvals.add(answer);const expires=typeof data.expires==='number'?data.expires:Date.parse(data.expires);const timeout=Number.isFinite(expires)?Math.max(0,expires-Date.now()):900000;const timer=setTimeout(()=>answer('deny','approval_callback_timeout').catch(()=>{}),timeout);const req={requestId:data.request_id,tool:data.tool,command:data.command??null,summary:data.summary,expires:data.expires,allow:()=>answer('approve'),deny:reason=>answer('deny',reason)};Promise.resolve().then(()=>callback(req)).catch(()=>answer('deny','approval_callback_error')).catch(()=>{});await answered;clearTimeout(timer);this.approvals.delete(answer);}
 async close(){if(this.closed)return;this.closed=true;this.abortCleanup?.();this.pg.sessions.delete(this);await Promise.allSettled([...this.approvals].map(answer=>answer("deny","approval_callback_closed")));await Promise.allSettled([...this.clients].map(client=>client.close()));}
}
Plugness.prototype.session=function(id){return new Session(this,{session_id:id});};
Plugness.prototype.resume=async function(params={},options={}){const {onApproval,...request}=params;if(request.taskId){request.task_id=request.taskId;delete request.taskId;}if(request.sessionId){request.session_id=request.sessionId;delete request.sessionId;}const session=new Session(this,await this.call('session.resume',request,options));const answer=onApproval??options.onApproval;if(answer)session.startApprovals(answer);return session;};
