# Protected copy baseline storage

WBS 3.6.1.2 / 3.6.4.2 foundation: copy_baseline::Store persists the
copy-time manifest and all referenced original file bytes. The supplied store
directory must be disjoint from the managed Workcell root. It uses the existing
current-user-only PrivateDirectory policy and retained parent guards. This
checks one managed root, not a complete exposure inventory or Domain access.

Files are keyed as `<sha256>.blob`; manifests as `<sha256>.manifest.json`.
Publication validates the copied manifest and each source file's size/hash,
holding that same non-write-shared handle through the subsequent copy. New CAS
files are created exclusively, synced and re-hashed. Existing artifacts must
already verify; nothing is repaired or overwritten. The manifest is written
and synced last. Concurrent publishers may receive an I/O collision, which is
not success. Load verifies the requested manifest and every referenced blob,
never another baseline or the current Workcell. Limits are 1GiB total referenced
content, 16MiB manifest bytes and 100,000 entries; these are implementation bounds.

copy_manifest verifies canonical bytes and expected hash, closed root/entry
shapes, sorted unique paths, directory parents, safe integer sizes and typed
file hashes. Each path component must be portable; traversal, aliases, reserved
names, ADS, invalid Windows characters and the excluded state subtree fail.
Entire repository paths may exceed 240 characters; that lexical bound applies
to individual components here.

Create-new plus sync is not an atomic directory transaction. Interrupted writes
may leave invalid unreferenced files; reads refuse them and publication never
silently replaces them. Directory-entry power-loss durability and an atomic
multi-blob view against malicious same-user mutation are not proven. Windows
ordinal casefold collisions are not resolved for restoration; no restore or
extraction API exists here. Expected digests must come from trusted records.

Tests cover publish/reopen/idempotence, baseline independence from later edits,
wrong/missing/corrupt artifacts, every referenced blob, corruption preservation,
and overlapping location refusal. Verifier tests cover canonical bytes, shapes,
paths, parents, ordering, limits and digest mismatch. This baseline is not yet
bound to Domain/task, Brief base_commit, Fingerprint or a durable session record.
Git worktrees, checkpoint/resume decisions, restoration and diff-before-delete
cleanup remain pending.
