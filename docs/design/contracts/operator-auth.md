# In-memory operator authority

`operator_auth` is the token/capability/commit-guard layer for IF-IPC-08 and
DR-ATT-04. It is not an IPC server. Authority
generation gets 32 bytes directly from the OS via getrandom 0.4.3, encodes 64
lowercase hexadecimal bytes and has no fallback on RNG failure. Owned token
buffers use zeroize 1.8.2; secret-bearing types expose no Debug/Display/Serialize
or public token getter. The caller's presented string is borrowed: the future
IPC decoder must manage its lifetime and avoid logging raw hello messages.

Comparison uses subtle 2.6.1 ConstantTimeEq over fixed-length encoded bytes.
Shape checks depend only on public presented input. This is the library's
best-effort constant-time primitive, not a claim of measured hardware/compiler
side-channel resistance. Sources: [subtle](https://docs.rs/subtle/2.6.1/subtle/)
and [zeroize](https://docs.rs/crate/zeroize/1.8.2). getrandom's locally inspected
0.4.3 manifest declares Rust 1.85; zeroize 1.8.2 documents Rust 1.60. Dependencies
are pinned and lockfile updated; the whole workspace has not been MSRV-tested.

The transport owner creates one Connection per accepted socket/pipe. Wrong
token and reinitialization permanently close its memory state. OperatorSession
has private construction and weak references to that connection and issuing
generation. Different authority/connection, closed/dropped connection and
rotation all invalidate its use, including cloned sessions. Physical transport
close, agent session authentication and operator-method routing/audits remain
separate work. ipc_hello now provides the in-memory version/role/deadline gate;
its caller still owns bounded physical transport and idle timeout enforcement.

with_operator holds authority-read and connection locks across a synchronous
callback. Rotation and close wait for that operation to finish; later uses of
old capability fail. The callback must not re-enter those locks. Returning a
Future/closure does not authorize deferred work. Store::decide_approval uses a
synchronous transaction and commits inside the callback, so its authorization
check cannot race rotation/close. Unauthorized calls execute no callback and
write no approval_decision. Returned DTOs are not later execution permits.

Authority::publish takes ownership of an authorized Home, generates fresh OS
randomness and publishes its 64 lowercase hex bytes before returning. It retains
Home and its ancestor guards for its lifetime. Published authorities rotate by
preparing fresh state, taking the authority write lock, publishing the file and
then replacing token/generation without further fallible operations. Publication
failure preserves the old token and generation. This lock serializes against
authenticated operations through their commits. In-memory generate remains
available without file publication; its rotation remains in memory only.

Home::read_token reads at most 65 bytes through a verified file handle and
accepts exactly 64 lowercase hexadecimal bytes. ClientToken has no Debug,
Display or Serialize; its owned buffer is zeroized. with_value borrows it for
the intended IPC hello only, not logs/argv/environment/Trail. Authority itself
still exposes no raw token getter. Windows tests exercise actual publication,
rotation, failed replacement, restart and authentication without cfg(test)
private-token access on this path.

Authority::publish now acquires and retains the exclusive verified daemon.lock
handle before generating or publishing a token. A competing publisher fails
without changing the current file or in-memory authority. Claim acquisition or
publication failure is returned as PublicationFailed with no credential text.
Physical Windows endpoint ACLs and independently owned approval sessions now exist.
Protected CLI/library token-path options, complete serving and Unix publication
remain unfinished. No production daemon was started; token
files in the tests belong to isolated temporary fixtures.

Terminal shutdown is separate from token rotation. A nonblocking stop request
closes admission; authentication, guarded operations and rotation check this
state while holding their respective Authority guards. A previously admitted
synchronous operation may complete. Explicit shutdown waits for the write guard
and returns only after those operations have released their read guards; it
never republishes a token or reopens admission. Server Drop requests stop but
does not wait. This avoids blocking destructor paths on database callbacks.
Explicit shutdown must not be called recursively from a guarded callback and
has no finite deadline for a callback that never returns. The protected home
lease remains held until the last owning Authority reference is dropped.
