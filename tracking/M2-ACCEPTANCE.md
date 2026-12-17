# M2 single-session implementation and acceptance status

Updated 2026-12-02. The currently executable M2 implementation scope is complete: **17 implementation packages plus 3 separately assessed G0 gate packages**, not20/20 formal acceptance passes. Windows stable/MSRV validation and Linux full-baseline plus native-filesystem reruns are consolidated below. The missing Linux DirectoryBinding/PrivateDirectory paths were implemented and verified; pinned Tool Port, native host subprocesses, resume, delivery and cleanup regressions pass. Remaining judgments require real-host observations, a supported Linux Git version, Windows symlink privilege, or the subsequent CI environment. Test counts are not a claim of exhaustive requirement coverage.

All changes are under Implement. The callable M2 integration surface is documented in [M2-runtime.md](../docs/history/M2-runtime.md). Complete daemon/operator CLI orchestration remains in its WBS M3/M4 work packages; the M2 behavior is implemented through the runtime APIs and native fake-host integration.

## Authoritative twenty-package ledger

| WBS | M2 implementation or gate | Current status and acceptance boundary |
|---|---|---|
| 3.4 | FR-DEC / RT-DEC: stages0–7, strictness, error-to-deny, record-before-execute | Production decision/runtime/record and pinned execution paths implemented; fault-vector and actual effect tests exist. The consolidated Windows/Linux results below establish the executed local pass set. |
| 3.5.1 | RT-DAT / NFR-DATA: SQLite/data dictionary | Schema4, WAL/FULL, mandatory Domain, migrations preserving history, immutable rows, scoped retention implemented. Migration7 tests and native concurrent16-open regression passed; repeated initial-open test passed10 runs. |
| 3.5.2 | IF-BKD: common contract and M2 defaults | Twelve interface names/common protocol; M2 Ledger, Trail, Artifact, Cache and Live defaults implemented. Built-in trait, bounded callback and contained JSONRPC2 subprocess paths exist. Configurable timeouts and Project retention values reach adapters. Per-interface tests and common real-child fixture suite pass locally; full platform consolidation is separate. |
| 3.6.1.2 | Workcell isolation/lifecycle | Git/copy creation, safe paths, bounded diff baseline, step checkpoints, diagnostic preservation and terminal cleanup implemented. Failed/cancelled cleanup preserves a core-only workcell.diff before removal; preattempt failures use protected setup diagnostics without fabricated attempts. Unsafe/incomplete cleanup preserves evidence and reports failure. |
| 3.6.1.3 | Tool Port | Per-session files, pinned exposure and exact loaded-inventory admission implemented. Fake-host inventory refusal is executable; real-host inventory/enforcement must be measured separately. |
| 3.6.2.1 | Tool Fence | Canonical path and option checks plus measured capability admission implemented. Unmeasured required enforcement is refused; a safe refusal is not evidence of installed-host L3 support. |
| 3.6.3.4 | Instance | Preflight/start, typed attempt/lease admission, headless attach, resume identity and terminal paths implemented. Latest current-source lifecycle integration results belong in the validation record below. |
| 3.6.3.9 | Output Check | Commands/schema, bounded process execution, retry/terminal transitions, Output Shield result and delivery gating implemented. Shield retry state transition and failure audit are included in the final source. |
| 3.6.4.1 | Working Context | Fixed sections/size bounds/exact IDs, escaping, current Ledger context, active steering, audited reinjection and separate injected revision state implemented. Current handoff field is a path, not its entire body. |
| 3.6.4.2 | Session Volume | Immutable session start record, per-session host storage, Ledger-selected resume, Git/copy checkpoints, seven-section handoff and configurable terminal-only retention implemented. Checkpoint failures preserve handoff/step_end evidence and use durable first/second failure handling. |
| 3.6.4.4 | Artifact Store | Portable scoped keys, checksums, readonly versions, idempotent backend retries, configured retention and reference guards implemented. Durable audit precedes file publication; index becomes visible only after complete bytes. Same-byte orphan retry is supported. Terminal diagnostic archival cannot upload arbitrary agent artifacts or authorize acceptance. |
| 3.6.4.5 | Task Ledger | Tasks/attempts/leases/handles/contracts/epochs, state transitions and CAS backend operations implemented. Owner tests include16-way claim/handle/epoch contention and killed transaction rollback. |
| 3.6.5.2 | Action Trail | Append-only chained records, pre-effect durability, CAS backend append/query/redact and verifiable payload retention implemented. Common backend error mapping does not expose raw secret-bearing error prose. |
| 3.7.1 | Session start/attach/end | Ordered start, runtime driver inventory, reverse cleanup, resume, finish/check/delivery and diagnostic-first terminal cleanup implemented. Final native fake-host test matrix is the execution evidence, not source inventory alone. |
| 3.8.1 | Claude hook adapter | Real hook command and native fake caller integration implemented, including refusal paths. Installed Claude G0 measurements remain external evidence. |
| 3.8.2 | Codex App Server client | JSONL transport/handshake/approval owner, input gating, bounded process lifecycle and fallback paths implemented. Actual synthetic-child tests are distinct from authenticated installed-host behavior. |
| 7.1.1 | M2 fake environment | Native fake Claude/Codex, scripted effects, versioned fixtures and clock/process test paths implemented. Retain the exact fifteen-row M2 VT-ENV subset; later rows do not become M2 claims. |
| 7.3.1 | Claude G0-01/02/03/04/09 | External behavioral gate report. CLI help and fake-hook success do not establish real model inventory/authentication/compaction/redirect/enforcement. Required unproven capabilities remain denied. |
| 7.3.2 | Codex G0-05/06/07 | External behavioral gate report. Exported version-specific schema and synthetic-server tests do not establish actual approval/sandbox/model behavior. |
| 7.3.4 | Platform/build G0-10/12/18/19 | Native evidence is partially executed: Windows named-pipe11 and junction3 tests passed; symlink fixture creation failed with Windows1314 (missing privilege), not an implementation test pass. Linux/MSRV evidence is consolidated separately. |

## Resolved requirement-level findings

| Requirements | Resolution and focused evidence |
|---|---|
| DR-WKC01–07 | Exact brief/reinject-N/steer-N/check-fail-N IDs, refusal audit, tag escaping, section/size rules, current task fields and audited input token. Invalid-ID/escaping/limits regression passed. Repeated same revision is allowed through a new committed injection record. |
| DR-SVL01 /03 | Ledger-derived session identity, immutable record validation and private per-session host paths. Resume does not select the host's most recent session. |
| DR-SVL02 /05 | Checkpoint→handoff→step_end order, durable first/second failure handling, saved checkpoint identifier retained after delivery. Latest committed Git commit or copy-manifest hash is derived from step_end, not Agent claims. |
| DR-SVL04 | Handoff facts come from committed artifacts, checks, failures and writes. Items5/6 default to `none submitted`; only explicitly submitted uncertainty/next notes populate them. Agent claims cannot become successful checks, completed artifacts or receipts. Display history is oldest-first when truncated. |
| DR-SVL04 external keys | Every committed write_intent/write_result is scanned without LIMIT1000. A key older than1005 subsequent checks remains present. Keys and the current checkpoint identifier are never truncated; exceeding32KiB fails closed. Redacted write history also fails closed because a complete key set cannot be proven. Two focused regressions passed. |
| DR-SVL06 /07 | Configured Project.retention.sessions tested with60d preservation and2d deletion; default30d remains. Canonical copy manifests restore file hashes and remove extra files; copy-local Git path is available when its capability is supplied. |
| DR-ART01–08 | Domain/checking-attempt checks, exact portable keys, checksum verification, immutable versions, media_type and retention/reference protection. verify_failed includes the original attempt_id. Configured2d retention rejects1d and permits3d only after terminal/reference checks. |
| DR-WCL terminal diagnostics | TerminationConfirmed is issued by core cleanup only. Diagnostic archival accepts only literal workcell.diff for failed/cancelled current/latest attempts, with terminal_diagnostic audit purpose and distinct media type. Same-byte retry has one row/one audit; checking tasks, arbitrary names, stale attempts and ordinary delivery to terminal tasks are rejected. Focused regression passed. |
| IF-BKD01–08 | Common Domain/operation/error contract, real process handshake, deadlines, callback quarantine/capacity cap, process-tree kill and bounded reap. Callback decision5ms/read200ms configuration and hook-bound rejection tested. Backend child tests passed8 repeated runs after cleanup repair. |
| IF-BKD22–24 | Same common runner requires actual timeout/secret/restart fixtures and emits seven BT-ALL outcomes. Actual child fixture suite passes; this does not claim all95 interface-specific cases or all platform CI runs. |
| RT-DAT Windows permissions | Current-owner-only state directories propagate only owner rights to SQLite-created WAL/SHM; explicit/inherited owner-only ACEs are checked exactly. No additional principal is accepted. Concurrent creation races are revalidated. Long-path I/O retains verbatim prefixes after strict ordinary-drive validation; over300-character creation/publication/reopen regression passed. |

## Scope boundaries and outstanding gate evidence

- Annex C9 assigns the default LedgerStore, TrailStore, ArtifactStore, CacheStore and LiveStore to M2. QueueStore/Notifier are M4; SecretStore/IndexStore/MetricsSink/Scanner/Classifier are M5. No successful no-op adapter substitutes for those later implementations.
- The backend-test CLI, persisted suite/hash admission registry and complete extension runtime are WBS3.9.5/M4. M2 exposes real typed adapters and conformance machinery; it does not claim that CLI exists.
- Backend timeout settings are the Annex C runtime/library settings object. No speculative Project.spec fields were added. The defined Project.spec.hooks.timeout bounds decision_timeout. Retention is read from the existing Project.spec.retention.ledger/sessions fields.
- Full M4 delegation/Control/turn/recovery catalogs and M5 knowledge/secrets/watch/shields remain their own milestones. Their M2 single-session prerequisites are implemented and must continue to be tested here.
- M3 operator/launcher/discovery presentation and subsequent hosted/nightly pipelines remain separate. Real-host G0 outcomes require actual authenticated host observations or an explicitly accepted closure plan; fake transcripts and safe denial cannot be relabeled real capability passes.
- Windows symlink privilege1314 remains an environment gate. Named-pipe/junction passes do not substitute for the blocked symlink case.

## Validation record

### Carry-forward judgments and execution points

| Judgment | Execute when | Required evidence |
|---|---|---|
| Actual Claude/Codex inventory, authentication and enforcement (7.3.1/7.3.2) | M3 launcher/doctor integration with an authenticated supported host | Observed host behavior and chosen closure plan; synthetic transcripts are insufficient |
| Linux Git worktree (7.3.4) | Next platform/CI image setup with Git>=2.45.1 | Rerun `git_auto_plan_resolves_head_then_real_session_finish_commits_delivers_and_cleans`; retain the version guard |
| Windows source-file symlink (7.3.4) | Next privileged Windows verification environment | Execute the existing physical symlink test; junction success is not a substitute |
| Linux-specific Clippy and hosted/nightly checks | Linux CI/toolchain provisioning and subsequent integration milestone | Install the appropriate CI tools, run the existing strict checks and retain logs; the pinned offline image lacks Clippy |

Linux runtime fixtures require a filesystem supporting atomic no-replace rename.
Use native Linux storage instead of this Docker Windows bind mount; the runtime
continues to refuse unsupported publication rather than overwrite existing data.

The consolidated records below supersede intermediate pending statuses. Focused storage evidence includes: handoff2 regressions (including1005-event history), terminal diagnostic1, migration7, configured timeout/retention4, backend process2 repeated8 times, concurrent initial-open16 threads repeated10 times, long-path1, plus earlier Store/Artifact/Volume/record/backend tests. Filters overlap and are not summed as a unique acceptance count.

Current full-run consolidation must retain nonpasses and blocked gates separately. Do not report20/20 acceptance or convert an unexecuted G0 case into a pass.

### Consolidated executed evidence

2026-12-02 continuation audit confirmed all1038 frozen build inputs were unchanged. The completed Linux v4 script reported **1035 passed /17 failed /1 ignored** (including four native fake-host tests). All17 failures occurred at snapshot publication on the Windows bind mount. A direct syscall probe identified `renameat2(RENAME_NOREPLACE)` returning EINVAL; file and directory sync succeeded. On native Linux fixtures, the same read-only-mounted v4 binaries passed **preflight3/3 and E2E13/14**, closing16 of those17 cases without changing production code or weakening the atomic-publication guard. CopyGit, resume, Claude child calls, Tool Port, failure handling and terminal cleanup passed. One worktree E2E remains blocked by Git2.39.5 versus the minimum2.45.1. Across the full baseline and focused rerun this is **1051 passing cases, 1 unmet Git prerequisite, 1 deliberately ignored subprocess helper**; no single all-green full-run exit is claimed. See `Linux runtime verification`, `linux-native-runtime-v6.log`, `linux-filesystem-probe.log` and the six binary hashes in `linux-runtime-artifacts.json`.

Linux pre-fix full-run evidence is retained in `evidence/m2/linux-tests-final-v2.log`: the combined script (including native fake-host tests) reported **798 passed / 245 failed / 1 ignored**. The common failure was an actual implementation gap: non-Windows DirectoryBinding and private-file APIs still returned Unsupported. This was not classified as a permission-only environment gate or a passing test run. The missing native implementations and subsequent full/native reruns are completed in the final record above.

The intermediate `linux-tests-final-v3.log` did not finish validation: a newly added source-directory API changed while its earlier platform metadata was already compiled. The resulting E0599 is preserved as a failed intermediate build, not acceptance evidence. The final v4 run starts after all source changes and formatting are frozen. The pinned Linux image contains Git2.39.5, below the required2.45.1; actual Git-dependent cases must retain that prerequisite classification instead of weakening the version guard.

- Windows Core full workspace/all-features baseline: **1087 passed** on stable and exact Rust1.85.0, with strict workspace/all-target Clippy passing on both. Logs: `evidence/m2/windows-core-final-v4.log`, `windows-msrv-tests-final-v4.log`. Subsequent source changes are covered by the final delta runs below; overlapping counts must not be added.
- Windows frontend full workspace: **282 passed** on stable and exact Rust1.85.0; strict Clippy passed. Logs: `../plugness-iac/evidence/m2-windows-tests.log`, `m2-windows-msrv.log`, `m2-windows-clippy.log`.
- Linux frontend full workspace: **283 passed, 0 failed, 0 ignored**, including200 projects reproduced through400 independent processes. Log: `evidence/m2/linux-frontend-final.log`. This is FEP/frontend evidence; the subsequent native Core filesystem changes are verified by the separate Core/platform runs.
- Optimized production build without test features: clock tests **2 passed**, including eight actual child processes ignoring malformed test clock overrides. Log: `evidence/m2/windows-release-clock.log`.
- Explicit native Windows checks: named pipes **11 passed**, junctions **3 passed**. The separate symlink test could not create its fixture because Windows privilege1314 was unavailable; it is not counted as a test pass.
- Final audit fixes include pinned Tool Port validation before start/resume, complete automatic-MCP inventory fixtures, atomic fake-host inventory publication, and CopyGit terminal cleanup of verified readonly Git objects. These extend the earlier baseline rather than retroactively changing its result.
- Final source manifest: `evidence/m2/source-manifest.json` seals **1041** source/configuration/corpus/asset/runner files, SHA256 `9c49e8a7f7649688ea3df0d2bca5e3a46b2cf80d41b4b57009482a15340fde20`. The original1038 build inputs were rechecked unchanged after the native rerun; the final seal adds three runner/probe files. `frozen-build-source-manifest.json` preserves the exact frozen build seal with SHA256 `b9d16fa5d778ca703c300a27b2d47552c37f0854496e5b001b9519920c29ce9a`.

## Final frozen-source delta after inventory binding

After final workspace formatting, both Windows stable and Rust1.85 passed352 overlapping delta tests: core library327, native fake driver2, pinned decision9, session E2E14. The14 E2E tests include rejecting caller-supplied replacement tool inventories, pinned Port binding on start/resume, terminal artifact preservation, Git/CopyGit cleanup, and startup cleanup failures. Evidence: `windows-final-delta-v5.log` and `windows-msrv-final-delta-v4.log`. These352 tests overlap the1087-test full baseline and are not additive.

Strict workspace/all-features/all-target Clippy on this frozen source passed on stable (`windows-core-clippy-final-v7.log`) and Rust1.85 (`windows-msrv-clippy-final-v9.log`). Both native fake hosts now publish the observed tool list through a temporary file and rename, preventing observation of a partially written JSON document; the production inventory reader remains fail-closed. Native harness4 tests and its strict Clippy passed after rebuilding the actual fake binaries. An intermediate MSRV step10 failure exposed this test-observation race; the final352-test run passed with atomic publication and authoritative tool binding.

After Linux native-file dispatch was introduced and Git collision comparison became destination-native, the Windows-focused regression passed26 platform tests plus2 `workcell_git` unit tests. Strict workspace/all-feature/all-target Clippy passed again on stable and Rust1.85. Evidence: `windows-platform-final-v2.log`, `windows-git-collisions-final.log`, `windows-core-clippy-final-v8.log`, `windows-msrv-clippy-final-v10.log`. This records Windows compatibility only; Linux execution evidence is maintained separately by its owner.

Final source-directory API follow-up: Windows ordinary-source-directory binding1/1, Workcell diff1/1 and session E2E14/14 passed. Workspace formatting and format check passed; strict workspace/all-feature/all-target Clippy passed on stable and Rust1.85 after this change. Evidence: `windows-source-directory-final.log`, `windows-source-readwalk-final.log`, `windows-source-directory-clippy-final.log`, `windows-msrv-source-directory-clippy-final.log`. The source remained frozen after formatting; these are the latest Windows checks for the source-directory/readwalk update.
