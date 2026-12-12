# Windows physical IPC boundary

WBS 3.9.1 / IF-IPC-01..08: LocalPipeListener binds only the prescribed
`\\.\pipe\plugness-<16 lowercase hex>` namespace. CreateNamedPipeW receives a
current-SID owner/protected DACL, byte mode, PIPE_REJECT_REMOTE_CLIENTS,
overlapped operation and FIRST_PIPE_INSTANCE on initial creation. The returned
handle's ACL is verified. Accept keeps the existing instance alive while
creating its next listening instance, avoiding a zero-instance ownership gap.
No TCP listener or ACL-widening fallback exists.

Each native operation is issued inside a worker that owns its pipe/event,
stable boxed OVERLAPPED and buffer. A global permit is reserved before worker
creation and retained until actual cleanup; at most 16 workers and 64 KiB per I/O
buffer are admitted. Caller waits use deadlines. Read/write failure closes the
pipe for reuse. Accept timeout retains its same pending connect and can be
polled again; its original worker-completion timestamp is carried to core.

CancelIoEx requests cancellation but does not establish completion, as specified
by [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-cancelioex). Only the
worker may wait for GetOverlappedResult(TRUE) while draining, including during
unwinding. Caller timeout/Drop never joins that worker. If cancellation never
completes, native storage/handle and its permit remain owned instead of being
freed unsafely; exhausted capacity refuses further I/O. Shutdown can therefore
leave bounded cleanup workers and endpoint handles alive until completion or
process termination. There is no claim of immediate kernel cancellation.
ConnectNamedPipe's undefined transfer count is ignored, not used to validate
an empty connection buffer. Read/write counts are checked against owned buffers.

ipc_daemon::Server claims the protected home, derives the pipe name from UTF-8
SHA-256 of the lowercase canonical absolute local home (removing the Win32
verbatim prefix), binds the pipe, then publishes a fresh Authority token.
Startup failure releases partial resources and does not rotate an old token
when binding fails. Endpoint ownership drops before the Authority lease.

Server returns independently owned Sessions sharing only Authority state.
Callers can schedule sessions on different workers, each with its own Store;
`ipc_runtime::run` now supplies a bounded scoped worker loop with explicit
stop, clock, Store factory and I/O-timeout inputs (see `ipc-runtime.md`).
Admission is capped at 15
live sessions (a local resource safeguard, not a normative protocol constant),
leaving nominal room for accept within the 16 native-worker cap. Draining
cancelled workers and other listeners still share that global worker cap and
may cause capacity refusal. Closing a session releases its admission slot.
Server drop requests terminal Authority shutdown without waiting and marks
sessions stopped; step checks before I/O and dispatch. Authority checks stop
under its read guard before admitting authentication or an operation; rotation
also refuses stop under its write guard. A previously admitted mutation may
finish. Explicit Server.shutdown additionally acquires the Authority write
guard, so successful return proves admitted synchronous operations have finished
and no later authorized operation can start. It is idempotent and refuses later
accepts. It must not be invoked from inside a guarded operation. It has no
timeout guarantee for an application callback that never returns; Drop does
not wait for that callback. Runtime reads yield within each 100ms polling
interval, observe stop and cancel the retained operation; one-shot Session.step
reads still finish or reach their explicit deadline. This barrier neither rolls back committed work
nor proves that the peer consumed its response.
Surviving sessions retain Authority/home ownership until dropped; drop does not
promise immediate endpoint release or rollback of an in-flight mutation.
Session.step carries raw pipe
bytes through bounded framing, hello authentication and approval list/decide
into SQLite. Partial-frame reads use the original hello deadline, based on
native connection completion; every output uses one total write deadline and
64KiB chunks. OS write completion permits the next frame but is not proof that
the peer read it. Write failure closes with no replay of committed mutations.
Synchronous FlushFileBuffers is not used as an unbounded peer-read wait.

LocalPipe.poll_read retains one pending native read, its buffer and worker permit
across idle polls. Timeout returns None without cancelling or reissuing the read.
Completion removes the pending read before another read/write can start; changing
the buffer size or mixing one-shot I/O with a pending poll is refused. Closing
requests cancellation without joining the native worker. The safe non-Windows
API retains its Unsupported behavior. Runtime idle polls do not sample the
dispatch clock, extend the hello deadline or drop authenticated peers.

Windows tests cover duplicate bind, accept polling, actual peer bytes,
read-timeout/closed behavior, delayed acceptance timestamp, startup rollback
and a real pipe hello→approval.decide→SQLite commit. Wrong-token connections
write no approval decision. The sandbox rejects current-SID-only client opens;
the physical-client tests are explicitly ignored there and have passed in
separate approved unrestricted runs. ACLs were not broadened to make them pass.
This is same-user fixture evidence, not remote/other-user penetration testing.

An actual two-client regression keeps the first peer idle while the second
authenticates and commits an approval; its response IDs and single audit commit
are checked. It passed in an approved unrestricted Windows run.
Another physical test authenticates, queues an approval, then shuts down before
dispatch: the approval remains pending with no decision audit. It also proves
that a surviving Session retains the lease and that restart succeeds after its
drop (allowing a bounded interval for native handle cleanup). Authority unit
tests hold an admitted callback across shutdown and verify that the explicit
barrier waits, while a stop request itself returns without waiting.

Pending: concurrent requests within one session,
complete operation catalog, agent credentials,
CLI serve/client lifecycle, Linux sockets and separate-user/remote tests.
The current bounded worker approach is not a performance-qualified final
server scheduler. No production background daemon was installed or started.
