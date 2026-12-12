import {test} from 'node:test';
import assert from 'node:assert/strict';
import net from 'node:net';
import {mkdtemp,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {Plugness} from '../../bindings/node/index.mjs';

test('silent IPC hello is bounded and closes the accepted socket',async()=>{
 const root=await mkdtemp(path.join(tmpdir(),'m7-node-open-'));
 const tokenPath=path.join(root,'token');await writeFile(tokenPath,'a'.repeat(64));
 let accepted;let closed;
 const disconnected=new Promise(resolve=>closed=resolve);
 const server=net.createServer(socket=>{accepted=socket;socket.resume();socket.on('close',closed);});
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
 try {
  const start=Date.now();
  await assert.rejects(Plugness.open(root,{endpoint:{host:'127.0.0.1',port:server.address().port},tokenPath,timeoutMs:100}),/handshake timed out/);
  assert.ok(Date.now()-start<3000,'open must honor its deadline');
  let timer;
  try{await Promise.race([disconnected,new Promise((_,reject)=>{timer=setTimeout(()=>reject(new Error('socket leaked after timeout')),2000);})]);}finally{clearTimeout(timer);}
 }finally{accepted?.destroy();await new Promise(resolve=>server.close(resolve));await rm(root,{recursive:true,force:true});}
});

test('invalid open timeouts reject before filesystem or network work',async()=>{
 for(const timeoutMs of [0,-1,NaN,Infinity,1.5,2147483648])await assert.rejects(Plugness.open('nonexistent',{timeoutMs}),/timeoutMs/);
});

test('successful hello cancels the open deadline',async()=>{
 const root=await mkdtemp(path.join(tmpdir(),'m7-node-hello-'));
 const tokenPath=path.join(root,'token');await writeFile(tokenPath,'a'.repeat(64));
 const sockets=new Set();
 const server=net.createServer(socket=>{sockets.add(socket);let buffer='';socket.on('data',chunk=>{buffer+=chunk;let i;while((i=buffer.indexOf('\n'))>=0){const request=JSON.parse(buffer.slice(0,i));buffer=buffer.slice(i+1);socket.write(JSON.stringify({jsonrpc:'2.0',id:request.id,result:{status:'ok',data:{method:request.method}}})+'\n');}});socket.on('close',()=>sockets.delete(socket));});
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
 let client;
 try{client=await Plugness.open(root,{endpoint:{host:'127.0.0.1',port:server.address().port},tokenPath,timeoutMs:100});await new Promise(resolve=>setTimeout(resolve,150));assert.equal((await client.call('doctor.run')).method,'doctor.run');}
 finally{await client?.close();for(const socket of sockets)socket.destroy();await new Promise(resolve=>server.close(resolve));await rm(root,{recursive:true,force:true});}
});
