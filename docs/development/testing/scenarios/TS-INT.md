# Test Scenarios: Area INT (Interfaces and Usage Modes)

| Item | Value |
| --- | --- |
| Part of | `Test-Scenarios.md` (PLG-TSC-001), Section 7 |
| Companion | `../cases/TC-INT.md` |
| Area code | INT |
| Scenarios | 29 (TS-INT-01 to TS-INT-29) |
| Cases | 230 (TC-INT-001 to TC-INT-230) |

## Introduction

This part holds the test scenarios of the feature set INT: the frontend protocol, the daemon JSON-RPC interface, the command-line interface, the MCP tools, the library API, the Plugness side of the host integrations (hook command, Claude Code files and events, Codex App Server client, launcher), the extension protocol, the backend interfaces and their conformance suites, the Egress Proxy and connector gateway interfaces, the infrastructure interfaces (git, SQLite, OpenTelemetry), and the identity of results across library, CLI, daemon, and hook.

Requirement families covered: `FR-FEP`, `FR-OPS-01` to `FR-OPS-08`, `FR-DLG-01`, `EI-10` to `EI-24`, `NFR-DC-06`, and the interface requirements `IF-FEP`, `IF-IPC`, `IF-CLI`, `IF-MCP`, `IF-LIB`, `IF-HOST`, `IF-EXT`, `IF-BKD`, `IF-PRX`. Supporting references: `CHK-6021`, `CHK-8001` to `CHK-8003`, the error codes `PLG-8002`, `PLG-8101` to `PLG-8104`, `PLG-8301`, `PLG-8302`, `PLG-9001` to `PLG-9011`, and the beliefs B1, B2, B4, B5, B6, B8, B9, B10, B12, B13.

Annexes used: the interface specification (Annex C, all sections), the IR and resource specification (Annex B: error catalog, exit-code relevant checks, `Extension` resource), the runtime behavior specification (Annex E: operation semantics, decision pipeline, recovery), the component annexes (A1 to A3) for the fields that interface tools expose, and the verification specification (Annex F: fake hosts `fake-claude` and `fake-codex`, the fake frontend `plugness-frontend-fake` and its failure modes, fixture projects, conformance vectors, and fault points).

Conventions: scenario fields follow Section 5.2 of `Test-Scenarios.md`. Fixture names (`code-worker`, `empty-minimal`, `all-kinds`, `multi-agent-group`, `readonly-reviewer`, `monorepo-2-domains`, `web-egress`) and the fake hosts are those of the verification annex. The extension code-hash field is written `code_sha256`, the name used by the resource schema. Time limits are tested at both sides of the boundary. Cases that need an unverified host fact carry the gate tag in their Exec column and in the scenario field Gate.

## Scenarios

### TS-INT-01 Frontend process framing and handshake

| Field | Value |
| --- | --- |
| ID | TS-INT-01 |
| Title | Frontend process framing and handshake |
| Objective | Show that the core talks to a frontend only through line-framed JSON-RPC 2.0, calls `handshake` first, and refuses a frontend with another protocol or IR version. |
| Feature set and components | INT; Rule Builder (RBL) core side of the frontend protocol; fake frontend. |
| Trace | FR-FEP-01, FR-FEP-02, IF-FEP-01, IF-FEP-17, EI-22, B13, IF-FEP-09, IF-FEP-10, CHK-8003, PLG-8103, B5, IF-FEP-02, FR-FEP-12, PLG-8302, IF-FEP-04, IF-FEP-05, IF-FEP-13 |
| Test conditions | TCOND-INT-01 One JSON value per line, `jsonrpc` 2.0, same id.<br>TCOND-INT-02 `handshake` before every other method.<br>TCOND-INT-03 Protocol and IR-version mismatch is refused.<br>TCOND-INT-04 Stdout carries only responses; ids match; no pipelining.<br>TCOND-INT-05 Shutdown by closing stdin, kill after 5 s. |
| Coverage items | Methods: handshake, compile before handshake; error codes -32700, -32600, -32601, -32602, -32001; protocol 1 vs 2; irVersion inside vs outside the set; boundary 4900 ms vs 5100 ms for exit delay; PLG-8103, PLG-8302. |
| Technique | Requirements-based testing; equivalence partitioning; boundary value analysis; error guessing. |
| Quality characteristic | Compatibility; reliability. |
| Level and mode | Integration; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `plugness-frontend-fake` built and pinned in `frontends.lock`; project `empty-minimal` with `fake-ir.json`; stdio capture wrapper. |
| Scenario flow | Run validate against the fake frontend in each mode; inspect the captured traffic; drive the frontend directly for error classes. |
| Pass criteria | Every case passes; a mismatch always ends with exit 3 and no new snapshot. |
| Gate | none |
| Cases | TC-INT-001 to TC-INT-008 |


### TS-INT-02 Frontend selection, detect, and the IR pass-through

| Field | Value |
| --- | --- |
| ID | TS-INT-02 |
| Title | Frontend selection, detect, and the IR pass-through |
| Objective | Show that exactly one frontend is chosen, that zero or several detections are errors without guessing, that `--frontend ir` runs the same checks, and that unlisted optional methods are never sent. |
| Feature set and components | INT; Rule Builder (RBL); fake, yaml, and onto frontends. |
| Trace | FR-FEP-04, IF-FEP-18, PLG-8301, B5, FR-FEP-05, IF-FEP-32, IF-FEP-33, IR-15, DR-RBL-09, FR-FEP-03, IF-FEP-11, IF-CLI-09, IF-FEP-12 |
| Test conditions | TCOND-INT-06 detect none, one, several.<br>TCOND-INT-07 explicit `--frontend` skips detect.<br>TCOND-INT-08 IR file path gives the same snapshot ID and the same checks.<br>TCOND-INT-09 Optional method not listed gives "not supported by this frontend". |
| Coverage items | Detect partitions {none, one, several}; PLG-8301; exit 1 for unsupported optional operations (six commands); capability list truthfulness. |
| Technique | Equivalence partitioning; metamorphic testing; error guessing. |
| Quality characteristic | Functional suitability; usability. |
| Level and mode | Integration; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Frontends `yaml`, `onto`, `fake` installed and pinned; fixture projects `code-worker`, `empty-minimal`. |
| Scenario flow | Run validate in directories with none, one, and two entry files; run with `--frontend`; run the optional commands against a frontend with a short capability list. |
| Pass criteria | Selection and refusals as stated; no request for an unlisted method appears in the captures. |
| Gate | none |
| Cases | TC-INT-009 to TC-INT-014 |


### TS-INT-03 Frontend pinning by hash

| Field | Value |
| --- | --- |
| ID | TS-INT-03 |
| Title | Frontend pinning by hash |
| Objective | Show that a frontend binary whose SHA-256 differs from `frontends.lock` is never started, for every command that starts a frontend. |
| Feature set and components | INT; Rule Builder (RBL) core service. |
| Trace | FR-FEP-06, IF-FEP-06, CHK-8002, PLG-8102, B1, B5, FR-FEP-12 |
| Test conditions | TCOND-INT-10 Matching hash runs.<br>TCOND-INT-11 One-byte difference refuses with PLG-8102 and starts no process.<br>TCOND-INT-12 Only the entry of the current platform counts. |
| Coverage items | Hash equal / one byte more; own-platform vs other-platform entry; five commands that start a frontend; CHK-8002. |
| Technique | Requirements-based testing; boundary value analysis; equivalence partitioning. |
| Quality characteristic | Security. |
| Level and mode | Integration; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Pinned fake frontend; process monitor; valid active snapshot S0. |
| Scenario flow | Run with the right hash, tamper the binary, run commands, compare process starts and snapshot reference. |
| Pass criteria | Zero frontend process starts in the tamper cases; exit 3; S0 unchanged. |
| Gate | none |
| Cases | TC-INT-015 to TC-INT-018 |


### TS-INT-04 Frontend execution limits and isolation

| Field | Value |
| --- | --- |
| ID | TS-INT-04 |
| Title | Frontend execution limits and isolation |
| Objective | Show that a frontend runs in the project root with an allow-listed environment, a call timeout, an output limit, and no network. |
| Feature set and components | INT; Rule Builder (RBL); fake frontend modes `slow`, `oversize`, `network`. |
| Trace | FR-FEP-07, IF-FEP-03, IF-FEP-08, IF-FEP-07, PLG-8104, FR-FEP-12, PLG-8002, FR-FEP-08, CON-4, B5 |
| Test conditions | TCOND-INT-13 cwd and environment allow list.<br>TCOND-INT-14 30 s compile limit and 10 s light limit.<br>TCOND-INT-15 64 MiB output limit.<br>TCOND-INT-16 No network for the frontend; core works offline. |
| Coverage items | Environment variables (8 allowed names, 3 forbidden examples); boundaries 29 s/31 s, 9.5 s/10.5 s, 67108864/67108865 bytes; PLG-8104, PLG-8002. |
| Technique | Boundary value analysis; requirements-based testing; inspection. |
| Quality characteristic | Security; reliability. |
| Level and mode | Integration; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake frontend with `fake-mode.json`; sandbox that blocks network. |
| Scenario flow | Run validate or schema export per limit; read `env.out` and `net.out`; review dependency lists. |
| Pass criteria | Each limit is enforced exactly at the stated boundary; the frontend is killed and not left running. |
| Gate | none |
| Cases | TC-INT-019 to TC-INT-023 |


### TS-INT-05 Compile contract and fail-closed handling of frontend faults

| Field | Value |
| --- | --- |
| ID | TS-INT-05 |
| Title | Compile contract and fail-closed handling of frontend faults |
| Objective | Show that a frontend failure is a configuration error, that the core revalidates every IR, and that no stale snapshot is used as fallback. |
| Feature set and components | INT; Rule Builder (RBL); snapshot pinning. |
| Trace | FR-FEP-12, IF-FEP-14, CHK-8001, IR-36, B5, PLG-8302, IF-FEP-15, DR-RBL-11, PLG-3104, IF-FEP-16, IF-FEP-19, DR-RBL-10, PLG-3107 |
| Test conditions | TCOND-INT-17 `ir: null` or crash gives exit 3 and keeps the active snapshot.<br>TCOND-INT-18 Core revalidation of IR (unknown key, irVersion).<br>TCOND-INT-19 Diagnostic ownership range PLG-1xxx to 5xxx.<br>TCOND-INT-20 `selector` and `--set` semantics. |
| Coverage items | Failure modes: syntax error, crash, unknown key, bad irVersion, PLG-6xxx emitted by a frontend, PLG-5xxx accepted, inputs outside root; PLG-3104, PLG-3001, PLG-3107, PLG-8302. |
| Technique | Requirements-based testing; equivalence partitioning; fault injection; metamorphic testing. |
| Quality characteristic | Reliability; security. |
| Level and mode | Integration; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Valid active snapshot S0; fake frontend modes `crash`, `reads-outside`; IR corpus. |
| Scenario flow | Break the sources or the frontend; run validate; compare the snapshot reference and the diagnostics. |
| Pass criteria | Exit 3 in every fault case; the active snapshot reference is unchanged; diagnostics have `frontend` set. |
| Gate | none |
| Cases | TC-INT-024 to TC-INT-029 |


### TS-INT-06 Reproducible compile and the runtime path

| Field | Value |
| --- | --- |
| ID | TS-INT-06 |
| Title | Reproducible compile and the runtime path |
| Objective | Show that `--reproduce` detects nondeterminism, that hooks never start a frontend, and that changed sources make a security-event hook deny. |
| Feature set and components | INT; Rule Builder (RBL); hook binary. |
| Trace | FR-FEP-09, IF-FEP-30, IR-37, DR-RBL-16, PLG-8101, B6, FR-FEP-10, IF-FEP-31, IF-HOST-04, DR-RBL-21, FR-FEP-11, IR-38, PLG-9003, B1, B8 |
| Test conditions | TCOND-INT-21 Two compiles in separate processes compared by hash.<br>TCOND-INT-22 1000 hook calls start zero frontends.<br>TCOND-INT-23 Stale snapshot (size or mtime) denies with PLG-9003; no hashing. |
| Coverage items | reproduce pass / PLG-8101; hook stale / fresh; size change, mtime change, content change with equal size and mtime; `plugness:pack/` sidecar entries skipped. |
| Technique | Requirements-based testing; boundary value analysis; process monitoring. |
| Quality characteristic | Reliability; performance efficiency; security. |
| Level and mode | System; HL/CC and LC/CC. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Applied project `code-worker`; fake mode `nondeterministic`; process monitor. |
| Scenario flow | Validate with and without `--reproduce`; run hook batches; edit sources and run the hook. |
| Pass criteria | PLG-8101 only for the nondeterministic frontend; zero frontend starts in hooks; PLG-9003 as defined. |
| Gate | none |
| Cases | TC-INT-030 to TC-INT-034 |


### TS-INT-07 Optional frontend methods A: schema, fmt, migrate, init, explain

| Field | Value |
| --- | --- |
| ID | TS-INT-07 |
| Title | Optional frontend methods A: schema, fmt, migrate, init, explain |
| Objective | Show that the optional methods work through the CLI, that the frontend returns content and the core writes it, and that confirmations are enforced. |
| Feature set and components | INT; frontend `yaml`; CLI commands `schema export`, `fmt`, `migrate`, `init`, `explain`. |
| Trace | FR-FEP-03, IF-FEP-20, IF-FEP-29, IF-CLI-20, IF-FEP-21, IF-CLI-19, IF-CLI-08, IF-FEP-22, IF-CLI-21, IF-FEP-23, IF-CLI-13, FR-YML-15, IF-FEP-24, IF-CLI-18, PLG-3104, PLG-8101 |
| Test conditions | TCOND-INT-24 Files are written by the core only.<br>TCOND-INT-25 `--check`, `--write`, `--yes`, and the no-terminal refusal.<br>TCOND-INT-26 Unknown preset and unknown code errors. |
| Coverage items | Decision table for `fmt` (check, tty, yes) and `migrate` (write); init partitions {known, existing, force, unknown}; explain owners {frontend, core, unknown}. |
| Technique | Requirements-based testing; decision table testing; equivalence partitioning. |
| Quality characteristic | Functional suitability; usability. |
| Level and mode | Integration; all. |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Frontend `yaml` pinned; a project with non-canonical key order and an old `apiVersion` resource. |
| Scenario flow | Run each command with and without confirmation options; hash files before and after. |
| Pass criteria | No file changes without confirmation; exit codes as stated. |
| Gate | none |
| Cases | TC-INT-035 to TC-INT-039 |


### TS-INT-08 Optional frontend methods B: packs, export and convert, query

| Field | Value |
| --- | --- |
| ID | TS-INT-08 |
| Title | Optional frontend methods B: packs, export and convert, query |
| Objective | Show pack inspection and locking, the expanded conversion with round-trip verification, and the read-only SPARQL query with its limits. |
| Feature set and components | INT; frontends `yaml` and `onto`; operations `pack.*`, `config.convert`, `ir.query`. |
| Trace | FR-FEP-03, IF-FEP-25, IF-FEP-26, IF-FEP-27, IF-CLI-22, IF-FEP-29, IF-FEP-28, IF-CLI-26, B13, IF-FEP-34, IF-FEP-35, IF-IPC-15 |
| Test conditions | TCOND-INT-27 Pack list, show, eject, lock and `--check`.<br>TCOND-INT-28 Convert needs an empty target and an `export` capability.<br>TCOND-INT-29 SPARQL is read-only; limit 1 to 10000. |
| Coverage items | Pack partitions {known, existing target, unknown}; lock check {equal, different}; convert {empty, non-empty, no export}; `limit` 0, 1, 10000, 10001; forbidden forms; capability absent. |
| Technique | Equivalence partitioning; boundary value analysis; metamorphic testing. |
| Quality characteristic | Functional suitability; maintainability. |
| Level and mode | Integration; all. |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Bundled pack `starter`; ontology project `readonly-reviewer`; YAML project `all-kinds`. |
| Scenario flow | Run each command or IPC call; compare snapshot IDs and written files. |
| Pass criteria | Results as stated; the snapshot ID never changes through `ir.query`; no overwrite of existing files. |
| Gate | none |
| Cases | TC-INT-040 to TC-INT-043 |


### TS-INT-09 Daemon endpoint, framing, handshake, and authentication

| Field | Value |
| --- | --- |
| ID | TS-INT-09 |
| Title | Daemon endpoint, framing, handshake, and authentication |
| Objective | Show that the daemon is reachable only through an owner-only local endpoint, rejects wrong versions and wrong tokens, and separates operator and agent roles. |
| Feature set and components | INT; daemon IPC; operator token; per-session agent token. |
| Trace | EI-20, IF-IPC-01, IF-IPC-02, IF-IPC-03, NFR-SEC-06, B1, NFR-PORT-01, IF-IPC-04, IF-IPC-05, EI-21, IF-IPC-06, IF-IPC-07, NFR-DC-06, EI-24, IF-IPC-08, GLO 4.3.21, IF-IPC-09, IF-IPC-10, IF-CLI-10, IF-IPC-11, IF-IPC-12, NFR-SEC-07, IF-IPC-26 |
| Test conditions | TCOND-INT-30 Unix socket or named pipe, owner only, no TCP.<br>TCOND-INT-31 Line limit 8 MiB; `ipc.hello` first within 5 s.<br>TCOND-INT-32 Protocol version check.<br>TCOND-INT-33 Operator token and agent session token checks.<br>TCOND-INT-34 Operator-only methods refused to agents and recorded. |
| Coverage items | Roles {operator, agent}; tokens {right, wrong, missing, unknown session, ended session}; boundaries 8388608/8388609 bytes, 4900/5100 ms, protocol 1/2; error codes -32600, -32010, -32011, -32012, -32013. |
| Technique | Requirements-based testing; boundary value analysis; equivalence partitioning; inspection. |
| Quality characteristic | Security. |
| Level and mode | System; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `plugness serve` running with `PLUGNESS_HOME` set; running sessions with token files; a second OS user for the access test. |
| Scenario flow | Inspect the endpoint, then open connections with valid and invalid hellos and call methods per role. |
| Pass criteria | No method runs on a connection that failed authentication; every agent attempt on an operator method is refused and recorded. |
| Gate | GATE G0-12 for the Windows pipe case only; the rest none. |
| Cases | TC-INT-044 to TC-INT-055 |


### TS-INT-10 Daemon errors, cancellation, fallback, and hosted services

| Field | Value |
| --- | --- |
| ID | TS-INT-10 |
| Title | Daemon errors, cancellation, fallback, and hosted services |
| Objective | Show the error model (results versus protocol errors), cancellation, the behavior with and without a daemon, and the services the daemon hosts. |
| Feature set and components | INT; daemon IPC; Work Dispatcher, Hub, approval queue, Agent Watch, Egress Proxy. |
| Trace | IF-IPC-13, IF-IPC-18, IF-IPC-14, IF-IPC-15, IF-IPC-16, IF-IPC-20, IF-CLI-29, IF-IPC-19, FR-OPS-05, NFR-AVL-02, B13, IF-PRX-01 |
| Test conditions | TCOND-INT-35 Operation failure is a result; protocol failure is an error object.<br>TCOND-INT-36 `ipc.cancel` never returns partial data.<br>TCOND-INT-37 Same result without a daemon.<br>TCOND-INT-38 Hosted services work; single-session use works without them. |
| Coverage items | Error codes -32700, -32601, -32602, -32014; `serve.start` repeat; daemon up / stale socket / no socket. |
| Technique | Requirements-based testing; equivalence partitioning; fault injection; metamorphic testing. |
| Quality characteristic | Reliability; compatibility. |
| Level and mode | System; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Operator connection; project `code-worker` and `multi-agent-group`; fake host. |
| Scenario flow | Call operations that fail and succeed; cancel a long call; kill the daemon and repeat a CLI call. |
| Pass criteria | Outputs equal with and without daemon after normalization; services respond as stated. |
| Gate | none |
| Cases | TC-INT-056 to TC-INT-061 |


### TS-INT-11 Operation catalog: every method of the common operation list

| Field | Value |
| --- | --- |
| ID | TS-INT-11 |
| Title | Operation catalog: every method of the common operation list |
| Objective | Show that every operation of the common list is implemented over the daemon with the documented params and data, and that limits and selectors are enforced. |
| Feature set and components | INT; API facade `plugness-api`; daemon methods. |
| Trace | FR-OPS-01, IF-IPC-17, IF-IPC-18, FR-DLG-01, FR-FEP-03, IF-IPC-15, IF-IPC-11, ADR-069, ADR-056 |
| Test conditions | TCOND-INT-39 One call per method with the documented data members.<br>TCOND-INT-40 List limits at the boundary and beyond.<br>TCOND-INT-41 Exactly-one selectors and required Domain. |
| Coverage items | All operations of FR-OPS-01 by group (configuration 9, query and session 5, live/control/approval 6, ledger/task/hub/note 10, knowledge/trail/doctor/cache/watch 8, frontend-backed/dev/test 11); boundaries 1000/1001 and k 0, 1, 50, 51; selector combinations. |
| Technique | Requirements-based testing; boundary value analysis; decision table testing. |
| Quality characteristic | Functional suitability. |
| Level and mode | System; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Operator connection; fixtures with 1200 tasks, 1200 Trail records, a knowledge index, a frozen golden image, a pending approval. |
| Scenario flow | Send the calls grouped by operation group and read the envelope. |
| Pass criteria | Every reply is an envelope with `schema` 1 and the documented members; invalid inputs are refused. |
| Gate | none |
| Cases | TC-INT-062 to TC-INT-070 |


### TS-INT-12 Events and streams

| Field | Value |
| --- | --- |
| ID | TS-INT-12 |
| Title | Events and streams |
| Objective | Show ordered event delivery, the nine event types, backpressure, secret masking, and confirmation of stop. |
| Feature set and components | INT; daemon event streams; library `events()`. |
| Trace | IF-IPC-21, IF-LIB-03, IF-IPC-22, IF-IPC-23, IF-IPC-24, IF-IPC-25, B2, B8, IF-LIB-06 |
| Test conditions | TCOND-INT-42 Subscribe, resume, unsubscribe, disconnect.<br>TCOND-INT-43 Event types and data shapes.<br>TCOND-INT-44 Buffer limit 10000 per subscription.<br>TCOND-INT-45 No secret in events. |
| Coverage items | State {subscribed, ended}; nine event types; boundary 10000/10001 buffered events; `stopping` then `cancelled`. |
| Technique | State transition testing; equivalence partitioning; boundary value analysis; random testing. |
| Quality characteristic | Reliability; security. |
| Level and mode | System; all. |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake-host session producing events; stalled-client harness. |
| Scenario flow | Subscribe and drive a session through all event kinds; stall a client; stop a session. |
| Pass criteria | `seq` strictly increasing; overflow ends the stream with `events_dropped` without blocking other clients. |
| Gate | none |
| Cases | TC-INT-071 to TC-INT-075 |


### TS-INT-13 CLI global rules and exit codes

| Field | Value |
| --- | --- |
| ID | TS-INT-13 |
| Title | CLI global rules and exit codes |
| Objective | Show root discovery, output rules, environment handling, confirmation rules, and the exit code table with its triggers. |
| Feature set and components | INT; CLI `plugness`. |
| Trace | IF-CLI-02, FR-FEP-04, IF-CLI-04, IF-CLI-01, DR-RBL-10, IF-CLI-05, IF-CLI-06, CON-5, NFR-PORT-01, IF-CLI-03, IF-CLI-07, B12, IF-CLI-08, B5, IF-CLI-11, PLG-7002, PLG-7005, IF-CLI-28, IF-CLI-34, B9, IF-CLI-17, IF-CLI-24, IF-CLI-25, IF-CLI-36, IF-HOST-55, PLG-9037, IF-CLI-12, B13, IF-CLI-45, IF-CLI-46, NFR-SEC-07, B1, ADR-056 |
| Test conditions | TCOND-INT-46 Root discovery and overrides.<br>TCOND-INT-47 `--json` is exactly one envelope.<br>TCOND-INT-48 Four environment variables only; no user-global files.<br>TCOND-INT-49 Exit codes 0, 1, 2, 3, 4, 5, 6, 7, 10 and no others.<br>TCOND-INT-50 Platform-independent output. |
| Coverage items | Exit code table (9 codes, 2 unassigned); confirmation matrix; usage error classes; CI recipes. |
| Technique | Requirements-based testing; decision table testing; equivalence partitioning; random testing. |
| Quality characteristic | Usability; portability. |
| Level and mode | System; LC/CC and LC/CX. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture projects; fake home with canary files; fake hosts. |
| Scenario flow | Run commands in the failure classes and record exit code, stdout, and stderr. |
| Pass criteria | Exit codes and output rules as stated in every case. |
| Gate | none |
| Cases | TC-INT-076 to TC-INT-087 |


### TS-INT-14 CLI command reference: configuration and query commands

| Field | Value |
| --- | --- |
| ID | TS-INT-14 |
| Title | CLI command reference: configuration and query commands |
| Objective | Show synopsis, options, `--json` data, side effects, and exit codes of validate, plan, apply, drift, freeze, golden verify, diff, explain, and read. |
| Feature set and components | INT; CLI configuration and query commands. |
| Trace | IF-CLI-14, IF-FEP-33, DR-RBL-10, PLG-6009, IF-CLI-15, CHK-7011, CHK-7012, IF-MCP-04, IF-CLI-16, IF-CLI-17, IF-HOST-55, FR-HST-02, IF-CLI-23, IF-CLI-24, IF-CLI-25, PLG-8201, IF-CLI-18, IF-CLI-27, FR-RDR-08, ADR-069, ADR-070 |
| Test conditions | TCOND-INT-51 validate warnings vs errors.<br>TCOND-INT-52 plan has no side effect and lists Plugness tools.<br>TCOND-INT-53 apply and drift states and exit codes.<br>TCOND-INT-54 read exit code per Reader cause. |
| Coverage items | Commands: validate, plan, apply, drift, freeze, golden verify, diff, explain (3 forms), read (6 causes). |
| Technique | Requirements-based testing; equivalence partitioning; state transition testing. |
| Quality characteristic | Functional suitability. |
| Level and mode | System; LC/CC and LC/CX. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture projects, fake host manifests, golden image. |
| Scenario flow | Run each command in normal and failing situations. |
| Pass criteria | Exit codes, data members, and side effects as stated. |
| Gate | none |
| Cases | TC-INT-088 to TC-INT-093 |


### TS-INT-15 CLI command reference: session, daemon, operator, ledger, and development commands

| Field | Value |
| --- | --- |
| ID | TS-INT-15 |
| Title | CLI command reference: session, daemon, operator, ledger, and development commands |
| Objective | Show run, serve, live, control, approve and deny, ledger, task, hub, trail, doctor, cache, knowledge, watch, backend and ext test, hook, mcp, shell-env, and conformance. |
| Feature set and components | INT; CLI runtime and operator commands. |
| Trace | IF-CLI-28, FR-DLG-01, IF-CLI-29, IF-IPC-20, IF-CLI-30, PLG-9044, PLG-9045, PLG-9046, IF-CLI-31, PLG-9039, PLG-9040, IF-CLI-32, PLG-9041, PLG-9042, B1, IF-CLI-33, IF-CLI-34, IF-CLI-35, PLG-9031, IF-CLI-36, PLG-9037, IF-CLI-37, IF-CLI-10, FR-ATT-03, NFR-SEC-07, B4, IF-CLI-38, IF-CLI-39, IF-CLI-40, EI-15, IF-CLI-41, FR-OPS-07, IF-CLI-42, IF-CLI-43, FR-OPS-03, IF-CLI-44, IF-HOST-38, NFR-SEC-04, IF-CLI-47, IF-IPC-27, VT-CNF-10, RS-LIVE-02, RS-LIVE-09, ADR-056, ADR-055, ADR-076, ADR-083 |
| Test conditions | TCOND-INT-55 Each command has its required options and exit codes.<br>TCOND-INT-56 Operator commands record their effect in the Trail.<br>TCOND-INT-57 Rejected changes use exit 3 or 1 as stated.<br>TCOND-INT-58 hook and mcp have their own exit rules. |
| Coverage items | 20 commands or command groups; rejection reasons PLG-9039 to PLG-9046 where they apply; approval state transitions. |
| Technique | Requirements-based testing; equivalence partitioning; state transition testing. |
| Quality characteristic | Functional suitability; security. |
| Level and mode | System; LC/CC, LC/CX, HL/CC. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake hosts; running sessions; pending approvals; tasks in several states. |
| Scenario flow | Run each command in the success and failure classes and read exit code, data, and Trail. |
| Pass criteria | As stated per case. |
| Gate | GATE G0-01 (hook), G0-06 (shell-env for Codex), G0-08 (doctor probe) for the cases that carry those tags. |
| Cases | TC-INT-094 to TC-INT-106 |



### TS-INT-16 MCP server: tool set, exposure rule, caller context, errors

| Field | Value |
| --- | --- |
| ID | TS-INT-16 |
| Title | MCP server: tool set, exposure rule, caller context, errors |
| Objective | Show that the MCP server offers exactly the eleven agent tools under the exposure rule, takes the caller context from the session, runs every call through the decision pipeline, and offers no operator tool. |
| Feature set and components | INT; `plugness mcp`; Tool Port (TPT), Action Policy (POL), Trail (TRL). |
| Trace | FR-OPS-03, EI-14, IF-MCP-01, B1, GLO 4.1.3, IF-MCP-03, IF-MCP-17, FR-DLG-01, B5, IF-MCP-02, IF-MCP-25, FR-DLG-05, IF-MCP-04, FR-DEC-02, FR-TPT-01, ADR-023, B8, IF-MCP-05, IF-MCP-14, IF-MCP-07, IF-MCP-08, IF-MCP-09, IF-MCP-10, IF-MCP-11, IF-MCP-12, IF-MCP-13, IF-MCP-15, IF-MCP-16, IF-MCP-28, IF-MCP-06, AC-ISH-1, B2 |
| Test conditions | TCOND-INT-59 Tool list equals the eleven names; no operator tool.<br>TCOND-INT-60 Exposure per Blueprint features and task binding.<br>TCOND-INT-61 Inputs cannot carry Domain, session, handle, or epoch.<br>TCOND-INT-62 Policy applies to MCP calls; the Trail record comes first.<br>TCOND-INT-63 Error result shape; data blocks. |
| Coverage items | Decision table (delegate, knowledge, shared, task) six sessions; eleven tools x unknown key; operator-style names (11); stale epoch. |
| Technique | Decision table testing; requirements-based testing; combinatorial testing (each-choice); error guessing. |
| Quality characteristic | Security; functional suitability. |
| Level and mode | System; HL/CC, LC/CC (MCP is used by agents in all four modes). |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake Claude host with an MCP client; Blueprints with the feature combinations; Policy deny rule for `plugness_read`. |
| Scenario flow | List tools per session; call listed and unlisted tools; forge context members; read Trail records. |
| Pass criteria | Tool sets exactly as the table states; unlisted calls refused; no operator operation reachable. |
| Gate | none |
| Cases | TC-INT-107 to TC-INT-113 |


### TS-INT-17 MCP delegation tools

| Field | Value |
| --- | --- |
| ID | TS-INT-17 |
| Title | MCP delegation tools |
| Objective | Show the delegation operations as MCP tools: delegate, collect, accept, request changes, cancel, report done, with their authority limits, states, and error reasons. |
| Feature set and components | INT; Task Ledger (LDG), Delegation Table (DSP); MCP tools. |
| Trace | FR-DLG-01, IF-MCP-07, IF-MCP-18, FR-LDG-02, B10, IF-MCP-19, PLG-9052, PLG-9027, B1, IF-MCP-20, IF-MCP-26, IF-MCP-09, IF-MCP-23, IF-MCP-24, B9, IF-MCP-11, IF-MCP-10, IF-MCP-21, GLO 4.3, IF-MCP-22, IF-MCP-12, FR-DLG-03, B8, IF-MCP-13, FR-ART-01, IF-MCP-27, G0-04, IF-MCP-25, IF-MCP-02, FR-DLG-05, PLG-9059 |
| Test conditions | TCOND-INT-64 Delegation within the caller's authority; exact budget boundary.<br>TCOND-INT-65 Sub-agent cannot delegate; tool intersection.<br>TCOND-INT-66 Accept only with passing check, matching version, current attempt.<br>TCOND-INT-67 Cancel is a request; `cancelled` after confirmation.<br>TCOND-INT-68 Stale coordinator epoch is refused. |
| Coverage items | Tools x error reasons (`not_authorized`, `blueprint_not_delegable`, `scope_exceeds_caller`, `budget_exceeds_caller`, `depth_limit`, `stale_coordinator`, `invalid_input`, `invalid_state`, `check_not_passed`, `artifact_version_mismatch`, `stale_attempt`, `no_attempt`); budget 2.00 vs 2.01; lengths 8000/8001, 50/51, 100/101, 16000/16001; transitions queued, running, checking, done, cancelling, cancelled; forbidden: cancel of a terminal task, accept in `running`. |
| Technique | Boundary value analysis; decision table testing; state transition testing; metamorphic testing. |
| Quality characteristic | Functional suitability; security. |
| Level and mode | System; HL/CC, LC/CC, LC/CX. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Main Agent and Sub-agent sessions on fake hosts; tasks in `checking` with various check results. |
| Scenario flow | Delegate, report, collect, request changes, accept, cancel across the states. |
| Pass criteria | Output schemas and error reasons as stated; no state change on any refusal. |
| Gate | GATE G0-04 for the case that compares the two start paths; the rest none. |
| Cases | TC-INT-114 to TC-INT-125 |


### TS-INT-18 MCP tools: read, status, hub, knowledge, notes

| Field | Value |
| --- | --- |
| ID | TS-INT-18 |
| Title | MCP tools: read, status, hub, knowledge, notes |
| Objective | Show the remaining agent tools with their input limits, session-bound behavior, and safety rules. |
| Feature set and components | INT; Reader (RDR), Hub (HUB), Knowledge Index (KIX), Shared Workspace (SWS). |
| Trace | IF-MCP-08, FR-OPS-03, RT-LDG-40, B7, IF-MCP-14, FR-RDR-01, IF-MCP-15, B10, PLG-9031, PLG-9025, PLG-9026, IF-MCP-16, FR-KIX-01, B2, IF-MCP-28, DR-SWS-02, ADR-023, B8, ADR-054 |
| Test conditions | TCOND-INT-69 status limited to the caller's subtree.<br>TCOND-INT-70 read uses the session snapshot.<br>TCOND-INT-71 hub_send allows only `question` and `progress`; server fills the envelope.<br>TCOND-INT-72 knowledge_search uses the fixed index version and shields snippets.<br>TCOND-INT-73 note_append is append-only and confined to the caller's directory. |
| Coverage items | Boundaries limit 1/100/101, k 0/1/50/51, query 0/1/1000/1001, text 65536/65537 bytes, name 64/65 characters; hub reasons `routing_denied`, `loop_detected`, `depth_limit`, `schema_invalid`, `backpressure`, `domain_mismatch`; six Reader operations. |
| Technique | Boundary value analysis; equivalence partitioning; error guessing. |
| Quality characteristic | Functional suitability; security. |
| Level and mode | System; HL/CC, LC/CC, LC/CX. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Sessions with the features the tools need; Hub queue; knowledge index; shared notes. |
| Scenario flow | Call each tool with valid, boundary, and invalid inputs; read results, Hub queue, notes, Trail. |
| Pass criteria | Limits enforced on both sides; notes never change existing entries. |
| Gate | none |
| Cases | TC-INT-126 to TC-INT-131 |


### TS-INT-19 Library API (TypeScript and Python)

| Field | Value |
| --- | --- |
| ID | TS-INT-19 |
| Title | Library API (TypeScript and Python) |
| Objective | Show the library mode: types, errors, `Session`, events, approval callbacks, cancellation, sync and async rules, registration, and the absence of decision logic in the bindings. |
| Feature set and components | INT; bindings `plugness` (npm) and `plugness` (PyPI). |
| Trace | FR-OPS-04, IF-LIB-01, IF-LIB-05, B13, IF-LIB-02, IF-LIB-03, IF-LIB-04, IF-LIB-10, PLG-9014, B1, B5, IF-LIB-06, IF-LIB-08, IF-LIB-09, IF-LIB-07, FR-OPS-06, FR-OPS-07, IF-LIB-11, IF-EXT-03, IF-LIB-12, CON-1, IF-LIB-13, G0-10, IF-IPC-02, IF-LIB-14, IF-IPC-26, NFR-SEC-07, FR-OPS-01 |
| Test conditions | TCOND-INT-74 Input errors before any core call; `PlugnessError` for failures; decisions as values.<br>TCOND-INT-75 `Session` members and events.<br>TCOND-INT-76 Approval callback outcomes and 15 min timeout.<br>TCOND-INT-77 Callbacks cannot relax decisions; backends must pass the suite.<br>TCOND-INT-78 No decision logic in bindings. |
| Coverage items | Callback outcomes {allow, deny, timeout, throws, single-request scope}; boundary 14:59 / 15:00; names TS vs Python for 9 operations; both language bindings; subprocess mode. |
| Technique | Equivalence partitioning; boundary value analysis; metamorphic testing; inspection. |
| Quality characteristic | Maintainability; portability; functional suitability. |
| Level and mode | System; library, all hosts. |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Built bindings for Node and Python; fake hosts; fake clock. |
| Scenario flow | Call the library as in the Annex C examples and the error and cancellation variants. |
| Pass criteria | Behavior as stated; bindings pass the decision vectors with results equal to the core. |
| Gate | GATE G0-10 for the subprocess-mode case; the rest none. |
| Cases | TC-INT-132 to TC-INT-141 |


### TS-INT-20 Identical results across library, CLI, daemon, and hook

| Field | Value |
| --- | --- |
| ID | TS-INT-20 |
| Title | Identical results across library, CLI, daemon, and hook |
| Objective | Show that the same input gives the same output in every surface after normalization, that the operation set is complete in the surfaces, and that the conformance corpus is protected. |
| Feature set and components | INT; API facade; conformance runners. |
| Trace | FR-OPS-02, NFR-DC-03, IF-IPC-17, IF-HOST-10, RT-DEC-20, B6, B13, IF-IPC-18, IF-CLI-01, VT-CNF-02, NFR-PORT-01, FR-OPS-01, VT-CNF-09, VT-CNF-10, NFR-DC-06, RS-PARAM-03, RS-PARAM-04, EI-21, IF-FEP-10, ADR-069 |
| Test conditions | TCOND-INT-79 One decision vector on six surfaces.<br>TCOND-INT-80 One envelope for library, CLI, and daemon.<br>TCOND-INT-81 Normalizers agree in all runners.<br>TCOND-INT-82 Method map complete.<br>TCOND-INT-83 Corpus manifest protects the vectors; version identifiers present. |
| Coverage items | Surfaces {rust, node, python, cli, daemon, hook}; normalizers {time, pid, rand, paths}; 44 operation names; corpus tamper. |
| Technique | Metamorphic testing; requirements-based testing; equivalence partitioning. |
| Quality characteristic | Compatibility; portability; functional suitability. |
| Level and mode | System; all four modes. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Conformance corpus with manifest; daemon; Node and Python bindings; fake hosts. |
| Scenario flow | Run the vectors through every surface; compare normalized canonical JSON; check the method map. |
| Pass criteria | Zero differing members across surfaces; no `method_not_found` for an operation of the map. |
| Gate | none |
| Cases | TC-INT-142 to TC-INT-147 |


### TS-INT-21 Hook command contract and the fail-closed table

| Field | Value |
| --- | --- |
| ID | TS-INT-21 |
| Title | Hook command contract and the fail-closed table |
| Objective | Show that `plugness hook` processes a call in the documented order, records before it answers, and denies in every fault row of the fail-closed table. |
| Feature set and components | INT; hook binary; Action Trail (TRL), Rule Builder freshness check. |
| Trace | IF-HOST-01, IF-HOST-03, IF-HOST-10, RT-TRL-12, FR-HST-06, B8, IF-HOST-07, IF-HOST-08, B5, IF-HOST-06, PLG-9001, CHK-7006, IF-IPC-19, NFR-AVL-02, FR-FEP-11, PLG-9002, PLG-9004, PLG-9057, RT-REC-07, PLG-9005, IF-HOST-09, RT-SES-23, PLG-9008, PLG-9021, PLG-9010, PLG-9011, IF-HOST-15, RT-SES-20, RT-SES-22, FR-SES-04, IF-HOST-04, IF-HOST-05, FR-HST-09, NFR-SEC-04, B2, IF-HOST-11, NFR-PERF-03, G0-13, IF-HOST-02, FR-HST-08, B4, ADR-073 |
| Test conditions | TCOND-INT-84 Order: parse, freshness, snapshot, decision, Trail, answer.<br>TCOND-INT-85 Bad input, size limit, unknown event.<br>TCOND-INT-86 Watchdog at `hooks.timeout`.<br>TCOND-INT-87 Snapshot, Live, Trail, attach faults.<br>TCOND-INT-88 Observation events and `observe_fail_open`. |
| Coverage items | Fail-closed table rows (15): invalid_hook_input, unknown_event, hook_timeout, hook_internal_error, hook_unreachable, snapshot_invalid, snapshot_stale, live_corrupt, live_unreadable, trail_write_failed, enforcement_below_required, no_domain, not_attached, observe_failed (false and true); boundaries 8388608/8388609 bytes, 1900/2100 ms; PLG-9001 to PLG-9011, PLG-9021. |
| Technique | Decision table testing; boundary value analysis; fault injection; scenario testing. |
| Quality characteristic | Security; reliability; performance efficiency. |
| Level and mode | System; HL/CC. |
| Priority | P1 |
| Environment | ENV-1, ENV-2; ENV-5 for the latency case |
| Preconditions | Applied project; fake Claude host in role `hook-caller` with `payload-map.yaml`; fault tools. |
| Scenario flow | Send hook calls with normal and faulty conditions; read host-format outputs, exit codes, and the Trail. |
| Pass criteria | No `allow` output in any fault row; denial messages start with the matching `PLG-9xxx` code. |
| Gate | GATE G0-01 for the host payload and output form; GATE G0-13 for the latency case. |
| Cases | TC-INT-148 to TC-INT-160 |


### TS-INT-22 Claude Code integration: event handling and generated files

| Field | Value |
| --- | --- |
| ID | TS-INT-22 |
| Title | Claude Code integration: event handling and generated files |
| Objective | Show the handling of each Claude event, and that `apply` writes only the managed parts with backup, idempotence, an accurate record, and a static instruction block. |
| Feature set and components | INT; Claude Code integration (EI-10); `apply`, `drift`; instruction block. |
| Trace | IF-HOST-13, FR-HST-03, B2, IF-HOST-14, RT-TRL-12, B8, IF-HOST-15, IF-HOST-16, B9, IF-HOST-12, IF-HOST-17, G0-02, EI-10, IF-HOST-46, FR-OPS-08, CON-5, FR-HST-02, IF-HOST-47, IF-HOST-48, IF-HOST-53, B6, IF-HOST-54, IF-HOST-55, IF-CLI-17, IF-HOST-49, IF-HOST-50, IF-HOST-51, IF-HOST-52, CHK-7009, ADR-070, ADR-068, ADR-049 |
| Test conditions | TCOND-INT-89 Event table: UserPromptSubmit, PreToolUse order, PostToolUse, Stop, session start, compaction.<br>TCOND-INT-90 Managed parts only; user content byte-identical.<br>TCOND-INT-91 Idempotent apply; backup layout.<br>TCOND-INT-92 `applied.json` and drift states.<br>TCOND-INT-93 Instruction block markers, content, size. |
| Coverage items | Events (6); closure plans A, B, C of G0-02; drift states {ok, modified, missing, stale_snapshot}; boundaries 24576 bytes (75 % of 32768), 40 lines, 4096 bytes. |
| Technique | Decision table testing; state transition testing; metamorphic testing; boundary value analysis. |
| Quality characteristic | Functional suitability; maintainability; portability. |
| Level and mode | System; HL/CC and LC/CC. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake Claude host variants; project `code-worker`; existing user files. |
| Scenario flow | Apply; send events; modify files; run drift. |
| Pass criteria | As stated per case; nothing written outside the project. |
| Gate | GATE G0-01 and GATE G0-02 (each closure plan of G0-02 is tested in its own case part). |
| Cases | TC-INT-161 to TC-INT-168 |


### TS-INT-23 Codex integration: App Server client and generated configuration

| Field | Value |
| --- | --- |
| ID | TS-INT-23 |
| Title | Codex integration: App Server client and generated configuration |
| Objective | Show that the client follows the App Server protocol subset, answers approvals one time only through the decision pipeline, confirms stop, and uses a Plugness-managed configuration. |
| Feature set and components | INT; Codex client (EI-11); Human Attach (ATT), Control (CTL). |
| Trace | EI-11, IF-HOST-24, IF-HOST-25, IF-HOST-26, IF-HOST-27, IF-HOST-18, IF-HOST-31, B1, B8, IF-HOST-19, FR-OSH-02, IF-HOST-23, IF-HOST-32, FR-CTL-02, B4, IF-HOST-33, IF-HOST-21, IF-HOST-20, FR-CTL-01, IF-HOST-34, IF-HOST-28, FR-DLG-04, B7, FR-TPT-03, CON-5, IF-HOST-46, FR-OPS-08, FR-HST-02, IF-HOST-35, IF-HOST-36, IF-HOST-37, FR-BUD-03, IF-HOST-29, IF-HOST-30, FR-HST-04, IF-HOST-22, FR-OCK-01, B9, ADR-068, ADR-065 |
| Test conditions | TCOND-INT-94 Initialization order and no second initialize.<br>TCOND-INT-95 Message classification and final-item authority.<br>TCOND-INT-96 Approval answers one-time; recorded first.<br>TCOND-INT-97 Interrupt keeps `stopping` until confirmed.<br>TCOND-INT-98 Own configuration directory; version range; error categories. |
| Coverage items | Approval policy outcomes {allow, deny, ask}; interrupt variants {normal, dropped, never completes}; error categories (7); version below/in/above. |
| Technique | State transition testing; decision table testing; fault injection; equivalence partitioning. |
| Quality characteristic | Security; reliability; compatibility. |
| Level and mode | System; LC/CX and HL/CX. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (fake Codex App Server) |
| Preconditions | `fake-codex` with the scripts of the cases; fake home with canary config. |
| Scenario flow | Run sessions against the fake and read its recorded requests and responses. |
| Pass criteria | Client messages as stated; no session-scope acceptance chosen; no `cancelled` before `interrupted`. |
| Gate | GATE G0-05 (approvals), GATE G0-06 (configuration directory, shim start), GATE G0-03 (usage). |
| Cases | TC-INT-169 to TC-INT-180 |


### TS-INT-24 Launcher and shim

| Field | Value |
| --- | --- |
| ID | TS-INT-24 |
| Title | Launcher and shim |
| Objective | Show that a session started through the shim has the same guarantees as `plugness run`, that the shim refuses when guarantees cannot be set, and that unwrapped runs are detected. |
| Feature set and components | INT; launcher shim; Run Fingerprint (FPR). |
| Trace | IF-HOST-38, IF-HOST-39, FR-HST-11, IF-CLI-05, B12, IF-HOST-40, IF-HOST-41, B4, IF-HOST-42, NFR-AVL-01, PLG-9002, PLG-9008, B5, IF-HOST-43, B1, IF-HOST-44, IF-CLI-28, IF-HOST-45, IF-HOST-09, FR-HST-12, PLG-9010, ADR-073 |
| Test conditions | TCOND-INT-99 Shim generated and found first on `PATH`; no loop.<br>TCOND-INT-100 Same decisions and Trail as `plugness run`.<br>TCOND-INT-101 Refusal to start; override arguments rejected.<br>TCOND-INT-102 Exit code mapping.<br>TCOND-INT-103 Detection of unwrapped runs. |
| Coverage items | Refusal variants (4); controlled options (4) and pass-through options (2); exit codes 0, 4, 5, 6, 7, 2. |
| Technique | Requirements-based testing; equivalence partitioning; metamorphic testing. |
| Quality characteristic | Security; compatibility. |
| Level and mode | System; HL/CX (and HL/CC for detection). |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake Codex and Claude binaries on `PATH`; applied project. |
| Scenario flow | Generate shim, load shell environment, start hosts through and around the shim. |
| Pass criteria | Host binary never started unwrapped by the shim; detection reported as detection. |
| Gate | GATE G0-06 |
| Cases | TC-INT-181 to TC-INT-186 |


### TS-INT-25 Extension contract

| Field | Value |
| --- | --- |
| ID | TS-INT-25 |
| Title | Extension contract |
| Objective | Show that extensions are called through JSON on standard I/O, can only make a decision stricter, are loaded in declared order, and are pinned by a code hash. |
| Feature set and components | INT; extensions (`plugness_ext/<name>/extension.yaml`); Action Policy (POL). |
| Trace | EI-17, FR-OPS-06, IF-EXT-01, RS-EXTENSION-01, RS-EXTENSION-02, RS-EXTENSION-05, IF-EXT-04, IF-EXT-05, RS-EXTENSION-10, RS-EXTENSION-11, B5, IF-EXT-06, RT-DEC-11, B1, IF-EXT-07, RT-DEC-12, RT-DEC-14, CON-7, PLG-9006, IF-EXT-02, RS-EXTENSION-04, IF-EXT-09, IF-EXT-10, RS-EXTENSION-12, B6, IF-EXT-11, NFR-SEC-08, CHK-6021, IF-EXT-12, RS-EXTENSION-13, B4, IF-EXT-08, AC-ISH-3, IF-EXT-13, IF-CLI-41, ADR-067, ADR-065 |
| Test conditions | TCOND-INT-104 Command and resident modes.<br>TCOND-INT-105 Response shape and reason length.<br>TCOND-INT-106 Strictest-wins combination.<br>TCOND-INT-107 Timeout, crash, malformed give `deny`.<br>TCOND-INT-108 Declared order; hash in the Fingerprint; pin mismatch prevents loading. |
| Coverage items | 3 x 3 decision table; timeout 400/600 ms with `500ms`; reason 1024/1025 characters; pin equal / different / absent; types rule, check, scanner, classifier. |
| Technique | Decision table testing; boundary value analysis; equivalence partitioning; fault injection. |
| Quality characteristic | Security; maintainability. |
| Level and mode | Integration; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Sample extensions (conforming and not); Policy referencing them; clock input. |
| Scenario flow | Decide calls with each extension behavior; load with each pin state; run `doctor` and `ext test`. |
| Pass criteria | The final decision is never less strict than the rule decision; unloadable extensions give `deny`. |
| Gate | none |
| Cases | TC-INT-187 to TC-INT-197 |


### TS-INT-26 Backend interfaces and conformance suites

| Field | Value |
| --- | --- |
| ID | TS-INT-26 |
| Title | Backend interfaces and conformance suites |
| Objective | Show that the twelve backend interfaces have working defaults, Domain isolation, timeouts, error mapping, and a conformance gate that keeps failing adapters from loading. |
| Feature set and components | INT; the twelve backend interfaces; `plugness backend test`. |
| Trace | EI-16, EI-13, IF-BKD-02, CON-6, FR-OPS-07, IF-BKD-22, IF-BKD-23, IF-BKD-24, IF-BKD-09, IF-BKD-03, B1, IF-BKD-04, IF-BKD-01, PLG-8408, IF-BKD-05, IF-BKD-08, IF-BKD-06, RT-REC-14, B5, IF-BKD-07, B4, IF-BKD-10, IF-BKD-11, IF-BKD-12, IF-BKD-13, IF-BKD-14, IF-BKD-21, B8, IF-BKD-15, IF-BKD-16, IF-BKD-17, IF-BKD-18, IF-BKD-19, IF-BKD-20, NFR-SEC-04, B2 |
| Test conditions | TCOND-INT-109 Defaults work with no `backends` entry.<br>TCOND-INT-110 Each default passes its suite on both OS.<br>TCOND-INT-111 Domain required and isolated.<br>TCOND-INT-112 Unavailable or slow backend denies decisions.<br>TCOND-INT-113 Failing adapter not loaded; pass record bound to the code hash. |
| Coverage items | 12 interfaces; handshake variants (4); error reasons (8); timeouts 450/550 ms and 4.9/5.1 s; suite tests sampled from BT-LDG, BT-QUE, BT-TRL, BT-ART, BT-CCH, BT-SEC, BT-SCN, BT-CLS, BT-NTF, BT-MET, BT-IDX, BT-LIV; three provision methods. |
| Technique | Requirements-based testing; boundary value analysis; fault injection; random testing. |
| Quality characteristic | Reliability; compatibility; maintainability. |
| Level and mode | Integration; all. |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Default adapters; sample subprocess and callback adapters (conforming and failing). |
| Scenario flow | Run suites, inject faults, and open projects with declared adapters. |
| Pass criteria | All default suites pass; every fault case ends in `deny` or a refused load as stated. |
| Gate | none |
| Cases | TC-INT-198 to TC-INT-208 |


### TS-INT-27 Egress Proxy and connector gateway interfaces

| Field | Value |
| --- | --- |
| ID | TS-INT-27 |
| Title | Egress Proxy and connector gateway interfaces |
| Objective | Show the proxy protocol behavior, status codes, address blocking, limits, and Trail records, and the gateway call envelope with idempotency, reconcile, and secret handling. |
| Feature set and components | INT; Egress Proxy (EGR), connector gateway (PCN), Credential Broker (CRB). |
| Trace | EI-23, IF-PRX-01, IF-PRX-02, B5, IF-PRX-03, IF-PRX-04, IF-PRX-08, IF-PRX-09, IF-PRX-07, NFR-SEC-09, IF-PRX-05, IF-PRX-06, CHK-6010, IF-PRX-10, IF-PRX-11, FR-EGR-03, B8, IF-PRX-12, IF-PRX-13, FR-HST-07, G0-08, B4, IF-PRX-15, IF-PRX-16, IF-PRX-17, FR-IR-08, PLG-6007, PLG-9028, IF-PRX-18, IF-PRX-19, FR-DLG-04, PLG-6014, B9, IF-PRX-20, IF-PRX-21, FR-CRB-01, NFR-SEC-04, B2, IF-PRX-22, RS-CONNECTOR-50, PLG-9013, G0-11, IF-PRX-14, ADR-071, ADR-049, ADR-051 |
| Test conditions | TCOND-INT-114 Loopback proxy and the six variables.<br>TCOND-INT-115 HTTP and CONNECT decided by (scheme, host, port).<br>TCOND-INT-116 Blocked address ranges and DNS rebinding.<br>TCOND-INT-117 Size limit and Trail-before-forward.<br>TCOND-INT-118 Gateway order, idempotency, reconcile, secrets, MCP schema check. |
| Coverage items | Status codes (7); address range edges (16 values); ports 443/22/80/8080/8443; limit 1048576/1048577; connector write states; schema equal/different. |
| Technique | Boundary value analysis; equivalence partitioning; state transition testing; random testing. |
| Quality characteristic | Security; reliability. |
| Level and mode | System; all (proxy in the session process or in the daemon). |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Network fixtures on loopback (local HTTP and TLS servers, DNS rebinding resolver, SQLite, stub MCP server, stub OTLP). |
| Scenario flow | Send requests through the proxy; call connector tools through the gateway; read the Trail. |
| Pass criteria | Denials as stated, each with a Trail record written first; no secret in any output. |
| Gate | GATE G0-08 (probe case), GATE G0-11 (MCP connector case). |
| Cases | TC-INT-209 to TC-INT-222 |


### TS-INT-28 Infrastructure interfaces: git, SQLite, OpenTelemetry

| Field | Value |
| --- | --- |
| ID | TS-INT-28 |
| Title | Infrastructure interfaces: git, SQLite, OpenTelemetry |
| Objective | Show the software interfaces to git worktrees, the single SQLite database in WAL mode, and the opt-in metrics export. |
| Feature set and components | INT; Workcell (WCL), SQLite store, Agent Watch (WCH). |
| Trace | EI-12, DR-WCL-02, DR-WCL-03, EI-13, DR-LDG-05, RT-REC-02, EI-15, DR-WCH-03, RS-WATCH-16, NFR-SEC-09, B5, ADR-058 |
| Test conditions | TCOND-INT-119 Worktree at the recorded base commit; copy mode otherwise.<br>TCOND-INT-120 WAL, busy timeout, synchronous, foreign keys.<br>TCOND-INT-121 OTLP export only when a Watch resource enables it. |
| Coverage items | Workcell modes {worktree, copy}; unresolvable commit; pragma values; export {none, enabled, removed}. |
| Technique | Equivalence partitioning; requirements-based testing. |
| Quality characteristic | Compatibility; reliability; security. |
| Level and mode | System; all. |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Git repository fixture; stub OTLP collector; two processes. |
| Scenario flow | Start sessions and read git, SQLite, and the collector log. |
| Pass criteria | As stated per case. |
| Gate | none |
| Cases | TC-INT-223 to TC-INT-225 |

### TS-INT-29 Reconciled interface decisions

| Field | Value |
| --- | --- |
| ID | TS-INT-29 |
| Title | Reconciled interface decisions |
| Objective | Show the interface behaviors fixed by the decisions of Annex G: the pinned knowledge search, the code of a failure inside a frontend, one reason string for a refused proxy request, the refusal of commands after `stop`, the three rejection reasons and the one key form of `live set`, and the failure reason of a resume without a stored session ID. |
| Feature set and components | INT; IPC (knowledge), FEP, Egress Proxy (EGR), Web Gate (WEB), CLI (live, control) |
| Trace | IF-IPC-15, IF-MCP-16, IF-FEP-13, YF-FEP-04, YF-FEP-11, YF-CNV-07, IF-PRX-08, IF-PRX-09, IF-PRX-11, IF-CLI-28, IF-CLI-30, IF-CLI-31, DR-KIX-01, DR-EGR-04, DR-WEB-07, DR-CTL-11, DR-CTL-12, DR-SVL-01, DR-INS-07, RT-SES-19, RT-SES-24, RT-LDG-23, RS-LIVE-09, PLG-9012, PLG-9023, PLG-9040, PLG-9044, PLG-9045, ADR-049, ADR-054, ADR-055, ADR-057, ADR-072, ADR-074, ADR-076, ADR-083 |
| Test conditions | TCOND-INT-122 Search with another index version in a session context.<br>TCOND-INT-123 `-32004` reasons and `-32603` as the standard error.<br>TCOND-INT-124 One denial reason in header, body, Trail, and the L1 hook.<br>TCOND-INT-125 Commands and Live writes after `stop`.<br>TCOND-INT-126 Resume without a stored session ID (T19, `resume_failed`). |
| Coverage items | Agent, operator with session, operator without session; four fault modes; seven denial reasons and the L1 hook; states `stopping` and `stopped` times three commands; resume with and without a stored session ID, and a start-step failure. |
| Technique | Equivalence partitioning; fault injection; decision table testing; state transition testing |
| Quality characteristic | Security; reliability |
| Level and mode | Integration and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Daemon, fake frontend, loopback proxy, and a running session as stated in the cases. |
| Scenario flow | Trigger each condition and compare codes, reasons, exit codes, and records. |
| Pass criteria | The stated code, reason, and exit code appear; no superseded string appears. |
| Gate | none |
| Cases | TC-INT-226 to TC-INT-230 |

## Coverage summary

Requirement family to scenarios. The table is derived from the Trace column of the cases of this area.

| Requirement family | IDs covered | Scenarios |
| --- | --- | --- |
| Beliefs (B1 to B13) | B1, B2, B4, B5, B6, B7, B8, B9, B10, B12, B13 | TS-INT-01, TS-INT-02, TS-INT-03, TS-INT-04, TS-INT-05, TS-INT-06, TS-INT-08, TS-INT-09, TS-INT-10, TS-INT-12, TS-INT-13, TS-INT-15, TS-INT-16, TS-INT-17, TS-INT-18, TS-INT-19, TS-INT-20, TS-INT-21, TS-INT-22, TS-INT-23, TS-INT-24, TS-INT-25, TS-INT-26, TS-INT-27, TS-INT-28 |
| CHK | CHK-6010, CHK-6021, CHK-7006, CHK-7009, CHK-7011, CHK-7012, CHK-8001, CHK-8002, CHK-8003 | TS-INT-01, TS-INT-03, TS-INT-05, TS-INT-14, TS-INT-21, TS-INT-22, TS-INT-25, TS-INT-27 |
| CON | CON-1, CON-4, CON-5, CON-6, CON-7 | TS-INT-04, TS-INT-13, TS-INT-19, TS-INT-22, TS-INT-23, TS-INT-25, TS-INT-26 |
| DR-LDG | DR-LDG-05 | TS-INT-28 |
| DR-RBL | DR-RBL-09, DR-RBL-10, DR-RBL-11, DR-RBL-16, DR-RBL-21 | TS-INT-02, TS-INT-05, TS-INT-06, TS-INT-13, TS-INT-14 |
| DR-SWS | DR-SWS-02 | TS-INT-18 |
| DR-WCH | DR-WCH-03 | TS-INT-28 |
| DR-WCL | DR-WCL-02, DR-WCL-03 | TS-INT-28 |
| EI | EI-10, EI-11, EI-12, EI-13, EI-14, EI-15, EI-16, EI-17, EI-20, EI-21, EI-22, EI-23, EI-24 | TS-INT-01, TS-INT-09, TS-INT-15, TS-INT-16, TS-INT-20, TS-INT-22, TS-INT-23, TS-INT-25, TS-INT-26, TS-INT-27, TS-INT-28 |
| FR-ART | FR-ART-01 | TS-INT-17 |
| FR-ATT | FR-ATT-03 | TS-INT-15 |
| FR-BUD | FR-BUD-03 | TS-INT-23 |
| FR-CRB | FR-CRB-01 | TS-INT-27 |
| FR-CTL | FR-CTL-01, FR-CTL-02 | TS-INT-23 |
| FR-DEC | FR-DEC-02 | TS-INT-16 |
| FR-DLG | FR-DLG-01, FR-DLG-03, FR-DLG-04, FR-DLG-05 | TS-INT-11, TS-INT-15, TS-INT-16, TS-INT-17, TS-INT-23, TS-INT-27 |
| FR-EGR | FR-EGR-03 | TS-INT-27 |
| FR-FEP | FR-FEP-01, FR-FEP-02, FR-FEP-03, FR-FEP-04, FR-FEP-05, FR-FEP-06, FR-FEP-07, FR-FEP-08, FR-FEP-09, FR-FEP-10, FR-FEP-11, FR-FEP-12 | TS-INT-01, TS-INT-02, TS-INT-03, TS-INT-04, TS-INT-05, TS-INT-06, TS-INT-07, TS-INT-08, TS-INT-11, TS-INT-13, TS-INT-21 |
| FR-HST | FR-HST-02, FR-HST-03, FR-HST-04, FR-HST-06, FR-HST-07, FR-HST-08, FR-HST-09, FR-HST-11, FR-HST-12 | TS-INT-14, TS-INT-21, TS-INT-22, TS-INT-23, TS-INT-24, TS-INT-27 |
| FR-IR | FR-IR-08 | TS-INT-27 |
| FR-KIX | FR-KIX-01 | TS-INT-18 |
| FR-LDG | FR-LDG-02 | TS-INT-17 |
| FR-OCK | FR-OCK-01 | TS-INT-23 |
| FR-OPS | FR-OPS-01, FR-OPS-02, FR-OPS-03, FR-OPS-04, FR-OPS-05, FR-OPS-06, FR-OPS-07, FR-OPS-08 | TS-INT-10, TS-INT-11, TS-INT-15, TS-INT-16, TS-INT-18, TS-INT-19, TS-INT-20, TS-INT-22, TS-INT-23, TS-INT-25, TS-INT-26 |
| FR-OSH | FR-OSH-02 | TS-INT-23 |
| FR-RDR | FR-RDR-01, FR-RDR-08 | TS-INT-14, TS-INT-18 |
| FR-SES | FR-SES-04 | TS-INT-21 |
| FR-TPT | FR-TPT-01, FR-TPT-03 | TS-INT-16, TS-INT-23 |
| FR-YML | FR-YML-15 | TS-INT-07 |
| IF-BKD | IF-BKD-01, IF-BKD-02, IF-BKD-03, IF-BKD-04, IF-BKD-05, IF-BKD-06, IF-BKD-07, IF-BKD-08, IF-BKD-09, IF-BKD-10, IF-BKD-11, IF-BKD-12, IF-BKD-13, IF-BKD-14, IF-BKD-15, IF-BKD-16, IF-BKD-17, IF-BKD-18, IF-BKD-19, IF-BKD-20, IF-BKD-21, IF-BKD-22, IF-BKD-23, IF-BKD-24 | TS-INT-26 |
| IF-CLI | IF-CLI-01, IF-CLI-02, IF-CLI-03, IF-CLI-04, IF-CLI-05, IF-CLI-06, IF-CLI-07, IF-CLI-08, IF-CLI-09, IF-CLI-10, IF-CLI-11, IF-CLI-12, IF-CLI-13, IF-CLI-14, IF-CLI-15, IF-CLI-16, IF-CLI-17, IF-CLI-18, IF-CLI-19, IF-CLI-20, IF-CLI-21, IF-CLI-22, IF-CLI-23, IF-CLI-24, IF-CLI-25, IF-CLI-26, IF-CLI-27, IF-CLI-28, IF-CLI-29, IF-CLI-30, IF-CLI-31, IF-CLI-32, IF-CLI-33, IF-CLI-34, IF-CLI-35, IF-CLI-36, IF-CLI-37, IF-CLI-38, IF-CLI-39, IF-CLI-40, IF-CLI-41, IF-CLI-42, IF-CLI-43, IF-CLI-44, IF-CLI-45, IF-CLI-46, IF-CLI-47 | TS-INT-02, TS-INT-07, TS-INT-08, TS-INT-09, TS-INT-10, TS-INT-13, TS-INT-14, TS-INT-15, TS-INT-20, TS-INT-22, TS-INT-24, TS-INT-25 |
| IF-EXT | IF-EXT-01, IF-EXT-02, IF-EXT-03, IF-EXT-04, IF-EXT-05, IF-EXT-06, IF-EXT-07, IF-EXT-08, IF-EXT-09, IF-EXT-10, IF-EXT-11, IF-EXT-12, IF-EXT-13 | TS-INT-19, TS-INT-25 |
| IF-FEP | IF-FEP-01, IF-FEP-02, IF-FEP-03, IF-FEP-04, IF-FEP-05, IF-FEP-06, IF-FEP-07, IF-FEP-08, IF-FEP-09, IF-FEP-10, IF-FEP-11, IF-FEP-12, IF-FEP-13, IF-FEP-14, IF-FEP-15, IF-FEP-16, IF-FEP-17, IF-FEP-18, IF-FEP-19, IF-FEP-20, IF-FEP-21, IF-FEP-22, IF-FEP-23, IF-FEP-24, IF-FEP-25, IF-FEP-26, IF-FEP-27, IF-FEP-28, IF-FEP-29, IF-FEP-30, IF-FEP-31, IF-FEP-32, IF-FEP-33, IF-FEP-34, IF-FEP-35 | TS-INT-01, TS-INT-02, TS-INT-03, TS-INT-04, TS-INT-05, TS-INT-06, TS-INT-07, TS-INT-08, TS-INT-14, TS-INT-20 |
| IF-HOST | IF-HOST-01, IF-HOST-02, IF-HOST-03, IF-HOST-04, IF-HOST-05, IF-HOST-06, IF-HOST-07, IF-HOST-08, IF-HOST-09, IF-HOST-10, IF-HOST-11, IF-HOST-12, IF-HOST-13, IF-HOST-14, IF-HOST-15, IF-HOST-16, IF-HOST-17, IF-HOST-18, IF-HOST-19, IF-HOST-20, IF-HOST-21, IF-HOST-22, IF-HOST-23, IF-HOST-24, IF-HOST-25, IF-HOST-26, IF-HOST-27, IF-HOST-28, IF-HOST-29, IF-HOST-30, IF-HOST-31, IF-HOST-32, IF-HOST-33, IF-HOST-34, IF-HOST-35, IF-HOST-36, IF-HOST-37, IF-HOST-38, IF-HOST-39, IF-HOST-40, IF-HOST-41, IF-HOST-42, IF-HOST-43, IF-HOST-44, IF-HOST-45, IF-HOST-46, IF-HOST-47, IF-HOST-48, IF-HOST-49, IF-HOST-50, IF-HOST-51, IF-HOST-52, IF-HOST-53, IF-HOST-54, IF-HOST-55 | TS-INT-06, TS-INT-13, TS-INT-14, TS-INT-15, TS-INT-20, TS-INT-21, TS-INT-22, TS-INT-23, TS-INT-24 |
| IF-IPC | IF-IPC-01, IF-IPC-02, IF-IPC-03, IF-IPC-04, IF-IPC-05, IF-IPC-06, IF-IPC-07, IF-IPC-08, IF-IPC-09, IF-IPC-10, IF-IPC-11, IF-IPC-12, IF-IPC-13, IF-IPC-14, IF-IPC-15, IF-IPC-16, IF-IPC-17, IF-IPC-18, IF-IPC-19, IF-IPC-20, IF-IPC-21, IF-IPC-22, IF-IPC-23, IF-IPC-24, IF-IPC-25, IF-IPC-26, IF-IPC-27 | TS-INT-08, TS-INT-09, TS-INT-10, TS-INT-11, TS-INT-12, TS-INT-15, TS-INT-19, TS-INT-20, TS-INT-21 |
| IF-LIB | IF-LIB-01, IF-LIB-02, IF-LIB-03, IF-LIB-04, IF-LIB-05, IF-LIB-06, IF-LIB-07, IF-LIB-08, IF-LIB-09, IF-LIB-10, IF-LIB-11, IF-LIB-12, IF-LIB-13, IF-LIB-14 | TS-INT-12, TS-INT-19 |
| IF-MCP | IF-MCP-01, IF-MCP-02, IF-MCP-03, IF-MCP-04, IF-MCP-05, IF-MCP-06, IF-MCP-07, IF-MCP-08, IF-MCP-09, IF-MCP-10, IF-MCP-11, IF-MCP-12, IF-MCP-13, IF-MCP-14, IF-MCP-15, IF-MCP-16, IF-MCP-17, IF-MCP-18, IF-MCP-19, IF-MCP-20, IF-MCP-21, IF-MCP-22, IF-MCP-23, IF-MCP-24, IF-MCP-25, IF-MCP-26, IF-MCP-27, IF-MCP-28 | TS-INT-14, TS-INT-16, TS-INT-17, TS-INT-18 |
| IF-PRX | IF-PRX-01, IF-PRX-02, IF-PRX-03, IF-PRX-04, IF-PRX-05, IF-PRX-06, IF-PRX-07, IF-PRX-08, IF-PRX-09, IF-PRX-10, IF-PRX-11, IF-PRX-12, IF-PRX-13, IF-PRX-14, IF-PRX-15, IF-PRX-16, IF-PRX-17, IF-PRX-18, IF-PRX-19, IF-PRX-20, IF-PRX-21, IF-PRX-22 | TS-INT-10, TS-INT-27 |
| IR | IR-15, IR-36, IR-37, IR-38 | TS-INT-02, TS-INT-05, TS-INT-06 |
| NFR-AVL | NFR-AVL-01, NFR-AVL-02 | TS-INT-10, TS-INT-21, TS-INT-24 |
| NFR-DC | NFR-DC-03, NFR-DC-06 | TS-INT-09, TS-INT-20 |
| NFR-PERF | NFR-PERF-03 | TS-INT-21 |
| NFR-PORT | NFR-PORT-01 | TS-INT-09, TS-INT-13, TS-INT-20 |
| NFR-SEC | NFR-SEC-04, NFR-SEC-06, NFR-SEC-07, NFR-SEC-08, NFR-SEC-09 | TS-INT-09, TS-INT-13, TS-INT-15, TS-INT-19, TS-INT-21, TS-INT-25, TS-INT-26, TS-INT-27, TS-INT-28 |
| Other references | AC-ISH-1, G0-02, VT-CNF-02, AC-ISH-3, GLO 4.1.3, GLO 4.3, G0-04, G0-08, VT-CNF-09, G0-10, VT-CNF-10, G0-11, G0-13, GLO 4.3.21, ADR-023 | TS-INT-09, TS-INT-15, TS-INT-16, TS-INT-17, TS-INT-18, TS-INT-19, TS-INT-20, TS-INT-21, TS-INT-22, TS-INT-25, TS-INT-27 |
| PLG (error codes) | PLG-3104, PLG-3107, PLG-6007, PLG-6009, PLG-6014, PLG-7002, PLG-7005, PLG-8002, PLG-8101, PLG-8102, PLG-8103, PLG-8104, PLG-8201, PLG-8301, PLG-8302, PLG-8408, PLG-9001, PLG-9002, PLG-9003, PLG-9004, PLG-9005, PLG-9006, PLG-9008, PLG-9010, PLG-9011, PLG-9013, PLG-9014, PLG-9021, PLG-9025, PLG-9026, PLG-9027, PLG-9028, PLG-9031, PLG-9037, PLG-9039, PLG-9040, PLG-9041, PLG-9042, PLG-9044, PLG-9045, PLG-9046, PLG-9052, PLG-9057, PLG-9059 | TS-INT-01, TS-INT-02, TS-INT-03, TS-INT-04, TS-INT-05, TS-INT-06, TS-INT-07, TS-INT-13, TS-INT-14, TS-INT-15, TS-INT-17, TS-INT-18, TS-INT-19, TS-INT-21, TS-INT-24, TS-INT-25, TS-INT-26, TS-INT-27 |
| RS-CONNECTOR | RS-CONNECTOR-50 | TS-INT-27 |
| RS-EXTENSION | RS-EXTENSION-01, RS-EXTENSION-02, RS-EXTENSION-04, RS-EXTENSION-05, RS-EXTENSION-10, RS-EXTENSION-11, RS-EXTENSION-12, RS-EXTENSION-13 | TS-INT-25 |
| RS-PARAM | RS-PARAM-03, RS-PARAM-04 | TS-INT-20 |
| RS-WATCH | RS-WATCH-16 | TS-INT-28 |
| RT-DEC | RT-DEC-11, RT-DEC-12, RT-DEC-14, RT-DEC-20 | TS-INT-20, TS-INT-25 |
| RT-LDG | RT-LDG-40 | TS-INT-18 |
| RT-REC | RT-REC-02, RT-REC-07, RT-REC-14 | TS-INT-21, TS-INT-26, TS-INT-28 |
| RT-SES | RT-SES-20, RT-SES-22, RT-SES-23 | TS-INT-21 |
| RT-TRL | RT-TRL-12 | TS-INT-21, TS-INT-22 |
| ADR (reconciliation decisions) | ADR-049, ADR-051, ADR-054, ADR-055, ADR-056, ADR-057, ADR-058, ADR-062, ADR-065, ADR-067, ADR-068, ADR-069, ADR-070, ADR-071, ADR-072, ADR-073, ADR-074, ADR-075, ADR-076, ADR-083 | TS-INT-09, TS-INT-11, TS-INT-13, TS-INT-14, TS-INT-15, TS-INT-18, TS-INT-20, TS-INT-21, TS-INT-22, TS-INT-23, TS-INT-24, TS-INT-25, TS-INT-27, TS-INT-28, TS-INT-29 |
| Reconciled interface decisions (new cases) | PLG-9023, PLG-9040, PLG-9045, IF-FEP-13 | TS-INT-29 |
