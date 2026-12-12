# Test Scenarios: Host Integration, Headless Mode, Security, and Gates (HST)

This part defines the test scenarios of the feature set HST: the Claude Code hook path, the Codex App Server client, the launcher and shim, unmanaged-session detection, plan and apply per host, the capability manifest, `doctor` and the probe, the security requirements, the availability requirements, the assumptions AS-1 to AS-6, and the closure rule with its gates (G0-01 to G0-08 and the closure record). It follows the conventions of `Test-Scenarios.md` (Sections 1 to 6).

Requirement families covered: `FR-HST-03` to `FR-HST-12`, `EI-10`, `EI-11`, `EI-20`, `EI-21`, `EI-23`, `EI-24`, `NFR-SEC-01` to `NFR-SEC-10`, `NFR-AVL-01` to `NFR-AVL-03`, `AS-1` to `AS-6`, constraints `CON-2`, `CON-4` to `CON-8`, the closure rule and plans of Appendix B, `IF-HOST-*`, the host-related `IF-IPC-*`, `IF-CLI-*`, `RS-*`, `RT-SES-20` to `RT-SES-23`, and `CHK-7001` to `CHK-7013` with the error codes `PLG-7001` to `PLG-7010` and `PLG-9001` to `PLG-9021` that this area raises.

Annexes used: the interface annex (host integration, daemon IPC, CLI, MCP), the IR and resource annex (checks of stage 7, error codes), the runtime annex (session start and attach), the component annexes (mechanism columns of the fence and the policy, Trail, Credential Broker, Egress Proxy), and the verification annex (fake hosts, fixtures, fault injection, probe design, G0 spikes). The cases are in `Implement/docs/development/testing/cases/TC-HST.md`. Cases tagged `GATE G0-nn` can pass only after that gate has passed; cases marked `H` need a real host (ENV-3 or ENV-4).

### TS-HST-01 Hook command contract: input, output, order, and parity

| Field | Value |
| --- | --- |
| ID | TS-HST-01 |
| Title | Hook command contract: input, output, order, and parity |
| Objective | Show that `plugness hook claude <event>` turns host JSON on standard input into a host-format decision on standard output, in the fixed processing order, with the Trail record stored before any allow is returned. |
| Feature set and components | HST; hook binary, POL, TRL, DEC, fake-claude |
| Trace | FR-HST-03, EI-10, IF-HOST-01, IF-HOST-14, IF-CLI-42, FR-TRL-02, DR-TRL-03, B8, IF-HOST-08, CON-8, PLG-9015, PLG-9007, NFR-SEC-04, B5, FR-HST-06, NFR-AVL-01, IF-HOST-03, IF-HOST-07, ADR-007, PLG-9011, FR-DEC-06, DR-TRL-07, PLG-9005, FR-HST-09, IF-HOST-04, IF-HOST-05, FR-FEP-10, B13, IF-HOST-10, FR-DEC-08, CON-7 |
| Test conditions | TCOND-HST-01 allow and deny paths produce the host output form<br>TCOND-HST-02 default is deny<br>TCOND-HST-03 malformed, oversized, unknown, and incomplete input is denied<br>TCOND-HST-04 Trail write precedes the returned decision<br>TCOND-HST-05 a hook call has no side effect other than Trail writes and is independent<br>TCOND-HST-06 same decision in hook, CLI, library, and daemon modes |
| Coverage items | Partitions: allow, rule deny, no-rule deny; input partitions valid, invalid JSON, missing field, unknown event, host `codex`; boundary hook.max_input 8388608 and 8388609 bytes; failure points: Trail append error, kill after record; parity vector set |
| Technique | Requirements-based testing; equivalence partitioning; boundary value analysis; error guessing; metamorphic testing (call order swapped) |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration (fake-claude hook-caller); system for the parity case; mode HL/CC |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project fixture `code-worker` compiled to snapshot S1 and applied for host claude; Domain `default`; Policy rule `allow-git` (allow Bash argv `git status`), rule `no-rm` (deny Bash argv `rm -rf **`, reason text `no recursive delete`); no rule for `curl`; payload field and event names come from `fixtures/fake-hosts/claude/payload-map.yaml` |
| Scenario flow | Send crafted PreToolUse payloads to the hook through fake-claude; read standard output, exit code, and the Trail; then inject Trail faults and compare the decisions with the library and the daemon. |
| Pass criteria | Every output is in the fake host's format; every deny carries a PLG code and the reason; no allow is ever returned without a stored Trail record; the decisions of the four modes are equal for the whole vector set. |
| Gate | GATE G0-01 for the host output form (the cases run on the fake with the payload map; the real-host check is in scenario HST-17) |
| Cases | TC-HST-001 to TC-HST-006 |

### TS-HST-02 Hook timeout and watchdog

| Field | Value |
| --- | --- |
| ID | TS-HST-02 |
| Title | Hook timeout and watchdog |
| Objective | Show that a hook call has a total budget of `hooks.timeout` (default 2 s), that a watchdog inside the hook denies at the budget, and that the host-side timeout is larger. |
| Feature set and components | HST; hook binary |
| Trace | FR-HST-06, IF-HOST-06, IF-HOST-07, RS-PROJECT-47, PLG-9001, ADR-007, B5, NFR-AVL-01, IF-HOST-11, RS-PROJECT-51, CHK-7006, PLG-7006 |
| Test conditions | TCOND-HST-07 just below the budget the decision is returned<br>TCOND-HST-08 beyond the budget the watchdog denies with PLG-9001<br>TCOND-HST-09 generated host timeout exceeds hooks.timeout<br>TCOND-HST-10 hooks.timeout limit from the manifest |
| Coverage items | Boundary hooks.timeout 2 s: decision delay 1999 ms and 2001 ms; 5000 ms; manifest limit boundary 10 s and 11 s; host timeout key value |
| Technique | Boundary value analysis; requirements-based testing |
| Quality characteristic | Reliability; security |
| Level and mode | Integration; mode HL/CC |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`, `Project.spec.hooks.timeout` default `2s`; test build with failpoint delay; session attached |
| Scenario flow | Delay the decision stage by chosen values and measure the elapsed time and the output; read the host timeout generated by apply; set hooks.timeout beyond the manifest limit. |
| Pass criteria | A delay below the budget gives the normal decision; a delay beyond it gives a denial with PLG-9001 at about 2 s; the host timeout is larger than the budget; a budget above the manifest limit is a plan error. |
| Gate | GATE G0-01 (plan B watchdog) |
| Cases | TC-HST-007 to TC-HST-009 |

### TS-HST-03 Fail-closed on snapshot and Live Config faults

| Field | Value |
| --- | --- |
| ID | TS-HST-03 |
| Title | Fail-closed on snapshot and Live Config faults |
| Objective | Show that a missing, invalid, or stale snapshot, and a corrupt or unreadable Live Config, deny every security event, and that hooks never compile configuration. |
| Feature set and components | HST; hook binary, RDR snapshot reader, LIV |
| Trace | FR-HST-06, IR-35, IF-HOST-07, PLG-9002, ADR-007, B5, B11, FR-FEP-11, ADR-012, IR-38, IF-HOST-03, PLG-9003, FR-FEP-10, PLG-9004, FR-LIV-05 |
| Test conditions | TCOND-HST-11 snapshot missing denies every call<br>TCOND-HST-12 invalid snapshot denies<br>TCOND-HST-13 stale snapshot denies and asks for apply<br>TCOND-HST-14 fresh snapshot is not hashed<br>TCOND-HST-15 Live Config corrupt or unreadable denies<br>TCOND-HST-16 no frontend is started |
| Coverage items | Partitions: missing, hash mismatch, size change, mtime change, unchanged, pack input; Live corrupt, Live read failure after retries; PLG-9002, PLG-9003, PLG-9004 |
| Technique | Equivalence partitioning; error guessing; decision table testing (fault x outcome) |
| Quality characteristic | Security; reliability |
| Level and mode | Integration; mode HL/CC |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` with sources `plugness.yaml` (size 1204 bytes) and `blueprints/worker.yaml`; snapshot S1 active; sidecar `inputs` holds size and mtimeMs; session `cs-01` attached; allow rule for `git status` |
| Scenario flow | Damage one input at a time, run the hook with `Bash git status`, and read the denial and the process list. |
| Pass criteria | Each fault gives deny with the stated PLG code; unchanged files give allow; no frontend process starts. |
| Gate | none |
| Cases | TC-HST-010 to TC-HST-012 |

### TS-HST-04 Fail-closed on daemon path, core path, domain, and observation events

| Field | Value |
| --- | --- |
| ID | TS-HST-04 |
| Title | Fail-closed on daemon path, core path, domain, and observation events |
| Objective | Show the rest of the fail-closed table and the observation-event rule: daemon unreachable with direct call, panic, undetermined Domain, and the effect of `hooks.observe_fail_open`. |
| Feature set and components | HST; hook binary, daemon, DOM, TRL |
| Trace | FR-HST-06, NFR-AVL-01, NFR-AVL-02, IF-HOST-03, IF-HOST-07, IF-HOST-08, PLG-9001, ADR-007, B5, PLG-9011, PLG-9021, FR-HST-03, RS-PROJECT-48, IF-HOST-15, B11 |
| Test conditions | TCOND-HST-17 daemon down but core works gives the normal decision<br>TCOND-HST-18 both paths fail gives PLG-9001<br>TCOND-HST-19 internal error denies<br>TCOND-HST-20 undetermined Domain denies every call<br>TCOND-HST-21 observation failure with fail-open false and true |
| Coverage items | Decision table: daemon {up, down} x core call {ok, fail}; observe_fail_open {false, true} x event {security, observation} x Trail {writable, not writable}; PLG-9001, PLG-9011, PLG-9021 |
| Technique | Decision table testing; requirements-based testing; error guessing |
| Quality characteristic | Reliability; security |
| Level and mode | Integration; mode HL/CC |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; session `cs-01` attached; daemon endpoint under `PLUGNESS_HOME` |
| Scenario flow | Stop the daemon, break the core, and fail the observation path in turn; compare with the table. |
| Pass criteria | Each row of the fail-closed table of the hook contract is met exactly. |
| Gate | none |
| Cases | TC-HST-013 to TC-HST-015 |

### TS-HST-05 Claude event mapping against the fake Claude caller

| Field | Value |
| --- | --- |
| ID | TS-HST-05 |
| Title | Claude event mapping against the fake Claude caller |
| Objective | Show that each Claude host event triggers the stated Plugness handling in the stated order: session start, UserPromptSubmit, PreToolUse, PostToolUse, Stop with retry limit, and compaction. |
| Feature set and components | HST; FPR, DOM, BRF, WKC, ISH, CTL, TRL, TPT, FNC, POL, WEB, DSP, OSH, BUD, OCK, LDG |
| Trace | FR-HST-03, IF-HOST-12, EI-10, FR-FPR-01, FR-WKC-01, IF-HOST-13, FR-CTL-02, FR-ISH-01, NFR-SEC-02, B2, IF-HOST-14, FR-TRL-02, PLG-9009, PLG-9016, PLG-9017, PLG-9015, PLG-9018, PLG-9019, B8, IF-HOST-15, FR-BUD-03, DR-CRB-05, IF-HOST-16, FR-OCK-01, FR-HST-06, B9, IF-HOST-17, B7 |
| Test conditions | TCOND-HST-22 session start records Fingerprint, fixes Domain, injects Brief and directive<br>TCOND-HST-23 prompt check and Steering injection<br>TCOND-HST-24 PreToolUse order with Trail first<br>TCOND-HST-25 PostToolUse result checks<br>TCOND-HST-26 Stop retries and limit<br>TCOND-HST-27 compaction re-injection |
| Coverage items | One case per host event; PreToolUse stages Domain, Tool Port, Fence, Policy, Web Gate, delegation each with a deny reason; Stop: pass, fail with retries left, fail at limit, error; compaction revision |
| Technique | Scenario testing; combinatorial testing (each-choice over PreToolUse stages); state transition testing (Stop retry counter); requirements-based testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration with fake-claude; mode HL/CC |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` with Shield `shield-basic`, Blueprint `worker` (tools Read, Edit, Bash; web off; no delegation), Check `unit` with command `exit 1` and `retries` at the catalog default 2 (RS-PARAM-40), fake-claude script format `fake-claude-script/1` |
| Scenario flow | Run one fake-claude script step per event and check the output, the Trail records and their order, the context transcript `context.txt`, and the Ledger. |
| Pass criteria | Each event produces its handling in order; each denial names its reason code; the Stop retry limit ends in failed; the directive block appears once per revision. |
| Gate | GATE G0-02 (session start and compaction event names) |
| Cases | TC-HST-016 to TC-HST-021 |

### TS-HST-06 Session attach, unmanaged sessions, and enforcement at attach

| Field | Value |
| --- | --- |
| ID | TS-HST-06 |
| Title | Session attach, unmanaged sessions, and enforcement at attach |
| Objective | Show that the first hook call of a host-started session attaches it, that the attach is idempotent, that a session without an attach record is denied, and that sessions run outside the launcher are listed as unmanaged and never described as prevented. |
| Feature set and components | HST; SES, FPR, LDG, doctor |
| Trace | FR-SES-04, FR-HST-12, IF-HOST-09, RT-SES-20, RT-SES-21, RT-FPR-02, RT-FPR-04, FR-FPR-01, B4, RT-SES-22, IF-HOST-05, IF-HOST-07, RT-SES-23, PLG-9002, PLG-9010, B5, FR-HST-10, CHK-7002, PLG-9008, PLG-7002, IF-HOST-45, DR-TRL-09, ADR-029, B.1 |
| Test conditions | TCOND-HST-28 first call attaches with origin host<br>TCOND-HST-29 parallel first calls give one task<br>TCOND-HST-30 attach failure denies and later calls are not attached<br>TCOND-HST-31 level below required denies every call<br>TCOND-HST-32 unmanaged Codex session detected, not prevented |
| Coverage items | State: no attach, attached; attach success, attach failure; level at or above required, below required; 8 parallel callers; unmanaged vs managed Codex session |
| Technique | State transition testing; requirements-based testing; equivalence partitioning |
| Quality characteristic | Security; reliability |
| Level and mode | Integration/system; modes HL/CC and HL/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; fake-claude and fake-codex; Blueprint requires policy L1 unless stated |
| Scenario flow | Send first hook calls and parallel calls; break the snapshot; raise the required level; place a Codex session file without attach record and run `doctor`. |
| Pass criteria | Task and Fingerprint have the stated fields; denials carry PLG-9010 or PLG-9008; `doctor` lists the unmanaged session labeled as detection. |
| Gate | GATE G0-06 for the Codex session file location (adapter input) |
| Cases | TC-HST-022 to TC-HST-026 |

### TS-HST-07 Codex App Server client: protocol, state, version, and errors

| Field | Value |
| --- | --- |
| ID | TS-HST-07 |
| Title | Codex App Server client: protocol, state, version, and errors |
| Objective | Show that the Codex client speaks the stdio JSONL subset correctly and keeps Thread, Turn, and Item state as required. |
| Feature set and components | HST; Codex client, fake-codex, FPR, BUD |
| Trace | EI-11, FR-HST-04, IF-HOST-24, IF-HOST-25, IF-HOST-26, B13, IF-HOST-27, B11, FR-TPT-03, IF-HOST-28, IF-HOST-29, CON-5, FR-HST-11, FR-FPR-01, IF-HOST-35, IF-HOST-36, IF-HOST-37, FR-BUD-03 |
| Test conditions | TCOND-HST-33 stdio only and initialize order<br>TCOND-HST-34 message classification<br>TCOND-HST-35 final item is authoritative<br>TCOND-HST-36 thread and turn calls and config directory<br>TCOND-HST-37 version, errors, usage |
| Coverage items | Messages: request, response, notification; turn end statuses completed, interrupted, failed; delta before and after completed; 7 error categories; version below, in, above range; usage present and absent |
| Technique | Requirements-based testing; equivalence partitioning; state transition testing; error guessing |
| Quality characteristic | Compatibility; functional suitability |
| Level and mode | Integration with fake-codex; modes LC/CX and HL/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` for host codex; fake-codex with schema file `schema-subset.json`; fake home with canary `$HOME/.codex/config.toml` containing `approval_policy = "never"` |
| Scenario flow | Connect the client to the fake and replay scripted exchanges, reading the messages the fake recorded. |
| Pass criteria | The recorded client messages equal the reference forms; stored state equals the authoritative items; out-of-range version exits 5. |
| Gate | GATE G0-06 for the start command and config directory; GATE G0-05 for method names |
| Cases | TC-HST-027 to TC-HST-030 |

### TS-HST-08 Codex approvals, turn checks, and stop

| Field | Value |
| --- | --- |
| ID | TS-HST-08 |
| Title | Codex approvals, turn checks, and stop |
| Objective | Show that the Codex client answers approval requests with the decision pipeline, records after execution, checks input before each turn and output after it, and stops with turn/interrupt. |
| Feature set and components | HST; Codex client, POL, ATT, OSH, ISH, OCK, CTL, TRL, EGR |
| Trace | FR-HST-04, IF-HOST-18, IF-HOST-20, FR-TRL-02, DR-TRL-05, B8, B5, DR-CTL-08, PLG-9014, B1, IF-HOST-31, DR-EGR-04, IF-HOST-19, FR-OSH-02, B.3, DR-TRL-07, PLG-9005, IF-HOST-21, IF-HOST-22, IF-HOST-33, FR-OCK-01, FR-ISH-01, B9, FR-CTL-02, IF-HOST-23, IF-HOST-32, IF-HOST-34, PLG-9012 |
| Test conditions | TCOND-HST-38 allow, deny, ask answers<br>TCOND-HST-39 only one-time acceptance and network approval as network decision<br>TCOND-HST-40 file-change approval by path and Output Shield<br>TCOND-HST-41 record failure stops the session<br>TCOND-HST-42 input check before turn start<br>TCOND-HST-43 Output Check at turn completion<br>TCOND-HST-44 stop with interrupt |
| Coverage items | Decision values allow, deny, ask (approve, expire); session-scope option offered; allowed and forbidden paths; record failure; Output Check pass, fail with retry, error; stop states stopping and interrupted, dropped connection, never completes |
| Technique | Requirements-based testing; decision table testing; state transition testing; error guessing |
| Quality characteristic | Security; reliability |
| Level and mode | Integration with fake-codex; modes LC/CX and HL/CX (launcher) |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker` for host codex; fake-codex variant `approval`; Policy allow `git status`, deny `rm -rf **`, ask `git push`; allowed change paths `src/**`; Check `unit` with `retries` at the catalog default 2 (RS-PARAM-40) |
| Scenario flow | Script agent actions through the fake approval path and inspect the client answers, the Trail order, and the side effects in the workcell. |
| Pass criteria | Every answer carries the request id, is one-time, and follows the decision; a refused action leaves no side effect; stop shows `stopping` until confirmed. |
| Gate | GATE G0-05 |
| Cases | TC-HST-031 to TC-HST-037 |

### TS-HST-09 Launcher and shim

| Field | Value |
| --- | --- |
| ID | TS-HST-09 |
| Title | Launcher and shim |
| Objective | Show that `apply` generates a launcher whose sessions have the same guarantees as `plugness run`, that the shim never starts the host unwrapped, and that it rejects overrides. |
| Feature set and components | HST; launcher shim, shell-env, SES, FPR |
| Trace | FR-HST-11, IF-HOST-38, IF-CLI-44, IF-HOST-39, AS-5, EI-11, CON-2, FR-HST-05, IF-HOST-40, IF-HOST-41, FR-SES-01, B13, NFR-AVL-01, IF-HOST-42, ADR-007, PLG-7002, PLG-9002, B5, IF-HOST-43, IF-HOST-44 |
| Test conditions | TCOND-HST-45 shim generated and put first on PATH<br>TCOND-HST-46 real executable found without loop<br>TCOND-HST-47 same decisions and Trail as plugness run<br>TCOND-HST-48 refusal conditions<br>TCOND-HST-49 override arguments rejected<br>TCOND-HST-50 exit code mapping |
| Coverage items | Shells sh, powershell, cmd; refusal causes: level below required, host out of range, snapshot invalid; overrides sandbox, approval policy, config directory, model outside Class; exit codes 0, 6, 7 |
| Technique | Requirements-based testing; equivalence partitioning; metamorphic testing (shim vs run) |
| Quality characteristic | Security; compatibility |
| Level and mode | System; modes HL/CX and HL/CC |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `plugness apply --host codex --yes` and `--host claude --yes` run on fixture `code-worker`; real host replaced by fake-codex and fake-claude on `PATH`; manifest lists controlled options |
| Scenario flow | Print the shell environment, start the host through the shim and through `plugness run`, compare, then break the guarantees and watch that the host does not start. |
| Pass criteria | Shim sessions equal `plugness run` sessions; no refusal case starts the host; exit codes follow the mapping. |
| Gate | GATE G0-01 (Claude launcher via plan C) and GATE G0-06 (Codex config directory) |
| Cases | TC-HST-038 to TC-HST-042 |

### TS-HST-10 Plan, apply, backup, drift, and the instruction block per host

| Field | Value |
| --- | --- |
| ID | TS-HST-10 |
| Title | Plan, apply, backup, drift, and the instruction block per host |
| Objective | Show that `plan` has no side effect, that `apply` writes only managed parts of the host files with backup, confirmation, hash record, and idempotence, and that `drift` and the instruction block follow their contracts. |
| Feature set and components | HST; plan, apply, drift, host file generators |
| Trace | FR-HST-01, FR-HST-05, IF-CLI-15, CHK-7011, CHK-7012, CHK-7013, PLG-7010, FR-HST-02, EI-10, EI-11, IF-CLI-16, IF-HOST-48, IF-HOST-53, IF-HOST-54, IF-CLI-08, IF-HOST-46, CON-5, NFR-SEC-06, IF-HOST-47, IF-HOST-50, B6, B13, FR-OPS-08, IF-HOST-49, IF-HOST-52, GLO 4.2.20, IF-HOST-51, CHK-7009, PLG-7009, IF-CLI-17, IF-HOST-55, GLO 4.2.19 |
| Test conditions | TCOND-HST-51 plan has no side effect and prints the required output<br>TCOND-HST-52 mechanism named per control, model-only control not counted<br>TCOND-HST-53 apply writes managed parts only, with backup and record<br>TCOND-HST-54 idempotence<br>TCOND-HST-55 confirmation rules<br>TCOND-HST-56 marker rules and block content<br>TCOND-HST-57 drift states<br>TCOND-HST-58 partial failure |
| Coverage items | Hosts claude and codex; file kinds json_entries, block, whole; drift states ok, modified, missing, stale_snapshot; marker partitions; second-run idempotence; confirmation: tty, no tty with and without --yes, --dry-run |
| Technique | Requirements-based testing; equivalence partitioning; state transition testing (drift states); error guessing (partial failure) |
| Quality characteristic | Functional suitability; portability |
| Level and mode | Integration; modes all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; project root with user files `CLAUDE.md` (user text before and after), `.claude/settings.json` (a user hook `echo user` and a user permission entry), `.mcp.json` with a user server `docs`, `AGENTS.md`; fake home with canaries in `~/.claude` and `~/.codex` |
| Scenario flow | Run plan and apply for each host, read generated files, backups, and applied.json, repeat apply, edit files, and run drift. |
| Pass criteria | All files, hashes, and states are as stated; nothing outside the project root changed. |
| Gate | GATE G0-01 and GATE G0-11 for settings and server key names (taken from the manifest) |
| Cases | TC-HST-043 to TC-HST-050 |

### TS-HST-11 Capability manifest and plan checks (PLG-7xxx)

| Field | Value |
| --- | --- |
| ID | TS-HST-11 |
| Title | Capability manifest and plan checks (PLG-7xxx) |
| Objective | Show that host capability is bundled versioned data and that the plan checks of stage 7 report each PLG-7xxx code on both sides of its condition. |
| Feature set and components | HST; capability manifest, plan stage 7 |
| Trace | FR-HST-08, IF-HOST-02, CHK-7005, PLG-7005, CHK-7001, CHK-7003, PLG-7001, PLG-7003, FR-HST-10, CHK-7004, PLG-7004, CHK-7007, CHK-7008, PLG-7007, PLG-7008, FR-POL-06 |
| Test conditions | TCOND-HST-59 manifest data and absence<br>TCOND-HST-60 required above achievable<br>TCOND-HST-61 host version range<br>TCOND-HST-62 tool list and Codex argument-level proposal |
| Coverage items | PLG-7001, PLG-7003, PLG-7004, PLG-7005, PLG-7007, PLG-7008; version at range edges; required equal and above achievable |
| Technique | Boundary value analysis; equivalence partitioning; requirements-based testing |
| Quality characteristic | Compatibility; maintainability |
| Level and mode | Unit/integration; modes all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Test manifests under `hosts/`: `claude.yaml` (manifest_version `2026-10-01`, host range `>=2.0.0 <3.0.0`, hook timeout `10s`, tools `Read, Edit, Bash, WebFetch`), `codex.yaml` (range `>=0.1.0 <0.2.0`, fence ceiling L2) |
| Scenario flow | Run plan against fixture projects that cross each condition. |
| Pass criteria | Each diagnostic has the stated code, severity, and exit code. |
| Gate | GATE G0-01 to G0-08 for the manifest content (the tests use test manifests) |
| Cases | TC-HST-051 to TC-HST-054 |

### TS-HST-12 doctor, probe, and enforcement levels

| Field | Value |
| --- | --- |
| ID | TS-HST-12 |
| Title | doctor, probe, and enforcement levels |
| Objective | Show that `doctor` reports declared and measured levels separately, that `doctor --probe` tells the truth about each control without model calls, and that a failing control stops a Blueprint that needs it. |
| Feature set and components | HST; doctor, probe, FNC, POL, EGR, TPT, ISH, OSH, CRB, CTL, ATT |
| Trace | FR-HST-07, NFR-AVL-03, B.4, GLO 4.3.13, NFR-SEC-08, B4, FR-FNC-02, FR-EGR-02, FR-HST-10, FR-HST-04, CHK-7010, PLG-7010, B11, FR-RDR-06, CHK-7013, CHK-7002, PLG-7002, PLG-9008, FR-SES-02, IF-CLI-37, B5 |
| Test conditions | TCOND-HST-63 report layout and separate levels<br>TCOND-HST-64 probe positive per control<br>TCOND-HST-65 probe negative and no-approval variant<br>TCOND-HST-66 declared_only<br>TCOND-HST-67 start refusal<br>TCOND-HST-68 exit codes and repeatability |
| Coverage items | Probe states measured, failed, declared_only; controls of the probe table; Codex variants approval and no-approval; exit codes 0, 4, 5; five repeated runs |
| Technique | Requirements-based testing; equivalence partitioning; boundary value analysis (required vs measured level); metamorphic testing (repeat) |
| Quality characteristic | Reliability; security |
| Level and mode | Integration/system; modes all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; fake hosts; model request counter `model-requests.txt`; temporary Workcell root |
| Scenario flow | Run doctor with and without probe against healthy, broken, and undeclared controls. |
| Pass criteria | States and levels match the truth of the fake; no model request; exit codes as stated. |
| Gate | GATE G0-08 |
| Cases | TC-HST-055 to TC-HST-059 |

### TS-HST-13 Self-approval defense and operator authority

| Field | Value |
| --- | --- |
| ID | TS-HST-13 |
| Title | Self-approval defense and operator authority |
| Objective | Show that an agent cannot approve its own requests: operator operations are not agent tools, the starter deny rules are protected, the operator token and the session token are enforced, and the residual risk is displayed. |
| Feature set and components | HST; IPC, MCP, POL, FNC, doctor |
| Trace | NFR-SEC-01, NFR-SEC-07, EI-14, FR-ATT-03, B1, RS-PACK-07, RS-PARAM-29, RS-PROJECT-37, RS-POLICY-29, PLG-3107, PLG-9015, EI-24, IF-IPC-08, IF-IPC-09, IF-IPC-10, IF-IPC-12, ADR-026, IF-IPC-11, B10, DR-ATT-13, AS-6, B4 |
| Test conditions | TCOND-HST-69 no operator tools over MCP<br>TCOND-HST-70 starter deny rules<br>TCOND-HST-71 limits protection<br>TCOND-HST-72 operator token<br>TCOND-HST-73 agent session token<br>TCOND-HST-74 residual_risk mark |
| Coverage items | Operator sub-commands approve, deny, live, control, apply, serve, task accept; shell tools Bash, PowerShell, cmd; option forms; roles agent and operator; token missing, wrong, right; levels L1, L2, L3 |
| Technique | Requirements-based testing; equivalence partitioning; decision table testing (role x token); error guessing |
| Quality characteristic | Security |
| Level and mode | System; modes all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Pack `starter@1` applied; Blueprint with Bash allowed by an allow-all rule `allow-bash`; daemon running; operator token file under `$PLUGNESS_HOME` |
| Scenario flow | Try each self-approval path as an agent and check the denial, then check the doctor mark. |
| Pass criteria | No approval, Live change, control command, or task acceptance succeeds from an agent context; the mark is shown at L1 and L2. |
| Gate | none |
| Cases | TC-HST-060 to TC-HST-064 |

### TS-HST-14 Daemon transport: access, framing, and version

| Field | Value |
| --- | --- |
| ID | TS-HST-14 |
| Title | Daemon transport: access, framing, and version |
| Objective | Show that the daemon endpoint is reachable only by the current user, that framing and the version handshake are enforced, and that state files are private. |
| Feature set and components | HST; daemon IPC, state directory |
| Trace | EI-20, IF-IPC-01, IF-IPC-02, IF-IPC-03, NFR-SEC-06, CON-6, CON-2, EI-21, IF-IPC-04, IF-IPC-06, IF-IPC-07, IF-IPC-15, IF-IPC-09, CON-5 |
| Test conditions | TCOND-HST-75 endpoint access limited to the current user<br>TCOND-HST-76 hello first, timeout, version mismatch, line limit<br>TCOND-HST-77 state directory and temporary files private |
| Coverage items | Endpoint types Unix socket and named pipe; no TCP port; mode 0600/0700 and DACL; line 8 MiB and 9 MiB; hello timeout 5 s; protocol 1 and 2; codes -32010, -32011, -32600 |
| Technique | Boundary value analysis; equivalence partitioning; requirements-based testing |
| Quality characteristic | Security; compatibility |
| Level and mode | Integration; mode all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Daemon started with `PLUGNESS_HOME=/tmp/h` (Windows: pipe `\\.\pipe\plugness-<16 hex>`); a second OS user available in the harness |
| Scenario flow | Inspect the endpoint, send malformed and mismatched handshakes, and list the state files. |
| Pass criteria | No TCP port, no access for other users, handshake errors with their codes, owner-only files. |
| Gate | none |
| Cases | TC-HST-065 to TC-HST-067 |

### TS-HST-15 Content security: malicious input, secrets, tamper, SSRF, and egress of data

| Field | Value |
| --- | --- |
| ID | TS-HST-15 |
| Title | Content security: malicious input, secrets, tamper, SSRF, and egress of data |
| Objective | Show that hostile input is rejected or marked as data, that secrets are masked, that Trail tampering is detected, that private addresses are blocked, and that nothing leaves the machine unless enabled. |
| Feature set and components | HST; ISH, CRB, TRL, EGR proxy, Reader, frontends |
| Trace | NFR-SEC-03, CON-4, FR-HST-06, B2, NFR-SEC-02, FR-ISH-01, NFR-SEC-01, NFR-SEC-04, DR-CRB-05, DR-TRL-06, PLG-6005, B1, NFR-SEC-05, DR-TRL-01, DR-TRL-04, DR-TRL-12, B8, EI-23, DR-EGR-06, DR-EGR-04, IF-PRX-07, IF-PRX-12, NFR-SEC-09, NFR-SEC-10, CON-6, EI-15 |
| Test conditions | TCOND-HST-78 malicious configuration rejected<br>TCOND-HST-79 all four input sources checked<br>TCOND-HST-80 secrets masked in every record<br>TCOND-HST-81 Trail tamper detected<br>TCOND-HST-82 SSRF blocked<br>TCOND-HST-83 no data leaves the machine by default and no install download |
| Coverage items | Hostile YAML forms alias, tag, merge key, size bomb, path escape, remote import; input sources user, tool result, retrieval, other agent; secret forms plain, base64, URL-encoded; tamper update, truncation; blocked address ranges and rebinding; offline run |
| Technique | Error guessing; equivalence partitioning; boundary value analysis; metamorphic testing (offline run) |
| Quality characteristic | Security |
| Level and mode | System; modes all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; fake network fixtures on loopback (VT-ENV-22); sentinel secrets `TESTSECRET-<name>`; Egress proxy running for a session with allow list `api.example.com` |
| Scenario flow | Feed hostile inputs, secret values, and tampered data and check rejection, masking, detection, and the absence of outbound traffic. |
| Pass criteria | Every hostile input is rejected or wrapped; no secret value is stored; tampering is found at the first altered record; every blocked address gets 403; zero non-loopback connections in the default run. |
| Gate | none |
| Cases | TC-HST-068 to TC-HST-073 |

### TS-HST-16 Availability and assumption fallbacks

| Field | Value |
| --- | --- |
| ID | TS-HST-16 |
| Title | Availability and assumption fallbacks |
| Objective | Show that safety has priority over availability, that the core works without the daemon, that `doctor` checks readiness, and that the fallbacks of the assumptions hold. |
| Feature set and components | HST; core, daemon, doctor, Workcell |
| Trace | NFR-AVL-01, NFR-AVL-02, IF-IPC-19, FR-HST-06, ADR-007, B5, NFR-AVL-03, AS-3, AS-2, AS-5, FR-WCL-02 |
| Test conditions | TCOND-HST-84 headless failure stops agents<br>TCOND-HST-85 core without daemon<br>TCOND-HST-86 readiness checks and assumption fallbacks |
| Coverage items | Daemon up and down; Plugness failure in headless mode; network file system; git present and absent; PowerShell on Windows |
| Technique | Requirements-based testing; equivalence partitioning; error guessing |
| Quality characteristic | Reliability |
| Level and mode | System; modes all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `code-worker`; daemon controllable |
| Scenario flow | Break Plugness in headless mode, run without the daemon, and run doctor on unusual environments. |
| Pass criteria | Agents stop when Plugness fails; results without the daemon equal results with it; warnings and fallbacks appear as stated. |
| Gate | none |
| Cases | TC-HST-074 to TC-HST-075 |

### TS-HST-17 Gates: closure plans A, B, and C of the host checks

| Field | Value |
| --- | --- |
| ID | TS-HST-17 |
| Title | Gates: closure plans A, B, and C of the host checks |
| Objective | Show, for each host check that this feature set depends on, that the exit criterion is met under each closure plan, so that the requirement is met with the same guarantee whichever plan is adopted. |
| Feature set and components | HST; hook binary, launcher, Codex client, doctor probe |
| Trace | FR-HST-03, FR-HST-06, IF-HOST-01, IF-HOST-02, B.1, NFR-AVL-01, IF-HOST-06, IF-HOST-14, ADR-007, FR-HST-11, IF-HOST-40, FR-SES-04, FR-WKC-01, IF-HOST-12, IF-HOST-17, B7, IF-HOST-13, FR-OPS-08, FR-BUD-03, FR-BPT-03, FR-CLS-02, IF-HOST-15, FR-SVL-01, FR-DSP-01, B.3, FR-HST-04, FR-POL-06, IF-HOST-30, IF-HOST-19, CHK-7008, FR-TPT-03, FR-HST-05, IF-HOST-28, IF-CLI-44, IF-HOST-51, FR-FNC-02, FR-EGR-02, FR-HST-07, CHK-7002, PLG-7002, B5, IF-CLI-37, B11 |
| Test conditions | TCOND-HST-87 G0-01 hook I/O under plans A, B, C<br>TCOND-HST-88 G0-02 directive after start and compaction<br>TCOND-HST-89 G0-03 usage and local settings<br>TCOND-HST-90 G0-04 sub-agent restriction<br>TCOND-HST-91 G0-05 approvals<br>TCOND-HST-92 G0-06 config directory<br>TCOND-HST-93 G0-07 sandbox on Windows<br>TCOND-HST-94 G0-08 probe without model calls |
| Coverage items | Eight gates; one case per closure plan where plans differ (G0-04 plans B and C are the same mechanism); plan adoption recorded in the manifest |
| Technique | Scenario testing on a real host; requirements-based testing of the exit criterion |
| Quality characteristic | Compatibility; security |
| Level and mode | Acceptance (real host); modes HL/CC, HL/CX, LC/CC, LC/CX |
| Priority | P1 |
| Environment | ENV-3 (Claude), ENV-4 (Codex) |
| Preconditions | Real host installed and credentials present in the nightly job; throw-away project and fake home; `docs/g0-report.md` writable; the case for a plan runs only when the plan before it did not meet its exit criterion, or by forcing that plan in the test configuration |
| Scenario flow | Run the spike script of each plan against the real host and compare with the exit criterion; record the adopted plan. |
| Pass criteria | For the adopted plan the exit criterion holds; the plan is recorded with the facts in the manifest. |
| Gate | GATE G0-01 GATE G0-02 GATE G0-03 GATE G0-04 GATE G0-05 GATE G0-06 GATE G0-07 GATE G0-08 |
| Cases | TC-HST-076 to TC-HST-098 |

### TS-HST-18 Closure rule: no silent downgrade, gate record, and assumption failure

| Field | Value |
| --- | --- |
| ID | TS-HST-18 |
| Title | Closure rule: no silent downgrade, gate record, and assumption failure |
| Objective | Show that the closure rule holds: a gate result is recorded in the manifest, an all-plans failure raises a Change Request and never lowers a requirement, and the assumptions of the host checks have their stated fallbacks. |
| Feature set and components | HST; g0 report tool, capability manifest, plan |
| Trace | B.1, ADR-045, AS-1, AS-4, FR-HST-08, IF-HOST-02, FR-HST-10, FR-RDR-06, CHK-7010, PLG-7010 |
| Test conditions | TCOND-HST-95 gate record and manifest entry<br>TCOND-HST-96 all plans fail<br>TCOND-HST-97 assumption AS-1 and AS-4 fallbacks |
| Coverage items | Report sections 19; result values pass and fail_all_plans; change_request field; manifest verified_by; plan unmet when no mechanism |
| Technique | Requirements-based testing; error guessing |
| Quality characteristic | Maintainability; security |
| Level and mode | System (tool check); mode all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | `docs/g0-report.md` test copy with 19 sections; test manifests |
| Scenario flow | Run the report checker on valid and invalid reports and plan against a manifest that lacks the control. |
| Pass criteria | The checker accepts only valid headers; an unrecoverable gate has a Change Request and no lowered level; the plan shows the requirement as unmet. |
| Gate | none |
| Cases | TC-HST-099 to TC-HST-100 |

### TS-HST-19 Resolved decisions at the hook and plan boundary

| Field | Value |
| --- | --- |
| ID | TS-HST-19 |
| Title | Resolved decisions at the hook and plan boundary |
| Objective | Show that the Web Gate L1 hook denial uses the reason `not_in_allow_list`, that `config.plan` and `plan --json` return the same single object, and that an unparsable shell construct gives `no_rule` or `rule:<id>` with the construct named in the Trail. |
| Feature set and components | HST; Web Gate, plan, Policy parser, Trail |
| Trace | DR-WEB-07, DR-EGR-04, IF-PRX-09, FR-WEB-01, IF-CLI-15, CHK-7012, IF-IPC-19, FR-HST-01, DR-POL-04, RT-DEC-10, FR-POL-03, PLG-9018, ADR-049, ADR-066, ADR-069, B5 |
| Test conditions | TCOND-HST-101 Web Gate L1 reason<br>TCOND-HST-102 one plan object for CLI and daemon<br>TCOND-HST-103 unparsable construct reason |
| Coverage items | listed host, unlisted host, web off; `plan --json` against `config.plan`; reason `no_rule` and `rule:<id>` for `$(id)` |
| Technique | Equivalence partitioning; metamorphic testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; mode all |
| Priority | P1 (TC-HST-101, TC-HST-103), P2 (TC-HST-102) |
| Environment | ENV-1, ENV-2 |
| Preconditions | Scenario preconditions of TS-HST-01; daemon for TC-HST-102 |
| Scenario flow | Run a web call against a listed and an unlisted host; compare two plan outputs; decide a command with command substitution |
| Pass criteria | The reason strings are those of the decisions; both plan outputs hold the same members; no decision is `allow` for an unparsable construct |
| Gate | none |
| Cases | TC-HST-101 to TC-HST-103 |

## Coverage summary

| Requirement family | Scenarios |
| --- | --- |
| ADR | TS-HST-01, TS-HST-02, TS-HST-03, TS-HST-04, TS-HST-06, TS-HST-09, TS-HST-10, TS-HST-13, TS-HST-15, TS-HST-16, TS-HST-17, TS-HST-18, TS-HST-19 |
| AS | TS-HST-09, TS-HST-13, TS-HST-16, TS-HST-18 |
| CHK | TS-HST-02, TS-HST-06, TS-HST-10, TS-HST-11, TS-HST-12, TS-HST-17, TS-HST-18 |
| CON | TS-HST-01, TS-HST-07, TS-HST-09, TS-HST-10, TS-HST-14, TS-HST-15 |
| DR-ATT | TS-HST-13 |
| DR-CRB | TS-HST-05, TS-HST-15 |
| DR-CTL | TS-HST-08 |
| DR-EGR | TS-HST-08, TS-HST-15, TS-HST-19 |
| DR-POL | TS-HST-19 |
| DR-WEB | TS-HST-19 |
| DR-TRL | TS-HST-01, TS-HST-06, TS-HST-08, TS-HST-15 |
| EI | TS-HST-01, TS-HST-05, TS-HST-07, TS-HST-09, TS-HST-10, TS-HST-13, TS-HST-14, TS-HST-15 |
| FR-ATT | TS-HST-13 |
| FR-BPT | TS-HST-17 |
| FR-BUD | TS-HST-05, TS-HST-07, TS-HST-17 |
| FR-CLS | TS-HST-17 |
| FR-CTL | TS-HST-05, TS-HST-08 |
| FR-DEC | TS-HST-01 |
| FR-DSP | TS-HST-17 |
| FR-EGR | TS-HST-12, TS-HST-17 |
| FR-FEP | TS-HST-01, TS-HST-03 |
| FR-FNC | TS-HST-12, TS-HST-17 |
| FR-FPR | TS-HST-05, TS-HST-06, TS-HST-07 |
| FR-HST | TS-HST-19, TS-HST-01, TS-HST-02, TS-HST-03, TS-HST-04, TS-HST-05, TS-HST-06, TS-HST-07, TS-HST-08, TS-HST-09, TS-HST-10, TS-HST-11, TS-HST-12, TS-HST-15, TS-HST-16, TS-HST-17, TS-HST-18 |
| FR-ISH | TS-HST-05, TS-HST-08, TS-HST-15 |
| FR-LIV | TS-HST-03 |
| FR-OCK | TS-HST-05, TS-HST-08 |
| FR-OPS | TS-HST-10, TS-HST-17 |
| FR-OSH | TS-HST-08 |
| FR-POL | TS-HST-11, TS-HST-17, TS-HST-19 |
| FR-RDR | TS-HST-12, TS-HST-18 |
| FR-SES | TS-HST-06, TS-HST-09, TS-HST-12, TS-HST-17 |
| FR-SVL | TS-HST-17 |
| FR-TPT | TS-HST-07, TS-HST-17 |
| FR-TRL | TS-HST-01, TS-HST-05, TS-HST-08 |
| FR-WCL | TS-HST-16 |
| FR-WKC | TS-HST-05, TS-HST-17 |
| Glossary entries | TS-HST-10, TS-HST-12 |
| IF-CLI | TS-HST-01, TS-HST-09, TS-HST-10, TS-HST-12, TS-HST-17, TS-HST-19 |
| IF-HOST | TS-HST-01, TS-HST-02, TS-HST-03, TS-HST-04, TS-HST-05, TS-HST-06, TS-HST-07, TS-HST-08, TS-HST-09, TS-HST-10, TS-HST-11, TS-HST-17, TS-HST-18 |
| IF-IPC | TS-HST-13, TS-HST-14, TS-HST-16 |
| IF-PRX | TS-HST-08, TS-HST-15, TS-HST-19 |
| IR | TS-HST-03 |
| NFR-AVL | TS-HST-01, TS-HST-02, TS-HST-04, TS-HST-09, TS-HST-12, TS-HST-16, TS-HST-17 |
| NFR-SEC | TS-HST-01, TS-HST-05, TS-HST-10, TS-HST-12, TS-HST-13, TS-HST-14, TS-HST-15 |
| Philosophy beliefs (B1 to B13) | TS-HST-01, TS-HST-02, TS-HST-03, TS-HST-04, TS-HST-05, TS-HST-06, TS-HST-07, TS-HST-08, TS-HST-09, TS-HST-10, TS-HST-12, TS-HST-13, TS-HST-15, TS-HST-16, TS-HST-17 |
| PLG | TS-HST-19, TS-HST-01, TS-HST-02, TS-HST-03, TS-HST-04, TS-HST-05, TS-HST-06, TS-HST-08, TS-HST-09, TS-HST-10, TS-HST-11, TS-HST-12, TS-HST-13, TS-HST-15, TS-HST-17, TS-HST-18 |
| RS-PACK | TS-HST-13 |
| RS-PARAM | TS-HST-05, TS-HST-08, TS-HST-13 |
| RS-POLICY | TS-HST-13 |
| RS-PROJECT | TS-HST-02, TS-HST-04, TS-HST-13 |
| RT-FPR | TS-HST-06 |
| RT-SES | TS-HST-06 |
| SRS Appendix B (closure rule, plans, matrix gaps, doctor report) | TS-HST-06, TS-HST-08, TS-HST-12, TS-HST-17, TS-HST-18 |

