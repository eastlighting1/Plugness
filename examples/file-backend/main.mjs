// A complete Plugness backend adapter that keeps its data in JSON files.
// One program serves every interface: `handshake.interface` says which one.
// Replace `transaction` and the file functions with calls to your own system.
import { createHash } from "node:crypto";
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, renameSync, rmSync, writeSync, fsyncSync } from "node:fs";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";

class Refusal extends Error {
  constructor(reason) { super(reason); this.reason = reason; }
}
const refuse = (reason) => { throw new Refusal(reason); };
const need = (ok) => ok || refuse("invalid_argument");
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");
const same = (a, b) => stable(a) === stable(b);
function stable(v) {
  if (Array.isArray(v)) return `[${v.map(stable)}]`;
  if (v && typeof v === "object") return `{${Object.keys(v).sort().map((k) => `${JSON.stringify(k)}:${stable(v[k])}`)}}`;
  return JSON.stringify(v ?? null);
}

// ---- storage -------------------------------------------------------------
let directory, options = {};
function write(path, bytes) {
  mkdirSync(dirname(path), { recursive: true });
  const stage = `${path}.${process.pid}.tmp`;
  const file = openSync(stage, "w");
  try { writeSync(file, bytes); fsyncSync(file); } finally { closeSync(file); }
  for (let attempt = 0; ; attempt++) {
    try { renameSync(stage, path); return; } catch (error) { if (attempt > 200) throw error; pause(2); }
  }
}
const pause = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
function alive(pid) {
  try { process.kill(pid, 0); return true; } catch (error) { return error.code === "EPERM"; }
}
function load(path) {
  for (let attempt = 0; ; attempt++) {
    try { return JSON.parse(readFileSync(path, "utf8")); } catch (error) {
      if (error.code === "ENOENT") return undefined;
      if (attempt > 200) throw error;
      pause(2);
    }
  }
}
/// Several Plugness processes use the adapter at once, so each change holds a
/// lock that a later process can take over when its owner has ended.
function transaction(store, domain, change) {
  const path = join(directory, store, `${domain}.json`);
  const lock = `${path}.lock`;
  mkdirSync(dirname(path), { recursive: true });
  for (;;) {
    try {
      const file = openSync(lock, "wx");
      writeSync(file, String(process.pid));
      closeSync(file);
      break;
    } catch (error) {
      if (error.code !== "EEXIST" && error.code !== "EPERM" && error.code !== "EBUSY") throw error;
      try {
        const owner = Number(readFileSync(lock, "utf8"));
        if (owner && !alive(owner)) rmSync(lock, { force: true });
      } catch {}
      pause(1 + Math.random() * 3);
    }
  }
  try {
    const data = load(path) ?? {};
    const before = JSON.stringify(data);
    const result = change(data);
    const after = JSON.stringify(data);
    if (after !== before) write(path, after);
    return result;
  } finally {
    for (let attempt = 0; attempt < 200; attempt++) {
      try { rmSync(lock); break; } catch { pause(2); }
    }
  }
}

// ---- interfaces ----------------------------------------------------------
const TRANSITIONS = {
  queued: ["claimed", "cancelling"],
  claimed: ["running", "queued", "cancelling", "failed"],
  running: ["waiting", "checking", "reconcile", "failed", "cancelling", "queued"],
  waiting: ["running", "cancelling", "failed"],
  checking: ["running", "done", "failed"],
  reconcile: ["running", "failed", "cancelled"],
  cancelling: ["cancelled", "queued", "reconcile", "failed"],
};
const interfaces = {
  LedgerStore: (d) => {
    d.tasks ??= {}; d.attempts ??= {}; d.handles ??= {};
    const task = (id) => d.tasks[id] ?? refuse("not_found");
    return {
      "task.create": ({ task: t }) => {
        need(t?.task_id && t.blueprint && t.state === "queued");
        const old = d.tasks[t.task_id];
        if (old && !same(old, t)) refuse("conflict");
        return (d.tasks[t.task_id] = t);
      },
      "task.get": (p) => task(p.task_id),
      "task.list": (p) => {
        const wanted = Object.entries(p.filter ?? {});
        const all = Object.keys(d.tasks).sort().filter((id) => id > (p.cursor ?? "") && wanted.every(([k, v]) => d.tasks[id][k] === v));
        const ids = all.slice(0, p.limit ?? 100);
        return { tasks: ids.map((id) => d.tasks[id]), cursor: all.length > ids.length ? ids.at(-1) : null };
      },
      "task.transition": (p) => {
        const t = task(p.task_id);
        if (!TRANSITIONS[p.from]?.includes(p.to)) refuse("invalid_transition");
        if (t.state !== p.from || t.epoch !== p.expected_epoch) refuse("conflict");
        const leased = ["claimed", "running", "waiting"].includes(p.to);
        return Object.assign(t, { state: p.to, reason: p.reason ?? null, updated: p.now }, leased ? {} : { lease_owner: null, lease_expires: null });
      },
      "task.claim": (p) => {
        const t = task(p.task_id);
        if (t.state !== "queued" || t.not_before > p.now) refuse("conflict");
        const running = Object.values(d.tasks).filter((x) => !["queued", "done", "failed", "cancelled"].includes(x.state));
        if (running.length >= p.max_running) refuse("concurrency_limit");
        return Object.assign(t, { state: "claimed", reason: null, lease_owner: p.lease_owner, lease_expires: p.now + p.lease_seconds * 1000, attempt_count: t.attempt_count + 1, updated: p.now });
      },
      "lease.extend": (p) => {
        const t = task(p.task_id);
        if (t.lease_owner !== p.lease_owner) refuse("conflict");
        return Object.assign(t, { lease_expires: p.now + p.lease_seconds * 1000 });
      },
      "lease.expire": (p) => {
        const late = Object.values(d.tasks).filter((t) => t.state === "claimed" && t.lease_expires !== null && t.lease_expires <= p.now);
        for (const t of late) Object.assign(t, { state: "queued", reason: "lease_expired", lease_owner: null, lease_expires: null, updated: p.now });
        return { task_ids: late.map((t) => t.task_id).sort() };
      },
      "attempt.create": ({ attempt: a }) => {
        need(a?.attempt_id && a.task_id);
        task(a.task_id);
        const old = d.attempts[a.attempt_id];
        if (old && !same(old, a)) refuse("conflict");
        return (d.attempts[a.attempt_id] = a);
      },
      "attempt.update": (p) => {
        const a = d.attempts[p.attempt_id] ?? refuse("not_found");
        if (a.outcome) refuse("conflict");
        return Object.assign(a, p.patch);
      },
      "attempt.list": (p) => ({ attempts: Object.values(d.attempts).filter((a) => a.task_id === p.task_id).sort((a, b) => a.started - b.started) }),
      "handle.get": (p) => d.handles[p.handle] ?? null,
      "handle.cas": (p) => {
        if ((d.handles[p.handle] ?? null) !== (p.expected ?? null)) refuse("conflict");
        d.handles[p.handle] = p.new;
        return { ok: true };
      },
      "contract.advance": (p) => {
        const t = task(p.task_id);
        if (t.contract_version !== p.expected_version) refuse("conflict");
        return { contract_version: (t.contract_version += 1) };
      },
      "epoch.bump": (p) => ({ epoch: (task(p.root_task_id).epoch += 1) }),
    };
  },
  QueueStore: (d) => {
    d.queue ??= []; d.dead ??= [];
    return {
      enqueue: (p) => {
        const id = need(p.message?.message_id) && p.message.message_id;
        if (d.queue.some((m) => m.message.message_id === id)) return { message_id: id, duplicate: true };
        if (d.queue.length >= (p.max_length ?? 1000)) refuse("queue_full");
        d.queue.push({ message: p.message, visible: 0 });
        return { message_id: id };
      },
      receive: (p) => {
        const ready = d.queue.filter((m) => m.message.to === p.to && m.visible <= p.now).slice(0, p.max);
        for (const m of ready) m.visible = p.now + p.visibility_seconds * 1000;
        return { messages: ready.map((m) => m.message) };
      },
      ack: (p) => { d.queue = d.queue.filter((m) => m.message.message_id !== p.message_id); return { ok: true }; },
      nack: (p) => { for (const m of d.queue) if (m.message.message_id === p.message_id) m.visible = 0; return { ok: true }; },
      dead_letter: (p) => {
        const id = p.message?.message_id;
        d.queue = d.queue.filter((m) => m.message.message_id !== id);
        if (!d.dead.some((m) => m.message_id === id)) d.dead.push({ message_id: id, reason: p.reason, message: p.message });
        return { ok: true };
      },
      dead_list: (p) => ({ messages: d.dead.slice(0, p.limit ?? 100) }),
      length: () => ({ length: d.queue.length }),
    };
  },
  TrailStore: (d) => {
    d.records ??= [];
    const head = () => ({ seq: d.records.length, hash: d.records.at(-1)?.hash ?? "0".repeat(64) });
    const append = (record, expected) => {
      if (head().hash !== expected || record.seq !== d.records.length + 1) refuse("conflict");
      d.records.push(record);
      return { seq: record.seq, hash: record.hash };
    };
    return {
      append: (p) => append(p.record, p.expected_prev_hash),
      head,
      read: (p) => ({ records: d.records.slice(p.from_seq - 1, p.from_seq - 1 + (p.limit ?? 100)) }),
      query: (p) => ({ records: d.records.filter((r) => !p.filter?.type || r.type === p.filter.type).slice(0, p.limit ?? 100) }),
      // A write-once store never removes a body.
      redact: () => refuse("unsupported"),
    };
  },
  ArtifactStore: (d) => {
    d.objects ??= {};
    const file = (key) => join(directory, "objects", sha256(key));
    const about = (key) => d.objects[key] ?? refuse("not_found");
    return {
      put: (p) => {
        const parts = String(p.key).split("/");
        need(parts.length >= 3 && parts[0] === p.domain && parts.every((x) => x && x !== "." && x !== ".."));
        const bytes = p.content_ref === undefined ? Buffer.from(p.content ?? "", "utf8") : readFileSync(p.content_ref);
        if (sha256(bytes) !== p.sha256) refuse("integrity_error");
        const object = { key: p.key, size: bytes.length, sha256: p.sha256, media_type: p.media_type, created: p.now };
        const old = d.objects[p.key];
        if (old) return old.sha256 === p.sha256 ? old : refuse("conflict");
        write(file(p.key), bytes);
        return (d.objects[p.key] = object);
      },
      get: (p) => ({ ...about(p.key), content_base64: readFileSync(file(p.key)).toString("base64") }),
      stat: (p) => about(p.key),
      list: (p) => ({ keys: Object.keys(d.objects).filter((k) => k.startsWith(p.prefix ?? "")).sort().slice(0, p.limit ?? 100) }),
      delete: (p) => { about(p.key); delete d.objects[p.key]; rmSync(file(p.key), { force: true }); return { ok: true }; },
    };
  },
  CacheStore: (d) => {
    d.values ??= {};
    return {
      get: (p) => { const v = d.values[p.key]; return v && p.now < v.expires ? v : null; },
      put: (p) => {
        need(JSON.stringify(p.value).length <= 16 * 1024 * 1024);
        d.values[p.key] = { value: p.value, stored: p.now, expires: p.now + p.ttl_seconds * 1000, meta: p.meta };
        return { ok: true };
      },
      purge: (p) => {
        const filter = Object.entries(p.filter ?? {});
        const gone = Object.keys(d.values).filter((k) => filter.every(([f, v]) => (f === "key" ? k === v : d.values[k].meta?.[f] === v)));
        for (const k of gone) delete d.values[k];
        return { purged: gone.length };
      },
      stats: () => ({ entries: Object.keys(d.values).length }),
    };
  },
  // Values come from a JSON file {domain: {name: value}} and are read again for
  // every call: a rotated value is used by the next call.
  SecretStore: () => {
    const known = (domain) => load(options.file ?? "")?.[domain] ?? {};
    return {
      get: (p) => { const value = known(p.domain)[p.name] ?? refuse("not_found"); return { value, version: sha256(value).slice(0, 12) }; },
      list: (p) => ({ names: Object.keys(known(p.domain)).sort() }),
      exists: (p) => p.name in known(p.domain),
    };
  },
  // Word overlap stands in for an embedding model: "vector" ranks by shared
  // letter groups, "keyword" by shared words.
  IndexStore: (d) => {
    d.versions ??= {};
    const version = (p) => d.versions[p.index_version] ?? refuse("not_found");
    const words = (text) => new Set(text.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []);
    const groups = (text) => new Set([...words(text)].flatMap((w) => [...w].map((_, i) => w.slice(i, i + 3)).filter((g) => g.length === 3 || g === w)));
    return {
      build: (p) => {
        if (d.versions[p.index_version]) refuse("conflict");
        const max = p.params?.max_lines ?? 80, overlap = p.params?.overlap_lines ?? 0;
        const chunks = [];
        for (const s of p.sources) {
          const lines = s.content_ref.split(/\r?\n/);
          for (let at = 0; at < lines.length; at += Math.max(1, max - overlap)) {
            const doc_id = sha256(s.file);
            chunks.push({ doc_id, doc_version: s.doc_version, chunk_id: `${doc_id}:${at}`, file: s.file, line_start: at + 1, line_end: Math.min(at + max, lines.length), snippet: lines.slice(at, at + max).join("\n") });
            if (at + max >= lines.length) break;
          }
        }
        d.versions[p.index_version] = chunks;
        return { documents: p.sources.length, chunks: chunks.length };
      },
      search: (p) => {
        const parts = p.params?.mode === "vector" || p.params?.mode === "hybrid" ? groups : words;
        const query = parts(p.query);
        const hits = version(p).map((c) => {
          const text = parts(c.snippet);
          return { ...c, score: query.size ? Math.floor((1000 * [...query].filter((w) => text.has(w)).length) / query.size) : 0 };
        });
        const order = (a, b) => b.score - a.score || (a.doc_id < b.doc_id ? -1 : a.doc_id > b.doc_id ? 1 : a.line_start - b.line_start);
        return { hits: hits.filter((h) => h.score > 0).sort(order).slice(0, p.k) };
      },
      versions: () => ({ index_versions: Object.keys(d.versions).map(Number).sort((a, b) => a - b) }),
      drop: (p) => { version(p); delete d.versions[p.index_version]; return { ok: true }; },
    };
  },
  MetricsSink: (d) => {
    d.points ??= [];
    return {
      emit: (p) => {
        need(p.points.every((x) => x.name?.startsWith("plugness.") && x.unit && Number.isInteger(x.value)));
        d.points = d.points.concat(p.points).slice(-10000);
        return { accepted: p.points.length };
      },
      flush: () => ({ ok: true }),
      recent: (p) => ({ points: d.points.filter((x) => x.name === p.name && x.time >= p.now - p.window_seconds * 1000) }),
    };
  },
  Notifier: (d) => {
    d.sent ??= {};
    return {
      notify: ({ notification: n }) => {
        need(n?.id && n.kind && n.summary);
        d.sent[n.id] ??= n;
        return { delivered: true, detail: "stored" };
      },
    };
  },
  LiveStore: (d) => {
    d.scopes ??= {}; d.history ??= [];
    const key = (p) => `${p.scope}/${p.id}`;
    const read = (p) => d.scopes[key(p)] ?? { revision: 0, values: {} };
    return {
      read,
      revision: () => ({ revision: d.history.at(-1)?.rev ?? 0 }),
      write: (p) => {
        const last = d.history.at(-1)?.rev ?? 0;
        if (read(p).revision !== p.expected_revision || p.history_entry.rev <= last) refuse("conflict");
        d.scopes[key(p)] = { revision: p.history_entry.rev, values: p.values };
        d.history.push(p.history_entry);
        return { revision: p.history_entry.rev };
      },
      history_read: (p) => ({ entries: d.history.filter((e) => e.rev >= p.from_revision).slice(0, p.limit) }),
      recover: () => ({ ok: true }),
    };
  },
};

// ---- protocol: JSON-RPC 2.0, one message per line -------------------------
let served;
function answer({ method, params }) {
  if (method === "handshake") {
    if (params.protocol !== 1 || !interfaces[params.interface]) refuse("invalid_argument");
    served = params.interface;
    options = params.options ?? {};
    directory = process.env.PLUGNESS_BACKEND_SCRATCH ?? options.path ?? ".plugness/state/file-store";
    const capabilities = served === "MetricsSink" ? ["query"] : [];
    return { protocol: 1, interface: served, name: "file-store", version: "1.0.0", capabilities };
  }
  const operation = method.startsWith(`${served}.`) ? method.slice(served.length + 1) : "";
  if (!operation || !Object.hasOwn(interfaces[served]({}), operation)) {
    const error = new Error("method_not_found"); error.code = -32601; throw error;
  }
  need(typeof params?.domain === "string" && /^[a-z0-9][a-z0-9-]*$/.test(params.domain));
  return transaction(served, params.domain, (data) => interfaces[served](data)[operation](params));
}
for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const request = JSON.parse(line);
  let reply;
  try {
    reply = { result: answer(request) ?? null };
  } catch (error) {
    // The reason is one of the fixed words; never put data in the message.
    const reason = error instanceof Refusal ? error.reason : "backend_unavailable";
    reply = { error: { code: error.code === -32601 ? -32601 : -32000, message: reason, data: { reason } } };
  }
  process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", id: request.id, ...reply })}\n`);
}
