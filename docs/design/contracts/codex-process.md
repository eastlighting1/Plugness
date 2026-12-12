# Supervised Codex stdio child

`codex_process::Process::spawn(&mut Command, Limits)` launches the supplied
command with piped stdin/stdout/stderr and Windows `CREATE_NO_WINDOW`. The caller
must provide the authorized executable/version, isolated configuration, argument
grammar and environment. This transport is not a handshake, launcher admission,
sandbox, credential scrubber or proof of actual host enforcement.

`Process::connection_id()` returns a cloneable opaque `ConnectionId` for equality
checks across modules. Each successfully spawned transport receives a distinct
private `Arc` allocation; equality compares allocation identity, not PID or a
counter. Retained clones keep that allocation alive after close/drop, so a later
transport cannot match an earlier retained token even if the OS reuses its PID.
Close does not replace the identity. The token cannot be constructed from public
fields or serialized by this API, and Debug hides the allocation address. It is
an in-memory association token, not host authentication or a cross-process ID.

Independent stdout and stdin workers use `codex_stdio` framing. Incoming queue
capacity is 32 frames, outgoing capacity is one job, and enqueue never blocks.
A separate `frontend_stderr` worker drains diagnostics continuously while retaining
only the first 4096 bytes. Stderr is never interpreted as protocol. `send` waits
for write/flush completion; it does not claim peer acknowledgement.
`send_timeout` additionally accepts the remaining exchange duration, capped by
the configured IO timeout and reduced by encoding/queue preparation time. `receive`
accepts a caller deadline duration capped at configured IO timeout; callers must
pass remaining total exchange time so notification traffic cannot reset a
handshake deadline.

`poll(Duration)` uses the same frame and cleanup handling but returns
`Poll::Message(Box<Message>)`, `Idle`, or `Closed`. The interval is capped by the
configured IO timeout; zero permits a nonblocking queue check. Idle does not
close the process or change its identity, allowing short polls during a human
approval wait. The caller must still enforce the overall approval expiry and
cancellation policy. Malformed frames, I/O and disconnected workers remain
fatal. Clean EOF yields Closed only after cleanup succeeds; polling an already
closed process checks its cached cleanup result, so failed cleanup cannot be
reported as a clean close. `receive` retains its original fatal timeout behavior.

Defaults are 1 MiB/frame, 10 seconds IO and 2 seconds shutdown. Explicit limits
require positive frame size no greater than wire maximum, positive IO timeout at
most 60 seconds and positive shutdown timeout at most 10 seconds. These caps are
local defensive limits, not protocol maxima. Any IO/protocol failure or timeout
closes the transport. Clean frame-boundary EOF closes it and returns `None`.

Close and Drop drop the supervisor's queue handles, kill the direct child if
still running and poll reaping plus worker completion only until the shutdown
deadline. A full output queue is released by dropping its receiver. Only finished
workers are joined. If a descendant holds inherited pipes or kill/reap fails,
unfinished workers are detached and reported as unconfirmed; process-tree
termination is not claimed. Drop cannot return these diagnostics, so explicit
close is preferred. Subsequent close preserves the first cleanup outcome: an unconfirmed or failed cleanup remains an error, including after detached workers may later exit. Repeating close never upgrades missing evidence to success.

`Error.cause` preserves the initiating failure, `cleanup` separately records
cleanup failures/unconfirmed termination, and `stderr` contains the bounded raw
capture. `is_closed` means unusable transport, while `reaped` confirms only the
direct child exit. No unbounded wait or join is used, including after kill failure.

