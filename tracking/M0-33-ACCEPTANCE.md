# WBS 3.3 / M0 — 47-requirement acceptance audit

Date: 2026-12-01. Sources: SRS.md FR-FEP-01..12 (lines 360–371), Annex C section 2 IF-FEP-01..35, WBS.md row 3.3 (47 requirements). Scope is the core frontend client, not an implemented YAML/ontology compiler. All 47 IDs are listed below individually; a passing client slice does not imply that an entire requirement spanning real frontend behavior has passed.

Status legend: **V** = implemented core boundary verified with unit/actual fake-process tests; **D** = real frontend semantics/conformance still dependent on undelivered frontend server; **R** = complete runtime-hook/runloop evidence still missing; **O** = wider operation/write/CLI integration evidence outside this owned suite. Combined labels deliberately retain the outstanding part. No dependency is silently counted as complete.

## Implemented in this audit

- Bounded outstanding I/O-worker lifetime: `frontend_process::MAX_WORKER_GROUPS=64` is an implementation resource bound, **not** a new normative frontend concurrency limit. Each group retains an Arc permit in both the stdout/request worker and stderr drain. The slot is returned only after both workers finish, including workers detached after a direct-child timeout. Capacity refuses with `io::ErrorKind::WouldBlock` before spawning a process; no unbounded accumulation from repeated descendant-held pipes.
- Zero call/shutdown/line/output limits reject before spawning, rather than creating an unusable child.
- New default-limit assertions cover 30s compile, 10s light, 5s shutdown, 64 MiB line/response.
- Actual fixture coverage added for descendant-held pipes, advertised `fmt` returning `method_not_found`, export's compile deadline, and zero-limit prelaunch rejection.
- Existing direct-child kill/reap failure reporting remains intact: original error plus `CleanupFailure` if termination cannot be proved. No unbounded join was introduced.

Production files changed: `frontend_process.rs`, `frontend_stderr.rs`, platform `process_tree.rs`, platform export/Cargo feature and existing-libc dependency wiring. Fixture/test files: `tests/support/frontend.rs`, `tests/frontend_process.rs`. Other frontend sources were reviewed, not rewritten.

## Functional requirement rows (12)

| ID | Status | Evidence / precise remaining requirement |
|---|---|---|
| FR-FEP-01 | V/D | `frontend_wire::{request,read_response}`, sequential Session, actual JSONL fixture handshake and malformed-frame matrix. Actual named YAML/ontology executables not yet delivered. |
| FR-FEP-02 | V | `frontend_handshake::Negotiated`, Session New/Ready/Failed; actual wrong-name/version/protocol/IR/capability matrix and first-call gate. |
| FR-FEP-03 | V/D | Required calls and all ten current optional calls exercised; absent capabilities rejected without transmission. Actual frontend method implementations remain dependent. |
| FR-FEP-04 | V | `frontend_discovery::detect` explicit/automatic selection, no candidate, candidate failures; unit ambiguity handling. No guessing/fallback. |
| FR-FEP-05 | V/D | Exact-one discovery behavior implemented. Dual real entry formats require real frontends for complete end-to-end evidence. |
| FR-FEP-06 | V | `frontend_lock::{Lock,Entry::verify}`, launch checks before spawn; wrong hash no method log; shadowing binary cannot fall through to later matching executable. |
| FR-FEP-07 | V | Actual child cwd/environment; compile/light/export timeout; independent line/output limits; stderr drain; zero-limit refusal and worker cap. |
| FR-FEP-08 | V/D | Allow-list excludes credentials/proxy variables. Network-free real frontend source review and network-blocked compiler run are not established by a fake response generator. |
| FR-FEP-09 | V/D | `frontend_reproduce::check` separate processes; canonical resource comparison and PID-dependent change rejection PLG-8101. Actual compilers' determinism pending. |
| FR-FEP-10 | R | Client and runtime modules are distinct; no positive frontend invocation introduced in decisions. Specified complete hook/session/daemon runtime exclusion experiment is not demonstrated by client tests. |
| FR-FEP-11 | V/R | Source freshness verification and stale/missing reported input tests reject prior to inspection/activation. Full real security-event hook behavior and user-facing apply instruction require integrated host runtime evidence. |
| FR-FEP-12 | V | Process/protocol/source errors propagate without stale fallback; frontend_diagnostic mapping units and both installed_cli frontend regressions pass. Actual CLI validates PLG-3104/8101/8102 and missing/stale-source exit 3, unsupported explanation handling, and no activation files. |

## Interface requirement rows (35)

| ID | Status | Evidence / remaining requirement |
|---|---|---|
| IF-FEP-01 | V/D | JSON-RPC2 header, UTF8 LF framing, same ID; malformed UTF8/partial EOF/batch/duplicate-member tests. Real frontend executable packaging remains D. |
| IF-FEP-02 | V | Banners rejected; stderr drained independently, first4096 bytes retained as raw bounded diagnostic evidence, never parsed as protocol. |
| IF-FEP-03 | V | `frontend_launch::prepare` canonical directory, env_clear + exact allow-list; actual child environment/cwd assertions. |
| IF-FEP-04 | V | Single worker sequential exchange; wrong ID terminal; unsupported/pre-handshake operations never reach child log. |
| IF-FEP-05 | V | stdin closure, clean exit, nonzero exit rejection, timeout kill; unit failed-kill/reap-error handling. Windows startup-time Job containment plus active-count confirmation; Linux process-group termination with owned-leader reaping. See exact limitations below. |
| IF-FEP-06 | V | Lock exact name/version/platform/hash + actual spawn wrong-hash rejection; verified producer version checked at handshake. |
| IF-FEP-07 | V | Default assertions and real shortened timeout tests; per-response LF-inclusive bounds; closed-session no reuse. 64-group admission bounds lingering worker resources. |
| IF-FEP-08 | V/D | Actual environment no proxies/credentials; real source network prohibition and network-blocked compiler acceptance still D. Arbitrary executable filesystem/network sandbox not provided by this launcher. |
| IF-FEP-09 | V | Pre-handshake compile rejected locally, then valid handshake allowed; repeated handshake rejected without poisoning ready transport. |
| IF-FEP-10 | V | Unsupported protocol and produced IR reject and close; negotiated identity matches locked binary name/version. |
| IF-FEP-11 | V/D | All ten optional methods success/malformed/unadvertised cases; missing capabilities rejected locally. Real supported-method semantics remain D. |
| IF-FEP-12 | V | New actual `files-method-missing` fixture advertises fmt then returns -32601; protocol failure closes process, next detect is Closed. Unit Session counterpart also exists. |
| IF-FEP-13 | V | `frontend_wire::read_response` closed allowed error-code list + required reason; malformed wire unit tests; real -32602 remains a remote error without fabricated success. |
| IF-FEP-14 | V | Typed compile errors never return usable IR or select a previous snapshot; installed_cli_drives_locked_frontend_and_preserves_failure_codes plus error-mapping units verify configuration exit behavior. |
| IF-FEP-15 | V | Core schema revalidation rejects unknown spec key; fake binary cannot choose binarySha256 (replaced with actual locked executable hash). |
| IF-FEP-16 | V | `frontend_result::diagnostics` required fields/coordinates/ranges/provenance; real PLG6001 rejected, PLG3104 accepted with producing frontend annotation. |
| IF-FEP-17 | V/D | Actual handshake shape/version/capabilities exercised. Both real frontend handshake implementations remain D. |
| IF-FEP-18 | V/D | `detect` typed ProjectPath/null plus discovery selection. Concrete YAML/ontology entry discovery remains D. |
| IF-FEP-19 | V/D | Compile request construction, diagnostics/IR result validation, canonical identity and source verification. Actual source→IR semantics remain D. |
| IF-FEP-20 | V/D | Schema result validation plus frontend_publish::prepare_schema writes only .plugness/schema/*.json; tested actual file output. Real surface schemas remain D. |
| IF-FEP-21 | V/D | Typed fmt plans and core confirmation-required publication with pre-write original backups verified. Meaning-preserving formatter remains D. |
| IF-FEP-22 | V/D | Typed migrate plans and core write-plus-confirmation gates verified. Actual semantics-preserving migration remains D. |
| IF-FEP-23 | V/D | Actual locked fake init result is published by core; default existing conflict and explicit force verified. Actual presets/unknown preset behavior remain D. |
| IF-FEP-24 | V/D | explain code echo/content validation and -32602 unknown-code handling. Actual frontend explanation catalog D. |
| IF-FEP-25 | V/D | packs.list typed names/version/hash/description through inspection parser and fake exchange. Actual bundled inventory D. |
| IF-FEP-26 | V/D | packs.show name/version/hash/files validation; fake exchange. Actual contents matching pack hash D. |
| IF-FEP-27 | V/D | Eject publication uses exclusive atomic creation and rejects even identical existing targets despite force. Real rewritten pack documents remain D. |
| IF-FEP-28 | V/D | export result typed files and new compile-deadline regression. Recompile/export resource parity requires both real frontend compilers D. |
| IF-FEP-29 | V/D | frontend_publish consumes returned plans: readonly prepare, trusted operator intent, contained-path checks, complete original backups before overwrite, atomic per-file publication, partial-failure report. Actual locked fake plan-to-disk integration passes. Frontend direct-write compliance remains D; launcher is not a filesystem sandbox. |
| IF-FEP-30 | V/D | Actual independent-process reproduction and PLG8101 mismatch; stable fake resources equal. Real compiler reproduction D. |
| IF-FEP-31 | R | No complete process-monitor test of 1000 integrated hook calls; not inferred from unit separation. |
| IF-FEP-32 | V/D | Exact-one selection logic and no-entry/failure/explicit cases; both real frontend file formats D. |
| IF-FEP-33 | V | `config_inspection::Context::direct_ir` and frontend IR follow same validation; direct source hash correct, no frontend selected. |
| IF-FEP-34 | V/D | query result variables/rows/nullable data/limit validation and capability-gated fake invocation. SPARQL parsing/update/federation rejection belongs to actual ontology frontend D. |
| IF-FEP-35 | V/D/O | query absent capability rejected before send, malformed result closes, returned data not activated. Actual ontology query and full ir.query dispatch evidence D/O. |

## Final local tests and recovered environment

- Native-contained `frontend_process`: **20/20 passed** on Windows. Includes actual child and grandchild created before timeout, job/group cleanup and no post-timeout descendant output.
- Strengthened descendant regression subsequently passed with explicit Windows PID observation via `OpenProcess(SYNCHRONIZE)` + zero-time wait. The fixture's descendant writes its own PID before timeout; it is confirmed not running afterward. The job's active process count is also checked before `try_wait` reports completion. Linux assertion accepts absent `/proc/<pid>` or zombie state (no executable process), not arbitrary live state.
- `cargo test ... -p plugness-core --lib frontend_`: **38/38 passed**, including transport, negotiation, lock, diagnostic mapping and the four cleanup/default/capacity units.
- Strict clippy for platform/core lib, frontend integration test and fixture executable: passed after final native source changes.
- Installed CLI frontend regressions (`--test cli installed_cli_`): **2/2 passed** with native containment, including failure exit codes and explanation capability handling.
- The earlier shared-target disk-full (os error112) and missing-artifact failures were environmental. Root coordinated space recovery; successful reruns above supersede those blocked runs.
- Linux-only native tests were added for SIGCHLD disposition validation, external reap/ECHILD ownership loss, and eventual direct-child reaping after Drop. Root owns Linux execution; no local Windows result is relabeled as Linux verification.

## Native containment implemented after the initial audit

`plugness-platform::ContainedChild` is a narrow native boundary used by frontend Process. Existing binary hash/lock verification, exact cwd, and environment allow-list stay in core. There is no supervisor executable, shell, new deployment identity, or uncontained fallback.

Windows (10+): CreateProcessW uses STARTUPINFOEX `PROC_THREAD_ATTRIBUTE_JOB_LIST` to place the child in a non-breakaway kill-on-close Job as part of creation; `HANDLE_LIST` limits inherited handles to the three intended stdio child ends. Parent pipe ends are noninheritable. Job handle itself is not inherited. TerminateJobObject handles failure cleanup; normal leader exit also terminates remaining job members. QueryInformationJobObject ActiveProcesses must reach zero before successful completion is reported. Failed creation/attributes/job setup return an error, not a weaker spawn. Owned handle and attribute-list buffers use scoped RAII with per-block safety comments.

Linux: `Command::process_group(0)` establishes a new group before exec. waitid WNOWAIT observes the unreaped leader, and group SIGKILL occurs before reaping, preventing recycled-PGID targeting under the ownership contract. ECHILD permanently marks identity lost and blocks any later signal. Spawning rejects non-default SIGCHLD handlers, SIG_IGN and SA_NOCLDWAIT. **Callers must not install/change SIGCHLD handling or externally reap these children (including waitpid(-1)) while owned handles exist.** Other code violating that premise can race observation; this is not claimed safe against arbitrary global reapers.

Linux Drop does not abandon an un-reaped direct child: a single reaper thread is started before child creation; startup failure prevents spawn. A 64-permit bound covers owned and retired children combined. Drop moves an unfinished Child into the preallocated bounded queue; the reaper nonblockingly polls it, releasing the permit after reap/confirmed ECHILD. No per-Drop thread spawn or unbounded wait occurs. Core's separate worker-group cap remains charged until its two pipe workers actually finish.

**Precise remaining limits:** Linux SIGKILL acceptance and leader reap do not prove every descendant has fully exited; kernel uninterruptible I/O and orphan zombie reaping remain OS responsibilities. Deliberate Linux setsid/setpgid escape, external process brokers (including Windows WMI-created processes), privileged manipulation and unrelated already-running processes are outside this containment model. This is process lifecycle containment, not a network or filesystem sandbox. The cap is defensive exhaustion handling, not a permission grant.

Primary Windows API basis: [UpdateProcThreadAttribute](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute) and [Job Objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects). The latter explicitly distinguishes ordinary inherited CreateProcess descendants from external WMI creation.

## Overall acceptance boundary

Network/write restrictions on real frontend code are not proved by environment allow-listing or process-tree cleanup. Real frontend source review and sandbox experiments, complete runtime-hook exclusion/freshness evidence and wider write/CLI operation workflows remain separately listed in the 47-row matrix. This audit closes currently implemented client transport and bounded process-lifecycle gaps; it does not invent real frontend or runloop completion. No WBS 3.3 overall completion is asserted.
## Core FEP file publication follow-up

`frontend_publish::prepare` / `prepare_schema` are read-only; `Prepared::commit`
accepts trusted operator intent, not frontend-provided approval. Format requires
confirmation; migration requires write and confirmation; init conflicts unless
force; eject always refuses existing files. Generated schema names must be
single JSON basenames. Export uses the explicitly selected output directory as
its root; this storage API does not claim conversion round-trip verification.

Original overwritten bytes are retained under
`.plugness/state/frontend-backups/<pid>-<sequence>/<original-relative-path>`
before any target write. This is a frontend backup namespace, not a fabricated
host/snapshot apply record. Failed publication retains earlier writes and all
backups and reports Written/Failed/NotWritten; it never automatically overwrites
newer concurrent content in a rollback. Backup setup errors precede target writes.

The byte limit is caller-configured and bounds total proposed plus original
bytes. State and lock files, duplicate/case-folded paths and ancestor conflicts
are rejected. Observed reparse/symlink paths are rejected and originals reread
before each write. Windows retains directory bindings. On Unix, callers must
exclude hostile same-user ancestor replacement; these portable path checks do
not constitute a descriptor-relative filesystem sandbox. No power-loss or
multi-file atomicity is claimed.

Windows validation: frontend_publish integration **6/6 passed**, including real
fake frontend publication, confirmation/force/no-overwrite, stale originals,
schema paths and second-file sharing failure with complete backups. Strict
clippy of core lib and this integration target passed. Unix symlink regression
is included for the Linux runner. Full CLI product commands remain WBS 3.9.2;
this closes the currently implementable core publication portion of 3.3.

## Final root verification (2026-12-01)

After publication and independent native/publication reviews: full Windows
checker passed 999 ordinary tests and strict Clippy; exact Rust 1.85.0 workspace
suite also passed 999. Linux Rust 1.85.1 passed 511 tests in its defined slice,
including native lifecycle tests, all 20 frontend process tests and all six
publication tests (including Linux symlink containment). Fourteen separate
Windows physical-I/O tests passed. One file-symlink fixture remains blocked by
OS privilege 1314; this is not a client source failure. See M0-CI.md and logs.
