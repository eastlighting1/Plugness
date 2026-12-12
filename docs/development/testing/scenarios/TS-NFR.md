# Test Scenarios: Non-Functional Requirements and Constraints (NFR)

This part defines the test scenarios of the feature set NFR: performance efficiency, reliability, portability, usability, data requirements, design constraints, maintainability, and other requirements, together with the constraints `CON-1` to `CON-10` and the assumptions `AS-2` and `AS-3`. The requirement families covered are `NFR-PERF`, `NFR-REL`, `NFR-PORT`, `NFR-USE`, `NFR-DATA`, `NFR-DC`, `NFR-MNT`, `NFR-OTH`, and `CON`. The external interfaces `EI-1` to `EI-6` belong to the area CFG and are not repeated here.

The annexes used are the SRS Sections 3.3 to 3.7; Annex F (performance protocol and probes `VT-PRF`, `VT-PRB`; fault catalog `VT-FLT`; conformance vectors `VT-CNF`; strategy `VT-STR`; fixtures and fake hosts `VT-ENV`); Annex B (parameter catalog, error codes, diagnostics); Annex E (data dictionary `RT-DAT`, recovery `RT-REC`, Trail `RT-TRL`, decision `RT-DEC`, Live `RT-LIV`); and Annex G (principles). The detailed cases are in `docs/development/testing/cases/TC-NFR.md`.

General rules of this part:

- A performance number is a target (SRS Section 3.3). The pass criterion for a missed target is "reported with the measured value"; the scenario does not fail for a miss, but it fails if the measurement or the report is absent or incomplete.
- Requirements verified only by inspection or demonstration (`CON-1`, `CON-2`, `CON-3`, `CON-10`, `NFR-DC-04`, `NFR-DC-07`, `NFR-OTH-01`, `NFR-OTH-02`, `NFR-OTH-05`, `NFR-PORT-04`) have cases of execution type `M` with a named record in `docs/development/inspections.md`.
- Fault cases use the failpoint mechanism and check the invariants I1 to I6 of Annex F Section 6.1.

### TS-NFR-01 Decision-path latency targets

| Field | Value |
| --- | --- |
| ID | TS-NFR-01 |
| Title | Decision-path latency targets |
| Objective | Show that the latency of the in-process decision, the daemon decision, and the one-shot hook call is measured with the fixed protocol and reported against the targets of 1 ms, 10 ms, and 50 ms. |
| Feature set and components | NFR; decision pipeline (DEC), daemon, hook binary |
| Trace | NFR-PERF-01, NFR-PERF-02, NFR-PERF-03, VT-PRF-01, VT-PRF-03, VT-PRF-05, VT-PRF-06, VT-PRF-07, VT-PRF-13, IF-HOST-11 |
| Test conditions | TCOND-NFR-01: in-process p95 over a corpus of 8 cases.<br>TCOND-NFR-02: daemon p95 for 1 client and for 4 clients.<br>TCOND-NFR-03: one-shot hook p95 warm; consequence of a miss on the generated hook command.<br>TCOND-NFR-04: cold label rules. |
| Coverage items | Corpus cases: stage-5 hit at rule 1, 25, 50, none; argv 5, 15, 30 tokens; path depth 10. Settings: sequential, parallel (4), throughput at 1, 4, 16 clients. States: warm, cold. Outcome partitions: target met, target missed. |
| Technique | Requirements-based testing; decision table testing (p95 above or below 50 ms) |
| Quality characteristic | Performance efficiency |
| Level and mode | System; measurement (M); all modes (library, daemon, one-shot hook) |
| Priority | P2 |
| Environment | ENV-5 (both platforms) |
| Preconditions | Dedicated runner with the high-performance power plan or governor `performance`; release build; fixtures `all-kinds` and the 50-rule Policy; nearest-rank percentile tool available. |
| Scenario flow | 1. Run the benchmark for `decide` on the corpus.<br>2. Run the daemon with one and with four clients, then the throughput settings.<br>3. Run the one-shot hook 1000 times warm and 200 times cold.<br>4. Compute p50, p95, p99, max; compare with the targets; apply the daemon-default rule to the generated hook command. |
| Pass criteria | Each report has the sample count, the percentile method, the state label, and the measured values. A value above its target is marked `missed` and reported with the measured value. If the warm one-shot p95 is above 50 ms, the generated hook command is the daemon form; otherwise the one-shot form. |
| Gate | none |
| Cases | TC-NFR-001 to TC-NFR-004 |

### TS-NFR-02 Other performance targets and the measurement protocol

| Field | Value |
| --- | --- |
| ID | TS-NFR-02 |
| Title | Other performance targets and the measurement protocol |
| Objective | Show that `validate`, the Reader query, and compile time are measured and reported, that each decision record is one transaction, and that the protocol tools (percentile, report fields, regression gate) work. |
| Feature set and components | NFR; configuration build (CFG), Reader (RDR), Trail (TRL), report tool |
| Trace | NFR-PERF-04, NFR-PERF-05, NFR-PERF-06, NFR-PERF-07, VT-PRF-01, VT-PRF-02, VT-PRF-03, VT-PRF-04, VT-PRF-08, VT-PRF-09, VT-PRF-10, VT-PRF-11, VT-PRF-12, FR-RDR-11, RT-TRL-04 |
| Test conditions | TCOND-NFR-05: validate of 100 files for Y, O, and fake.<br>TCOND-NFR-06: Reader query in three states.<br>TCOND-NFR-07: nearest-rank percentiles and warm-up discard.<br>TCOND-NFR-08: report completeness (14 fields).<br>TCOND-NFR-09: exactly one commit per decision.<br>TCOND-NFR-10: nightly regression threshold of 25 percent over 2 nights. |
| Coverage items | Frontends: Y, O, fake. Reader states: first load, repeated, after change. Percentile inputs: N = 7, N = 1000. Warm-up discard: N = 800, 1500. Report fields: 14 (one removal each). Regression: 24 percent, 31 percent, one night, two nights. |
| Technique | Requirements-based testing; boundary value analysis; error guessing |
| Quality characteristic | Performance efficiency |
| Level and mode | Unit for the tools; system for the measurements; all modes |
| Priority | P2 (the transaction count case is P1) |
| Environment | ENV-5 for measurements; ENV-1 and ENV-2 for the tools |
| Preconditions | Generated fixtures of 100 files and 500 roles; file-access counter and commit-hook counter in the test-support build; stored baseline per runner class. |
| Scenario flow | 1. Measure `validate` and compile time.<br>2. Measure the Reader states.<br>3. Check the percentile tool on known input and the report check on 14 variants.<br>4. Count commits for 1000 decisions.<br>5. Feed night results to the regression comparison. |
| Pass criteria | Every required measurement exists and is labeled. Percentile values equal the reference values (p95 of 1..1000 is 950; p95 of the 7-value input is 9). Exactly 1000 commits for 1000 decisions. A report with a missing field fails the check. Two nights above the 25 percent threshold fail the nightly job. |
| Gate | none |
| Cases | TC-NFR-005 to TC-NFR-010 |

### TS-NFR-03 Crash consistency and atomic configuration

| Field | Value |
| --- | --- |
| ID | TS-NFR-03 |
| Title | Crash consistency and atomic configuration |
| Objective | Show that a process kill at any point leaves Ledger and Trail consistent, that the snapshot swap is atomic, and that stale or partial configuration is never used. |
| Feature set and components | NFR; Ledger (LDG), Trail (TRL), IR/snapshot, hook binary |
| Trace | NFR-REL-01, NFR-REL-04, VT-FLT-02, VT-FLT-14, VT-FLT-15, VT-FLT-27, VT-FLT-28, VT-FLT-29, VT-FLT-30, VT-FLT-31, RT-REC-01, RT-TRL-04, IR-36, IR-38, FR-IR-06, FR-FEP-12, RT-DAT-11, PLG-8003, PLG-8302, PLG-9002, PLG-9003 |
| Test conditions | TCOND-NFR-11: kill in a Trail append.<br>TCOND-NFR-12: kill in a Ledger transition.<br>TCOND-NFR-13: kills at 100 random points.<br>TCOND-NFR-14: kill during the snapshot swap.<br>TCOND-NFR-15: disk full on a snapshot write.<br>TCOND-NFR-16: frontend crash or invalid output.<br>TCOND-NFR-17: stale source and corrupt snapshot. |
| Coverage items | Failpoints `FP-TRL-APPEND`, `FP-LDG-TXN`, `FP-IR-SWAP`, `FP-IR-WRITE`; fake frontend modes `crash`, `bad-json`; error codes PLG-8003, PLG-8302, PLG-9002, PLG-9003; invariants I1 to I6; 100 random kill points. |
| Technique | Fault injection (error guessing); random testing; state transition testing |
| Quality characteristic | Reliability |
| Level and mode | Integration and system; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Test build with the `failpoints` and `test-support` features; fake Claude host; fixtures `code-worker` and `empty-minimal`; fake frontend. |
| Scenario flow | 1. Arm one failpoint or fault.<br>2. Run the operation until the fault.<br>3. Restart and wait for routine R0.<br>4. Check the invariants and the fault-specific result.<br>5. Repeat the operation where recovery is expected. |
| Pass criteria | After every fault `trail verify` exits 0 for every Domain; the active snapshot is the complete old or the complete new one; every transition has its Trail record or neither exists; a failed compile or write keeps the previous snapshot; stale or invalid snapshots give denials with PLG-9003 and PLG-9002 and start no frontend. |
| Gate | none |
| Cases | TC-NFR-011 to TC-NFR-017 |

### TS-NFR-04 Idempotent external writes and reconcile

| Field | Value |
| --- | --- |
| ID | TS-NFR-04 |
| Title | Idempotent external writes and reconcile |
| Objective | Show that an external write with an unknown result goes to reconcile, that a key never causes a second effect, and that an unreconcilable write fails instead of being guessed. |
| Feature set and components | NFR; connector framework (PCN), Ledger (LDG), delegation (DLG) |
| Trace | NFR-REL-02, VT-FLT-08, VT-FLT-09, RT-REC-12, RT-REC-13, FR-DLG-04, RT-DEC-18, ADR-078 |
| Test conditions | TCOND-NFR-18: kill after the intent record.<br>TCOND-NFR-19: kill after the call; lost response with and without a status query.<br>TCOND-NFR-20: same key, new call sequence, tool without key support. |
| Coverage items | Failpoints `FP-WRITE-INTENT`, `FP-WRITE-CALLED`; reconcile steps with `status_query` and without; key partitions: same, different `call_seq`; tool without key support. |
| Technique | Fault injection; equivalence partitioning; decision table testing |
| Quality characteristic | Reliability |
| Level and mode | Integration; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `connector-sql` with the local SQLite database fixture; write tools with and without a key and status query; fake clock. |
| Scenario flow | 1. Make a write call with a failpoint armed.<br>2. Restart and let reconcile run.<br>3. Count external effects.<br>4. Repeat with the same and a different key. |
| Pass criteria | The external effect count equals the number of distinct keys (invariant I1); an intent without a result leads to `reconcile`; an unanswered reconcile request ends in `failed` with reason `unreconciled` and the core does not decide success. |
| Gate | none |
| Cases | TC-NFR-018 to TC-NFR-020 |

### TS-NFR-05 Failure recovery

| Field | Value |
| --- | --- |
| ID | TS-NFR-05 |
| Title | Failure recovery |
| Objective | Show the recovery outcomes of the failure matrix: host crash, lease expiry, daemon restart, corrupted Live Config, Trail write failure, and SQLite lock contention. |
| Feature set and components | NFR; Ledger (LDG), Dispatcher (DSC), Live Config (LIV), Trail (TRL), daemon |
| Trace | NFR-REL-03, NFR-DATA-03, VT-FLT-04, VT-FLT-06, VT-FLT-10, VT-FLT-13, VT-FLT-16, VT-FLT-17, VT-FLT-18, VT-FLT-19, VT-FLT-20, VT-FLT-22, RT-REC-03, RT-REC-04, RT-REC-05, RT-REC-06, RT-REC-07, RT-REC-08, RT-LIV-19, RT-LIV-24, RT-DEC-17, RS-PARAM-81, RS-PARAM-82, RS-PARAM-87, RS-PARAM-88, ADR-049, ADR-062, ADR-063, PLG-9005, PLG-9065 |
| Test conditions | TCOND-NFR-21: host crash and `retries.max`.<br>TCOND-NFR-22: lease expiry in `claimed` and in `running`.<br>TCOND-NFR-23: daemon restart and R0 order, including a failed R0.<br>TCOND-NFR-24: four Live corruption modes.<br>TCOND-NFR-25: Trail write failure.<br>TCOND-NFR-26: lock held below and above the busy timeout. |
| Coverage items | Failure matrix rows F1, F4, F5, F6, F7, F8, F9; boundary `attempt_count` 2 and 3 with `retries.max` 3; lease boundary `lease_expires` minus 1 ms and equal to the clock; lock held 4000 ms, 10000 ms against 5000 ms; Live corruption modes truncate, hash, old-revision, schema; codes PLG-9005, PLG-9065. |
| Technique | Fault injection; boundary value analysis; state transition testing |
| Quality characteristic | Reliability |
| Level and mode | Integration and system; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Test build; fake hosts with `crash` and hang scripts; fake clock; an external process that can hold the SQLite lock. |
| Scenario flow | 1. Inject the fault.<br>2. Restart or advance the fake clock.<br>3. Read states, Trail records, and doctor output.<br>4. Check fail-closed behavior during the fault window.<br>5. Check normal operation after repair. |
| Pass criteria | The recovered state and the Trail records equal the outcomes of the matrix; every decision during a store failure or Live corruption is `deny`; R0 completes before the first claim, and a failed R0 stops the daemon with PLG-9065; after the repair, decisions follow the Policy. |
| Gate | none |
| Cases | TC-NFR-021 to TC-NFR-026 |

### TS-NFR-06 Cross-platform runtime

| Field | Value |
| --- | --- |
| ID | TS-NFR-06 |
| Title | Cross-platform runtime |
| Objective | Show that Windows x64 and Linux x64 give the same results, and that the two platform mechanisms (Unix socket and rename; named pipe and replace-file with retry) work as specified. |
| Feature set and components | NFR; daemon IPC, Live Config (LIV), conformance runners |
| Trace | NFR-PORT-01, IF-IPC-01, IF-IPC-02, IF-IPC-03, RT-LIV-13, RT-LIV-15, FR-IR-05, IR-33, VT-CNF-12, DR-POL-12, RS-LIVE-09, ADR-083 |
| Test conditions | TCOND-NFR-27: endpoint type and access on each platform.<br>TCOND-NFR-28: Live write while a reader holds the file.<br>TCOND-NFR-29: exhausted replace retries.<br>TCOND-NFR-30: equal snapshot IDs across platforms and line ends.<br>TCOND-NFR-31: platform-tagged vectors. |
| Coverage items | Platforms: Linux, Windows; endpoint: socket, pipe, no TCP; replace retries: succeed within 10 attempts, exhausted; vector tags: `any`, `windows`, `linux`. |
| Technique | Equivalence partitioning; metamorphic testing; fault injection (reader without share-delete) |
| Quality characteristic | Portability |
| Level and mode | Integration and system; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (cases 028 and 029 run on ENV-2 only) |
| Preconditions | A Windows runner and a Linux runner with the same fixtures; a reader process with controllable share mode. |
| Scenario flow | 1. Start the daemon on each platform and inspect the endpoint.<br>2. On Windows write the Live file during a read, then with a blocked file.<br>3. Compile the same project on both platforms.<br>4. Run the platform-tagged vectors. |
| Pass criteria | Linux uses a socket of mode 0600 in a directory of mode 0700; Windows uses a pipe `\\.\pipe\plugness-<16 hex>` limited to the current user; no TCP port; no partial read and no write error in 1000 replaced writes; exhausted retries give `live_replace_failed` with the file unchanged; snapshot IDs are equal on both platforms; `any` vectors give equal results. |
| Gate | GATE G0-12 (cases TC-NFR-028 and TC-NFR-029: Windows replace-while-reading; fallback is the pointer file) |
| Cases | TC-NFR-027 to TC-NFR-031 |

### TS-NFR-07 Windows paths, shells, and a new platform

| Field | Value |
| --- | --- |
| ID | TS-NFR-07 |
| Title | Windows paths, shells, and a new platform |
| Objective | Show that Workcell paths are checked for length, reserved names, and links, that PowerShell and cmd.exe commands are parsed safely, and that platform code stays outside the core. |
| Feature set and components | NFR; Workcell (WCL), Policy (POL), Tool Fence (FNC) |
| Trace | NFR-PORT-02, NFR-PORT-03, NFR-PORT-04, NFR-DC-01, FR-WCL-05, FR-POL-08, DR-WCL-06, DR-WCL-09, DR-POL-04, DR-POL-10, RS-TYPE-09, PLG-9017, PLG-1007, PLG-8401 |
| Test conditions | TCOND-NFR-32: reserved names and bad segments.<br>TCOND-NFR-33: root length 120 and 121.<br>TCOND-NFR-34: junction and symbolic link.<br>TCOND-NFR-35: PowerShell syntax and aliases.<br>TCOND-NFR-36: cmd.exe separators and expansion.<br>TCOND-NFR-37: platform `cfg` outside the pure crates. |
| Coverage items | Names `CON`, `nul.txt`, `Com1`, `LPT9.log`, `aux`, `PRN.` (rejected) and `CONSOLE`, `COM10`, `lpt0.txt` (accepted); root length 120, 121; link target inside and outside; PowerShell supported and unsupported constructs; cmd operators `&`, `&&`, `^`, `%VAR%`; codes PLG-9017, PLG-1007, PLG-8401. |
| Technique | Equivalence partitioning; boundary value analysis; decision table testing; error guessing; inspection |
| Quality characteristic | Portability |
| Level and mode | Unit and integration; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (cases 033 and 036 on ENV-2) |
| Preconditions | Policies with an `allow ["**"]` rule for PowerShell and a deny rule for `Remove-Item`; Windows with permission to create junctions. |
| Scenario flow | 1. Send path inputs through the Fence and through `validate`.<br>2. Set up roots of 120 and 121 characters.<br>3. Create links inside and outside the Workcell.<br>4. Decide PowerShell and cmd.exe command strings.<br>5. Compile the pure crates for a third target and search for platform `cfg`. |
| Pass criteria | Every rejected input is `deny` with `fence` and PLG-9017, or PLG-1007 at `validate`, or PLG-8401 for the root; every accepted input passes the Fence stage; unsupported shell syntax is never `allow`; aliases and case do not bypass the deny rule; the pure crates compile for the third target without change and contain no platform `cfg`. |
| Gate | none |
| Cases | TC-NFR-032 to TC-NFR-037 |

### TS-NFR-08 Determinism

| Field | Value |
| --- | --- |
| ID | TS-NFR-08 |
| Title | Determinism |
| Objective | Show by metamorphic and property cases that hash inputs, iteration order, regular expressions, number handling, and the clock keep results reproducible. |
| Feature set and components | NFR; IR and snapshot, decision function (DEC), Trail (TRL), fake frontend |
| Trace | NFR-DC-02, CON-7, FR-IR-05, FR-FEP-09, FR-POL-02, IR-08, IR-09, IR-23, IR-24, IR-25, IR-26, IR-33, IR-34, IR-37, DR-POL-13, RT-DEC-20, RT-DEC-21, RT-TRL-05, RT-TRL-06, VT-CNF-16, VT-CNF-17, VT-CNF-22, VT-FLT-45, PLG-3004, PLG-3005, PLG-3107, PLG-3110, PLG-8001, PLG-8101, IR-58, ADR-082 |
| Test conditions | TCOND-NFR-38: permutation relations on the snapshot ID.<br>TCOND-NFR-39: canonical JSON order and rejections.<br>TCOND-NFR-40: non-backtracking regular expressions and limits.<br>TCOND-NFR-41: no floating point in decisions.<br>TCOND-NFR-42: clock injection, replay, and backward clock.<br>TCOND-NFR-43: Trail hash input.<br>TCOND-NFR-44: reproducibility check. |
| Coverage items | 100 seeded permutations; integer bounds 2^53-1 and 2^53; UTF-16 order with a character above U+FFFF; pattern length 1024 and 1025; repetition bound 1000 and 1001; input sizes 100 KB and 1 MiB; clock regression of 10 minutes; codes PLG-3004, PLG-3005, PLG-3107, PLG-3110, PLG-8001, PLG-8101. |
| Technique | Metamorphic testing; random testing (seed `0x504C47`); boundary value analysis; syntax testing |
| Quality characteristic | Reliability (determinism), functional suitability |
| Level and mode | Unit and integration; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Test-support build with the clock file; conformance call available; fake frontend with failure modes. |
| Scenario flow | 1. Permute the input and compare IDs.<br>2. Feed boundary and invalid values to canonicalization.<br>3. Decide with catastrophic patterns and large inputs.<br>4. Scan outputs for floats.<br>5. Change the clock and replay.<br>6. Recompute the Trail hash outside the core.<br>7. Compile twice with a nondeterministic frontend. |
| Pass criteria | Equal meaning gives equal IDs; a value change gives a different ID; invalid values give the stated codes; matching time grows linearly with input size and 1 MiB is decided in under 2 s; no float token appears in outputs; equal inputs and clock give equal decisions and replay matches; the stored hash equals the recomputed hash; a nondeterministic compile gives PLG-8101. |
| Gate | none |
| Cases | TC-NFR-038 to TC-NFR-044 |

### TS-NFR-09 Conformance vectors across modes

| Field | Value |
| --- | --- |
| ID | TS-NFR-09 |
| Title | Conformance vectors across modes |
| Objective | Show that one vector set gives the same result on the Rust, Node, Python, CLI, daemon, and hook surfaces, that a damaged corpus is refused, and that equal error codes mean equal conditions in both frontends. |
| Feature set and components | NFR; conformance runners, daemon, hook binary, both frontends |
| Trace | NFR-DC-03, NFR-DC-05, RT-DEC-20, IF-IPC-27, IR-51, IR-55, VT-CNF-01, VT-CNF-03, VT-CNF-07, VT-CNF-08, VT-CNF-09, VT-CNF-10, VT-CNF-11, VT-CNF-21 |
| Test conditions | TCOND-NFR-45: six surfaces, byte-equal output.<br>TCOND-NFR-46: manifest, format, fixture faults.<br>TCOND-NFR-47: failure output and bless discipline.<br>TCOND-NFR-48: equal codes in YAML and ontology frontends. |
| Coverage items | Surfaces: rust, node, python, cli, daemon, hook; faults: changed byte, missing `verifies`, duplicate `id`, unknown fixture member, unknown set; error scenarios with PLG-3104 and PLG-4004 in both frontends. |
| Technique | Requirements-based testing; error guessing; conformance testing across modes |
| Quality characteristic | Compatibility, reliability |
| Level and mode | System; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Vector corpus with `MANIFEST.json`; daemon; Node and Python bindings (or the executable fallback); both frontends. |
| Scenario flow | 1. Run one vector on all surfaces and compare the stored outputs.<br>2. Damage the corpus in five ways and run the checks.<br>3. Alter an expectation and read the failure line; try `bless`.<br>4. Compile the two sources of two error scenarios. |
| Pass criteria | All six surfaces give `deny` with reason `domain_mismatch` and equal outputs; each corpus fault is refused with `corpus_mismatch`, `vector_malformed`, or a format failure; the failure line has vector ID, surface, platform, pointer, and both values; both frontends emit the same code. |
| Gate | none |
| Cases | TC-NFR-045 to TC-NFR-048 |

### TS-NFR-10 Design constraints by inspection and demonstration

| Field | Value |
| --- | --- |
| ID | TS-NFR-10 |
| Title | Design constraints by inspection and demonstration |
| Objective | Show that the crate dependency rule, the Rust-only core, the platform and GUI limits, the change procedure, and the license allow list hold. |
| Feature set and components | NFR; workspace, CI jobs `build-lint` and `supply`, repositories |
| Trace | NFR-DC-01, NFR-DC-04, NFR-DC-07, CON-1, CON-2, CON-3, CON-7, CON-9, CON-10, NFR-OTH-01, NFR-SEC-10, RT-DEC-01, IF-LIB-12, VT-CI-03, VT-CI-06, PLG-8103 |
| Test conditions | TCOND-NFR-49: crate dependencies and purity of the decision crate.<br>TCOND-NFR-50: bindings without logic; Rust-only components.<br>TCOND-NFR-51: platforms, no GUI, one workspace version.<br>TCOND-NFR-52: IR change procedure and release order.<br>TCOND-NFR-53: license allow list. |
| Coverage items | Pure crates (types, policy, config, ir); I/O crates (store, net, host, run); facade; negative probes (an I/O dependency in the policy crate, a proposal-less IR change, a `GPL-3.0-only` dependency). |
| Technique | Inspection with negative probes; demonstration |
| Quality characteristic | Maintainability |
| Level and mode | Unit (build) and system (CI); not mode dependent |
| Priority | P2 (the crate rule is P1) |
| Environment | ENV-1 (CI) |
| Preconditions | Workspace checkout; CI configuration; `deny.toml`; three repositories. |
| Scenario flow | 1. List crate dependencies and search the policy crate for clock, random, file, and network use.<br>2. Review the bindings and the CI platform list.<br>3. Review the IR change branches and run the release-order test.<br>4. Check licenses and add a probe dependency. |
| Pass criteria | No pure crate depends on an I/O crate; the probes make the corresponding CI job fail; only Windows x64 and Linux x64 are built; all crates share one version; a proposal listing the affected scenarios exists for an IR change and a new `spec` field is optional; every dependency license is on the allow list. |
| Gate | none |
| Cases | TC-NFR-049 to TC-NFR-053 |

### TS-NFR-11 Safe by default, offline, and local

| Field | Value |
| --- | --- |
| ID | TS-NFR-11 |
| Title | Safe by default, offline, and local |
| Objective | Show that the default decision is deny, that the first run is safe, that the core works offline, that user-global host settings are untouched, and that all state is local. |
| Feature set and components | NFR; decision pipeline (DEC), Fence (FNC), Web Gate (WEB), CLI, storage |
| Trace | CON-4, CON-5, CON-6, CON-8, NFR-USE-03, RT-DEC-06, RT-DEC-08, RT-DEC-22, DR-WCL-06, IF-CLI-05, IF-CLI-06, IF-BKD-02, VT-STR-04, VT-STR-05, VT-ENV-25, PLG-9017 |
| Test conditions | TCOND-NFR-54: no rule and unknown phase give deny.<br>TCOND-NFR-55: first run from the starter preset.<br>TCOND-NFR-56: all commands in a network without an external route.<br>TCOND-NFR-57: canary files in a fake home.<br>TCOND-NFR-58: created files and connections after a session. |
| Coverage items | Requests: no rule, rule-less read, unknown phase; calls: web fetch, write outside the Workcell, shell, write inside; commands: 9 sub-commands offline; canary files: 2; ignored environment variable `PLUGNESS_FOO`. |
| Technique | Equivalence partitioning; scenario testing; error guessing |
| Quality characteristic | Security, usability |
| Level and mode | System; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Network namespace or firewall rule without an external route; fake home; fake hosts. |
| Scenario flow | 1. Decide requests against an empty Policy.<br>2. Start a project from `init` and send the four first-run calls.<br>3. Run the command set offline.<br>4. Run the commands with a fake home and compare canary hashes.<br>5. List created files and connections. |
| Pass criteria | `no_rule` and `unknown_phase` denials; `web_off`, `fence` (PLG-9017), and shell denials in the first run; zero non-loopback connection attempts; canary hashes unchanged; every created file under the project `.plugness/` or `PLUGNESS_HOME`. |
| Gate | none |
| Cases | TC-NFR-054 to TC-NFR-058 |

### TS-NFR-12 Complexity budget and error actionability

| Field | Value |
| --- | --- |
| ID | TS-NFR-12 |
| Title | Complexity budget and error actionability |
| Objective | Show that a new project needs two files and at most 20 lines, that each level adds only what it needs, and that every error gives location, code, message, and hint. |
| Feature set and components | NFR; both frontends (presets, `init`), diagnostics, `explain`, hook denials |
| Trace | NFR-USE-01, NFR-USE-02, FR-YML-15, YF-TLS-01, YF-TLS-02, YF-TLS-03, OF-PRF-05, IR-49, IR-50, IR-52, IR-54, IR-55, IF-HOST-08, PLG-3004, PLG-9001, PLG-9002, PLG-9003 |
| Test conditions | TCOND-NFR-59: 7 presets x 2 frontends.<br>TCOND-NFR-60: levels 0 to 3 add one resource each.<br>TCOND-NFR-61: human diagnostic format.<br>TCOND-NFR-62: JSON diagnostic members and secret masking.<br>TCOND-NFR-63: `explain` for every code; denial message prefix. |
| Coverage items | Presets: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent` (limit 20 lines; `multi-agent` 40); levels 0, 1, 2, 3; diagnostic members: code, severity, message, hint, file, line, column, frontend; denial codes PLG-9001, PLG-9002, PLG-9003. |
| Technique | Combinatorial testing (each-choice); scenario testing; requirements-based testing |
| Quality characteristic | Usability |
| Level and mode | System; all modes |
| Priority | P2 (the secret masking case is P1) |
| Environment | ENV-1, ENV-2 |
| Preconditions | Both frontends installed; empty directories; the code table of Annex B. |
| Scenario flow | 1. Run `init` for each preset and frontend, count files and lines, validate.<br>2. Add one file per level and list the kinds.<br>3. Validate files with an error and read the human and JSON output.<br>4. Run `explain` for all codes.<br>5. Trigger the three hook denials. |
| Pass criteria | At most 2 files and 20 lines (40 for `multi-agent`); no warning; each level adds exactly one resource; each diagnostic has file, line, column, code, message, hint and the pointer to `explain`; no secret value in any output; every code has an explain text; every denial message starts with its `PLG-9xxx` code. |
| Gate | none |
| Cases | TC-NFR-059 to TC-NFR-063 |

### TS-NFR-13 Data model, WAL, and versions

| Field | Value |
| --- | --- |
| ID | TS-NFR-13 |
| Title | Data model, WAL, and versions |
| Objective | Show that the tasks and attempts tables have the required columns and constraints, that every table is domain-scoped, that SQLite runs in WAL mode and is safe for several processes, and that version identifiers and refusal of a newer schema work. |
| Feature set and components | NFR; storage, Ledger (LDG), Trail (TRL), `doctor` |
| Trace | NFR-DATA-01, NFR-DATA-02, NFR-DATA-03, NFR-DC-06, FR-DOM-04, RT-DAT-01, RT-DAT-02, RT-DAT-03, RT-DAT-04, RT-DAT-07, RT-DAT-09, RT-REC-02, RT-TRL-04, AS-3, IF-CLI-37 |
| Test conditions | TCOND-NFR-64: column lists and constraints of `tasks` and `attempts`.<br>TCOND-NFR-65: domain column and key prefix in 14 tables; API without domain does not compile.<br>TCOND-NFR-66: pragmas and four concurrent appenders.<br>TCOND-NFR-67: network file system warning.<br>TCOND-NFR-68: schema version n and n+1; version identifiers. |
| Coverage items | Columns of `tasks` (14 + 2) and `attempts` (10); CHECK partitions: state, origin, outcome, lease pair; 14 tables; pragmas: journal_mode, busy_timeout, synchronous, foreign_keys; file system: local, network; schema versions 1 and 2. |
| Technique | Equivalence partitioning; boundary value analysis; inspection by test; concurrency test |
| Quality characteristic | Reliability, portability |
| Level and mode | Unit and integration; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fresh database; a network share for the warning case; a copy of the database with a higher `schema_meta` value. |
| Scenario flow | 1. Read the table definitions and try invalid inserts.<br>2. Read pragmas and run four appenders.<br>3. Run `doctor` in local and network roots.<br>4. Open a database with a higher schema version. |
| Pass criteria | The column lists equal the requirement; invalid inserts are rejected; every table has `domain` first in each key; the pragmas have the stated values; 1000 records have `seq` 1 to 1000; a warning is printed for the network root and exit code is 0; a higher schema version is refused with `schema_too_new` and the file is unchanged. |
| Gate | none |
| Cases | TC-NFR-064 to TC-NFR-068 |

### TS-NFR-14 Retention and privacy

| Field | Value |
| --- | --- |
| ID | TS-NFR-14 |
| Title | Retention and privacy |
| Objective | Show that retention defaults and ranges are applied, that expiry keeps the chain verifiable, and that records hold digests and redacted summaries by default. |
| Feature set and components | NFR; Project retention settings, Trail (TRL), Credential Broker masking |
| Trace | NFR-DATA-04, NFR-OTH-03, RS-PARAM-15, RS-PARAM-16, RS-PARAM-17, RS-PARAM-18, RS-PROJECT-52, RT-TRL-07, RT-TRL-08, RT-TRL-09, RT-TRL-10, RT-TRL-16, RT-DAT-15, RT-DEC-16, PLG-3115 |
| Test conditions | TCOND-NFR-69: default values and the Trail-versus-Ledger range rule.<br>TCOND-NFR-70: expiry at 364 and 366 days; session volumes at 29 and 31 days; crash during retention.<br>TCOND-NFR-71: default and `hash_only` payload modes.<br>TCOND-NFR-72: `full` mode with masked secrets. |
| Coverage items | Retention values 365d, 365d, 30d; payload modes `redacted`, `hash_only`, `full`; invalid mode; Trail 100d against Ledger 365d; ages 364 d, 366 d, 29 d, 31 d. |
| Technique | Boundary value analysis; equivalence partitioning; fault injection |
| Quality characteristic | Security (confidentiality), functional suitability |
| Level and mode | Integration; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Test build with the clock input; a Broker secret `alpha` with the value `TESTSECRET-alpha`. |
| Scenario flow | 1. Compile projects with retention variants.<br>2. Run the retention operation with a chosen clock and verify the chain.<br>3. Decide a call that contains a secret in each payload mode and search the store. |
| Pass criteria | Defaults are 365d, 365d, 30d, `redacted`; a Trail period below the Ledger period gives PLG-3115; after the period the payload is null, the digest stays, a `redaction` record names the target, and `trail verify` exits 0; the raw input and the secret are absent in the default mode; the secret is masked as `[REDACTED:secret://alpha]` in `full` mode. |
| Gate | none |
| Cases | TC-NFR-069 to TC-NFR-072 |

### TS-NFR-15 Maintainability and testability

| Field | Value |
| --- | --- |
| ID | TS-NFR-15 |
| Title | Maintainability and testability |
| Objective | Show that scenarios are shared by both frontends, that the fake hosts work without credentials, that evaluation records split the failure causes, and that the traceability check and the suite are deterministic. |
| Feature set and components | NFR; test infrastructure (fake hosts, trace-check, scorer), both frontends |
| Trace | NFR-MNT-01, NFR-MNT-02, NFR-MNT-03, NFR-MNT-04, NFR-MNT-05, VT-STR-02, VT-STR-03, VT-STR-07, VT-SCN-02, VT-ENV-02, VT-ENV-09, VT-ENV-17, VT-EVL-02, VT-EVL-03, VT-EVL-04, VT-TRC-02, VT-TRC-04 |
| Test conditions | TCOND-NFR-73: one scenario, two sources, one expected IR.<br>TCOND-NFR-74: fake hosts.<br>TCOND-NFR-75: evaluation records and cause assignment.<br>TCOND-NFR-76: trace check, probe removal, repeated and shuffled runs. |
| Coverage items | Frontends Y and O; fake hosts: Claude and Codex App Server; causes C1 to C4 (5 stored runs each); runs: same seed twice, shuffled; probes: removed tag, mapping to a missing ID. |
| Technique | Requirements-based testing; conformance testing; metamorphic testing (seed and order); error guessing |
| Quality characteristic | Maintainability |
| Level and mode | System; all modes |
| Priority | P1 (traceability and parity cases), P2 (fakes), P3 (evaluation) |
| Environment | ENV-1, ENV-2 |
| Preconditions | `SC-minimal-project`; `target/vt-report.json`; 20 stored evaluation runs; `tools/spec/trace-check`. |
| Scenario flow | 1. Compile both sources of a scenario and compare IDs.<br>2. Run the fake hosts with scripts and read their observation files.<br>3. Score stored runs and generate the report.<br>4. Run the suite three times and run `trace-check` with probes. |
| Pass criteria | Both frontends reach the expected snapshot ID; each end-to-end test is listed once per frontend; the fakes need no credentials and no network; the scorer assigns all 20 known causes and the report has no aggregate score; repeated and shuffled runs give the same pass and fail set; `trace-check` lists an `M` requirement whose tag was removed. |
| Gate | none |
| Cases | TC-NFR-073 to TC-NFR-076 |

### TS-NFR-16 Telemetry, documentation, packaging, and assumptions

| Field | Value |
| --- | --- |
| ID | TS-NFR-16 |
| Title | Telemetry, documentation, packaging, and assumptions |
| Objective | Show that no data leaves the machine by default, that the user docs/guides and documents are in place and in sync, that packaging is deferred while source builds exist, and that missing git leads to copy mode. |
| Feature set and components | NFR; Watch (WCH), documentation, release packaging, Workcell (WCL) |
| Trace | NFR-OTH-02, NFR-OTH-04, NFR-OTH-05, NFR-SEC-09, NFR-DC-06, AS-2, FR-WCL-02, VT-CI-07, VT-FLT-47 |
| Test conditions | TCOND-NFR-77: no Watch, Watch with OTLP, unreachable endpoint.<br>TCOND-NFR-78: user docs/guides cover levels 0 to 3; documentation sync check.<br>TCOND-NFR-79: no publishing workflow; source build and CLI executable; one version.<br>TCOND-NFR-80: git present and absent. |
| Coverage items | Telemetry states: off by default, enabled, endpoint down; three repositories with a guide; publishing steps searched: npm, PyPI, signing, SBOM; git: present, absent. |
| Technique | Decision table testing; inspection; equivalence partitioning |
| Quality characteristic | Security (privacy), maintainability, portability |
| Level and mode | System and inspection; all modes |
| Priority | P1 (telemetry), P2 (assumption AS-2), P3 (documentation, packaging) |
| Environment | ENV-1, ENV-2 |
| Preconditions | Network namespace with a stub OTLP collector on loopback; the three repositories; a non-git project directory. |
| Scenario flow | 1. Run sessions without and with a Watch resource and read connections.<br>2. Inspect docs/guides, workflow files, and release metadata.<br>3. Run a session without git on `PATH`. |
| Pass criteria | Zero outbound connections without an enabling resource; an unreachable endpoint does not affect decisions; each repository has a guide for levels 0 to 3; no workflow publishes to npm or PyPI; the CLI executable builds from source with one version; copy mode is used and recorded when git is absent. |
| Gate | none |
| Cases | TC-NFR-077 to TC-NFR-080 |

### TS-NFR-17 Retry schedule and boundary of the retry limit

| Field | Value |
| --- | --- |
| ID | TS-NFR-17 |
| Title | Retry schedule and boundary of the retry limit |
| Objective | Show that the retry delay follows `min(backoff_cap, backoff_base * 2^(n-1))` with a deterministic jitter, and that a task fails with `retries_exhausted` as soon as `attempt_count >= retries.max`. |
| Feature set and components | NFR; Dispatcher (DSC), Ledger (LDG), Scaler |
| Trace | NFR-REL-03, RT-REC-03, RS-PARAM-87, RS-PARAM-88, RS-PARAM-89, VT-FLT-06, ADR-062 |
| Test conditions | TCOND-NFR-81: nine delays up to the cap, jitter bound and repeatability.<br>TCOND-NFR-82: `retries.max` 0 fails the first loss. |
| Coverage items | delays 5, 10, 20, 40, 80, 160, 300, 300, 300 s; jitter bound 10 percent; `retries.max` 0 |
| Technique | Boundary value analysis; decision table testing |
| Quality characteristic | Reliability |
| Level and mode | Integration; all modes |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Test build; fake Claude host with a `crash` script; fake clock |
| Scenario flow | Crash the host repeatedly; read `not_before` after each loss; repeat with the same inputs; set `retries.max` to 0 |
| Pass criteria | The delays and jitter bounds match the formula; repeated runs give equal values; the first loss fails when `retries.max` is 0 |
| Gate | none |
| Cases | TC-NFR-081 |

## Coverage summary

| Requirement family | Scenario IDs |
| --- | --- |
| NFR-PERF-01 | TS-NFR-01, TS-NFR-02 |
| NFR-PERF-02 | TS-NFR-01 |
| NFR-PERF-03 | TS-NFR-01 |
| NFR-PERF-04 | TS-NFR-02 |
| NFR-PERF-05 | TS-NFR-02 |
| NFR-PERF-06 | TS-NFR-02 |
| NFR-PERF-07 | TS-NFR-02 |
| NFR-REL-01 | TS-NFR-03 |
| NFR-REL-02 | TS-NFR-04 |
| NFR-REL-03 | TS-NFR-05, TS-NFR-17 |
| NFR-REL-04 | TS-NFR-03 |
| NFR-PORT-01 | TS-NFR-06 |
| NFR-PORT-02 | TS-NFR-07 |
| NFR-PORT-03 | TS-NFR-07 |
| NFR-PORT-04 | TS-NFR-07 |
| NFR-USE-01 | TS-NFR-12 |
| NFR-USE-02 | TS-NFR-12 |
| NFR-USE-03 | TS-NFR-11 |
| NFR-DATA-01 | TS-NFR-13 |
| NFR-DATA-02 | TS-NFR-13 |
| NFR-DATA-03 | TS-NFR-05, TS-NFR-13 |
| NFR-DATA-04 | TS-NFR-14 |
| NFR-DC-01 | TS-NFR-07, TS-NFR-10 |
| NFR-DC-02 | TS-NFR-08 |
| NFR-DC-03 | TS-NFR-09 |
| NFR-DC-04 | TS-NFR-10 |
| NFR-DC-05 | TS-NFR-09 |
| NFR-DC-06 | TS-NFR-13, TS-NFR-16 |
| NFR-DC-07 | TS-NFR-10 |
| NFR-MNT-01 | TS-NFR-15 |
| NFR-MNT-02 | TS-NFR-15 |
| NFR-MNT-03 | TS-NFR-15 |
| NFR-MNT-04 | TS-NFR-15 |
| NFR-MNT-05 | TS-NFR-15 |
| NFR-OTH-01 | TS-NFR-10 |
| NFR-OTH-02 | TS-NFR-16 |
| NFR-OTH-03 | TS-NFR-14 |
| NFR-OTH-04 | TS-NFR-16 |
| NFR-OTH-05 | TS-NFR-16 |
| CON-1 | TS-NFR-10 |
| CON-2 | TS-NFR-10 |
| CON-3 | TS-NFR-10 |
| CON-4 | TS-NFR-11 |
| CON-5 | TS-NFR-11 |
| CON-6 | TS-NFR-11 |
| CON-7 | TS-NFR-08, TS-NFR-10 |
| CON-8 | TS-NFR-11 |
| CON-9 | TS-NFR-10 |
| CON-10 | TS-NFR-10 |
| AS-2 | TS-NFR-16 |
| AS-3 | TS-NFR-13 |
| ADR-049, ADR-062, ADR-063, ADR-065 | TS-NFR-05, TS-NFR-14, TS-NFR-17 |
| VT-PRF (performance protocol) | TS-NFR-01, TS-NFR-02 |
| VT-FLT (REL and DATA faults) | TS-NFR-03, TS-NFR-04, TS-NFR-05 |
| VT-CNF (conformance) | TS-NFR-06, TS-NFR-08, TS-NFR-09 |
| VT-STR, VT-ENV, VT-EVL, VT-TRC | TS-NFR-11, TS-NFR-15 |
