# IPC runtime

WBS 3.9.1: `ipc_runtime::run` owns a bound Server and schedules accepted
connections on bounded scoped worker threads. Each worker obtains its own
Store, Domain and masking secrets from a trusted factory. Neither Domain nor
clock is selected by untrusted request parameters. SQLite connections are not
shared behind a mutex spanning transport reads or writes.

`unix_millis` provides a checked production wall clock; a pre-epoch or overflowing
timestamp is an error, with no fallback. Tests can inject a controlled clock.

The caller supplies a stop flag, trusted millisecond clock and explicit response
write timeout. The clock is sampled after a read and before frame dispatch, including
when bytes were retained from an earlier read. A missing clock refuses dispatch.
Reads poll at most 100ms at a time while retaining the same native read operation.
Idle polls do not consume a new buffer/worker or sample the application clock.
Authenticated connections survive repeated idle polls. The original five-second
hello deadline still applies to silent and partial-hello peers and is checked
on every idle result as well as before dispatch. Session.step remains an explicit
one-shot timed-read interface; the runtime uses the separate polling path.

The runtime polls accept and reaps finished workers. Admission and live worker
handles are bounded; cancellation workers in the native layer remain separately
bounded. A malformed or disconnected peer fails its own session without stopping
the whole server. Factory, clock, thread creation and worker panic failures are
systemic failures. Reports contain only counters, never token or payload text.

On stop or a systemic failure, the runtime stops admission, invokes the Authority
commit barrier, and joins admitted workers. Idle readers observe stop on the next
poll; response writes retain their explicit deadline. Arbitrary factory/clock callbacks and database operations
must return for joining to finish. This is not forced thread cancellation and
does not promise a universal shutdown deadline. Completed mutations are never
replayed to repair a response failure.

This runner serves the currently implemented approval operations and authenticated
remote `serve.start` status (see `serve-lifecycle.md`). Full operation
routing, concurrent requests within one connection, cancellation notifications,
event subscriptions, CLI serve lifecycle and Linux transport remain separate
unfinished work. No production background daemon is installed by the runner.

Two actual Windows pipe tests passed in an approved unrestricted run: two
authenticated clients racing approve/deny produce one commit and one
already-decided response; advancing the clock after hello but before the next
request produces a timeout rather than an approval. Both use the runtime itself
and independent Store connections rather than manually stepping sessions.

Further actual pipe regressions keep an authenticated connection idle for 400ms
with a 150ms response-write budget and then successfully approve over that same
connection; idle polling makes no clock callbacks. Another keeps a 60s write
budget but stops an idle server within 2s. A silent unauthenticated peer is still
closed at its original 5s hello deadline while a native read remains pending.
