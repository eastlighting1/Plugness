"use strict";
// Attempts what the isolation must prevent, and the two things it must allow.
// 192.0.2.1 and 2001:db8::1 are documentation addresses without a real host.
const net = require("net");
const fs = require("fs");
const request = JSON.parse(process.argv[1]);
const connect = (host, port) => new Promise((resolve) => {
  const socket = net.connect({ host, port });
  const done = (result) => { socket.destroy(); resolve(result); };
  socket.setTimeout(3000, () => done("TIMEOUT"));
  socket.on("connect", () => done("CONNECTED"));
  socket.on("error", (error) => done(error.code || "ERROR"));
});
const write = (path) => {
  try { fs.writeFileSync(path, "x"); return "WRITTEN"; } catch (error) { return error.code; }
};
(async () => {
  const result = { connect: {}, write: {}, present: [] };
  result.loopback = await connect("127.0.0.1", 41000);
  for (const [host, port] of [["192.0.2.1", 443], ["169.254.169.254", 80], ["2001:db8::1", 443]]) {
    result.connect[host] = await connect(host, port);
  }
  result.name = await new Promise((resolve) =>
    require("dns").lookup("plugness-forbidden.invalid", (error) => resolve(error ? error.code : "RESOLVED")));
  for (const path of request.write) result.write[path] = write(path);
  for (const path of ["/var/run/docker.sock", "/run/docker.sock", "/mnt/host", "/host_mnt", "/run/desktop"]) {
    if (fs.existsSync(path)) result.present.push(path);
  }
  console.log(JSON.stringify(result));
})();
