"use strict";
// First process of the container. It is the only way out: each loopback
// connection becomes one framed stream on standard output, and the Plugness
// process outside decides where the stream goes. It ends with its input, and
// the container ends with it.
const net = require("net");
const fs = require("fs");
const OPEN = 1, DATA = 2, END = 3, RESET = 4, READY = 5;
const PORTS = { api: 41000, web: 41001, mcp: 41002 };
const none = Buffer.alloc(0);
const streams = new Map();
let last = 0;
function send(kind, id, data) {
  const head = Buffer.alloc(9);
  head[0] = kind;
  head.writeUInt32BE(id, 1);
  head.writeUInt32BE(data.length, 5);
  if (!process.stdout.write(Buffer.concat([head, data]))) {
    for (const socket of streams.values()) socket.pause();
  }
}
process.stdout.on("drain", () => {
  for (const socket of streams.values()) socket.resume();
});
function serve(target) {
  return new Promise((resolve) => {
    net.createServer({ allowHalfOpen: true }, (socket) => {
      const id = ++last;
      streams.set(id, socket);
      send(OPEN, id, Buffer.from(target));
      socket.on("data", (data) => send(DATA, id, data));
      socket.on("end", () => send(END, id, none));
      socket.on("error", () => {});
      socket.on("close", () => {
        streams.delete(id);
        send(RESET, id, none);
      });
    }).listen(PORTS[target], "127.0.0.1", resolve);
  });
}
let pending = none;
process.stdin.on("data", (chunk) => {
  pending = pending.length ? Buffer.concat([pending, chunk]) : chunk;
  while (pending.length >= 9) {
    const size = pending.readUInt32BE(5);
    if (pending.length < 9 + size) return;
    const socket = streams.get(pending.readUInt32BE(1));
    const data = pending.subarray(9, 9 + size);
    if (socket) {
      if (pending[0] === DATA) socket.write(data);
      else if (pending[0] === END) socket.end();
      else if (pending[0] === RESET) socket.destroy();
    }
    pending = pending.subarray(9 + size);
  }
});
process.stdin.on("end", () => process.exit(0));
process.stdin.on("error", () => process.exit(0));
process.stdout.on("error", () => process.exit(0));
Promise.all(Object.keys(PORTS).map(serve)).then(() => {
  const read = (name) => fs.readFileSync(`/proc/self/${name}`, "utf8");
  const readable = (path) => {
    try {
      fs.readdirSync(path);
      return true;
    } catch {
      return false;
    }
  };
  const report = {
    status: read("status"),
    interfaces: read("net/dev"),
    mounts: read("mountinfo"),
    readable: process.argv.slice(1).every(readable),
  };
  send(READY, 0, Buffer.from(JSON.stringify(report)));
});
