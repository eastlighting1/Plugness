# Exclusive token-publisher lifetime

WBS 3.9.1: Authority::publish now claims the authorized Home before generating
or publishing a token. ClaimedHome owns an exclusive verified daemon.lock File
and the Home capability. Only ClaimedHome exposes token publication inside core;
ordinary client Home instances can still read the current token without claiming
the publisher lease. Authority keeps the claim for its entire lifetime.

PrivateDirectory::lock_file creates a protected current-user lock with
CREATE_NEW, or opens an existing lock only after AlreadyExists. OPEN_EXISTING
does not truncate or change existing contents/security. Both paths request
actual read/write access, share=0 and no-follow handling, then verify the same
handle's owner, DACL, regular single-link disk type. Sharing/lock violations map
to WouldBlock. Broad ACL/reparse/hardlink entries fail rather than being repaired
or used as proof of ownership.

The file remains after close. File existence, contents, PID or mtime never prove
a running daemon. The held OS handle is the claim, released by normal drop or
process termination. There is no stale-PID override or unlink/recreate bypass.
Failed token publication drops the claim while preserving an unsafe/locked
target; a subsequent valid publisher can acquire the same persistent lock.
Authority drops its state before the claim, and the claim releases its lease
before the Home ancestry guards are released.

Tests cover a second publisher failing without changing the first token or
capabilities, failed publication releasing ownership, native existing-content
preservation and unsafe ACL refusal. A synthetic child process verifies
parent/child contention in both directions, release and kill/wait recovery.
It uses a feature-gated Cargo artifact, not a real daemon. The unified checker
enables platform/test-fixtures so this process test actually runs.

This is Windows home ownership; ipc_daemon now adds named-pipe ACLs,
first-instance protection and timed transport around it. CLI wiring,
Unix locking/publication and separate-user isolation tests remain pending.
Same-SID/admin/pre-existing privileged-handle limits are unchanged.
