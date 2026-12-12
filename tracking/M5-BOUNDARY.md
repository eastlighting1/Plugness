# M5 boundary implementation evidence

Date: 2026-12-02. Scope: WBS 3.6.2.3, 3.6.2.4, 3.6.2.5 and the named fault mechanism used by 7.4.1. This is scoped evidence, not certification of every test-catalog row.

## Production paths

- `credential_broker`: immutable connector grants, current env/file reads on every call, no old-value fallback, private-file ACL and location checks, audit callback before credential release, zeroizing held buffers. Session startup rejects a file vault under the original project before copying the workcell. Broker values are available only through explicitly borrowed accessors.
- Shared masking now covers plaintext, base64, and upper/lowercase percent escapes. Delivery summaries are masked before Ledger writes. Retrieval, tool, and agent data are masked against actual mapped Broker inventory before release, even when the IPC caller supplies no secret list.
- `Pinned::inspect_external_input`: current authenticated Live, selected immutable snapshot Shields, bounded classifier execution, commit-before-delivery Shield audit, source wrapper and block notice. Network/connector, Knowledge and Hub consumers use this API. Claude user-prompt handling checks the prompt plus steering; post-tool handling inspects and marks returned context.
- Input flags are durable in `input_shield_state`; user admission resets the turn, other inbound flags accumulate. `InputGate` updates the flag in its existing transaction. Decisions combine this state with the driver's committed flag. The regression covers multiple Shields, equal clocks and hash-only retention.
- Classifier/scanner callbacks and subprocesses use the IF-EXT-08 envelopes and pinned code hashes. Classifiers have a 500 ms ceiling; invalid, absent, timed-out or empty score responses block. With no schema label selector, the maximum returned score supplies the conservative threshold input. Scanner content references use bounded `data:application/octet-stream;base64,...` URIs; scanner implementations must support that reference form. There is no invented built-in classifier: the specified default is none.
- Mandatory delivery scanning runs after Check and before immutable artifact publication. It scans broker values/encodings, versioned PII patterns (email, phone, Luhn card and Korean RRN checksum), selected additional patterns and normalized allowed paths. Diff paths include old/new rename paths and link targets. Unsupported/ambiguous diff syntax fails closed. The exact captured buffers are hashed and published, so a later workcell edit cannot substitute unscanned bytes.
- Known write-tool inputs pass the same scanner before the decision can allow execution. External scanners run only after built-in scanning finds no violation and have a bounded timeout. Findings contain rule/location/name metadata without matched values.
- Default `SecretStore` and `Scanner` adapters have executable six-case type suites, rotation/reopen checks and deadline refusal. Root's backend suite adds the seven common tests; those runtime reports are separate evidence.

## Named fault mechanism

Feature `failpoints` depends on `test-support` and is disabled by default. Production `hit` is a no-op without configuration/environment reads. A test build reads only a bounded, private `$PLUGNESS_HOME/failpoints.json`; a point fires on its configured nth hit. Actions: native abrupt kill, typed error, bounded delay, explicit buffer corruption, disk-full error and dropped-connection error. No action text or configuration can become a shell command.

Instrumented boundaries: `FP-DSC-CLAIMED`, `FP-WCL-CREATED`, `FP-HST-STARTED`, `FP-SES-STEP-6` through `11`, `FP-DEC-RECORDED`, `FP-WRITE-INTENT`, `FP-WRITE-CALLED`, `FP-PCN-WRITE`, `FP-LIV-WIN`, `FP-LIV-RENAME`, `FP-LIV-READ`, `FP-OCK-RUNNING`, `FP-WCL-CLEANUP-MID`, `FP-DAEMON-EXIT`, `FP-TRL-APPEND`, `FP-TRL-DISK`, `FP-LDG-TXN`, `FP-ART-WRITE`, `FP-IR-WRITE`, `FP-IR-SWAP`, `FP-HOOK-PANIC`, `FP-APPLY-WRITE`, `FP-GOLDEN-WRITE`, `FP-HUB-ACK`.

`validate_recovery_report` rejects missing setup, multiple armed faults, missing fault observation, missing process restart, unchanged process identity, any missing/failed I1–I6 observation, missing recovery retry and elapsed time over 120 seconds. This is a harness self-check: accepting metadata does not prove that a scenario actually measured its invariants.

Trail health is diagnostic only. A failed public append records process-local failure and attempts a private persistent marker; only a committed successful append clears it. Doctor reports unreadable storage as unavailable, absent observations as unknown, and successful observations explicitly as last-write evidence rather than a current writability probe. No decision depends on marker availability; commit-before-allow still enforces denial if audit storage fails. A full disk can prevent persistence of the diagnostic itself.

## Executed focused checks

| Check | Result |
| --- | --- |
| Broker mapping, rotation, masking; VT-FLT-46 | 2 passed |
| Shared Shield/scanner, diff paths; VT-FLT-37 | 4 passed |
| Default Scanner six-case suite; SecretStore six-case file rotation/reopen/deadline suite | 2 Rust tests passed, 12 type-case assertions |
| Callback registry ownership, timeout and revocation | 1 passed |
| Existing Claude hook-edit regressions | 3 passed |
| Decision runtime integration | 3 passed; 1 subprocess fixture ignored |
| Input Gate persistence, including equal-clock/hash-only reset | 5 passed |
| Pinned decision/Claude/Codex admission integration | 8 passed |
| Delivery blocks/retries with no artifact publication | 1 passed |
| Shared IR masking regressions | 4 passed |
| Default-feature failpoint path disabled | 1 passed |
| Feature-enabled fault configuration and recovery self-check | 2 passed |
| Actual child kill inside Trail transaction, reopen and successful retry (VT-FLT-14 scoped) | 1 passed; child entry is ignored outside its parent test |
| Trail health read-only failure and committed-write recovery | 1 passed |
| `cargo clippy -p plugness-core --lib --features failpoints --offline -- -D warnings` | passed after final source changes |

VT-FLT-37 runs a real bounded callback worker twice (malformed/error and timeout), verifies block delivery, and reads two persisted SQLite Shield records. VT-FLT-46 supplies an actually failing SecretStore and verifies the stable secret-free error and absence of credential release/fallback. VT-FLT-14 kills a separate test process after the SQLite insert but before commit, reopens the database, observes zero partial rows, and appends successfully. These do not claim the full fake-host I1–I6 matrix for all catalog faults.

The final SecretStore file test exposed a Windows path-prefix bug: canonical paths already carry the extended-length prefix, whereas the native private-directory implementation adds it. Converting the validated canonical path through the existing native-path boundary fixed both vault opening and persistent Trail-health diagnostics. The failed test was rerun and passed; no ACL check was weakened.

## Explicit boundaries

- Linux SQLite permission boundary follow-up: existing DB/WAL/SHM permission checks use a validated `O_PATH` descriptor and `chmod` through `/proc/self/fd`, preserving process-scoped POSIX locks. Ordinary open/close of a second descriptor can discard SQLite's locks; Linux explicitly excludes `FMODE_PATH` from `locks_remove_posix` in [filp_flush](https://kernel.googlesource.com/pub/scm/linux/kernel/git/torvalds/linux.git/+/8a5203c630c67d578975ff237413f5e0b5000af8/fs/open.c). The helper preserves owner/regular-file/single-link checks and mode 0600, and fails closed if procfs descriptor access is unavailable. Focused reproduction/verification is recorded in `M5-linux-claude.log`.
  Final scoped Linux verification exited 0: POSIX lock/permission regression 1 PASS (real child contender), SQLite Store tests 10 PASS, and real CLI/fake-Claude hook integration 1 PASS. The same isolated Claude case reproduced `SQLITE_CORRUPT` before the fix and passed after it. The child probe is a helper fixture, not an additional acceptance case.

- Startup pin follow-up: lifecycle and headless attachment hold a private per-session OS lock while a newly owned Knowledge pin protects the index. Normal failure removes only that startup's inserted pin; successful attachment retains it. Existing pins and pins referenced by active attempts are preserved. Concurrent same-session first hooks receive `index_pin_busy` and may retry. Process death releases the lock but intentionally retains the pin; orphan recovery must first establish that no startup or eligible attempt can resume. Storage cleanup failure likewise conservatively retains the index rather than allowing deletion of live data.

- Actual Claude result replacement and version-specific vendor enforcement still require G0 measurements. `additionalContext` marking is not a claim that a host removed its original tool result.
- Custom external SecretStore adapters are not a default implementation; an unsupported configured adapter fails closed. The default env/file backends are implemented.
- Annex A1's external scanner version map and Annex B's exact fingerprint fields differ. The runtime binds actual extension code hashes; no unobserved scanner version is invented. TC-CFG-152 controls omission of `scanner_version` when no external scanner exists.
- Every named failpoint is instrumented, but an unexecuted fault scenario is not PASS. Full PR/nightly fault campaigns, real-host tests and all catalog coverage are tracked separately by the root acceptance ledger.
