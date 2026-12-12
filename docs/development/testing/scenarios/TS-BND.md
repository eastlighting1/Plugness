# Test Scenarios: Decision Pipeline and Boundaries (BND)

| Item | Value |
| --- | --- |
| Part | TS-BND |
| Companion to | `docs/development/testing/cases/TC-BND.md` |
| Feature set | BND: decision pipeline, Action Policy, Tool Fence, Input Shield, Output Shield, Credential Broker |
| Requirement families | FR-DEC, FR-POL, FR-FNC, FR-ISH, FR-OSH, FR-CRB, CON-7, CON-8, and the matching DR rows of POL, FNC, ISH, OSH, CRB; RT-DEC and RT-INS (decision algorithm, data and instruction boundary); RS-POLICY and RS-SHIELD fields; PLG-9xxx denial codes |
| Annexes used | A1 (POL, FNC, ISH, OSH, CRB), E (decision algorithm, Trail record, instruction rules), B (match grammar, Shield, error catalog), G (rules and design decisions as oracles), F (fixtures, fake hosts, conformance vectors) |
| Conventions | `Test-Scenarios.md` Sections 1 to 6 |
| Language | English |

## Introduction

This part holds the scenarios of the safety core: the decision pipeline of stages 0 to 7, the strictness order and default deny, start and Live Policy, extensions, shell and path matching, fail-closed handling, record-before-execute, the Fence, the Input and Output Shields, and the Credential Broker. Beliefs used as oracles: Authority lives outside the model (B1), Data is evidence, never command (B2), Safety comes first and the default is no (B5), Determinism where it matters (B6), Record before act (B8), Unknown is a state, not an absence (B11). The oracle is the requirement text, never an implementation. The cases are in `docs/development/testing/cases/TC-BND.md`.


### TS-BND-01 Decision stages 0 to 7 run in order and stop at the first deny

| Field | Value |
| --- | --- |
| ID | TS-BND-01 |
| Title | Decision stages 0 to 7 run in order and stop at the first deny |
| Objective | Show that the decision function evaluates stages 0 to 7 in ascending order, that each stage denies with its own reason and PLG-9xxx code, and that evaluation stops at the first deny. |
| Feature set and components | BND; POL (decision function), FNC, TPT, WEB, DSP, LNK, ISH (stage 7) |
| Trace | FR-DEC-02, RT-DEC-02, RT-DEC-03, PLG-9012, B5, RT-DEC-04, PLG-9009, FR-DEC-05, RT-DEC-05, DR-FNC-07, PLG-9016, PLG-9017, FR-FNC-01, RT-DEC-06, PLG-9018, B1, RT-DEC-07, PLG-9019, FR-DEC-04, RT-DEC-11, RT-DEC-13, DR-ISH-08, PLG-9020 |
| Test conditions | TCOND-BND-01: Stage 0 stop flag denies before every other stage.<br>TCOND-BND-02: Stage 1 Domain mismatch ends the evaluation after two stage entries.<br>TCOND-BND-03: Stage 2 checks the Tool Port before the Fence and the Fence before Policy; the Fence decides on the target only.<br>TCOND-BND-04: Stage 3 applies only to web tools and uses the stricter of start and Live.<br>TCOND-BND-05: Stage 4 applies only to delegate and link phases, with chain and depth rules.<br>TCOND-BND-06: Stages 5, 6, 7 run in order; a deny at stage 5 means no extension call. |
| Coverage items | Stages 0..7 (each deny reason: stopped, domain_mismatch, not_in_port, fence, web_off, delegate_denied, shield_flag); boundary: chain depth 2 allowed and 3 denied; stages list ascending. |
| Technique | Decision table testing; boundary value analysis; equivalence partitioning |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit (decide) and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture FX-BASE of the case part (project code-worker, Domain payments); request format of the decision interface; fake extension for stage 6. |
| Scenario flow | Build a request that fails exactly one stage (often later stages as well); decide; check decision, reason, PLG code and the stages list; check that later stages are absent. |
| Pass criteria | Every request ends at the first failing stage in the fixed order, with the reason and message code of that stage; the stages list holds no entry beyond the deciding stage; non-applicable stages leave no entry. |
| Gate | none |
| Cases | TC-BND-001 to TC-BND-006 |

### TS-BND-02 Default deny, first-match rule order, and rule schema

| Field | Value |
| --- | --- |
| ID | TS-BND-02 |
| Title | Default deny, first-match rule order, and rule schema |
| Objective | Show default deny (no rule means deny, no key sets an allow default), first-match semantics, Policy concatenation with Project deny rules first, and the rule schema limits and warnings. |
| Feature set and components | BND; POL |
| Trace | FR-POL-01, CON-8, DR-POL-02, RT-DEC-08, RS-POLICY-01, RS-POLICY-29, PLG-9007, B5, GLO 4.3.7, DR-POL-01, RS-POLICY-05, PLG-3104, PLG-3105, PLG-3111, RS-POLICY-02, RS-POLICY-03, RS-POLICY-06, CHK-6002, PLG-6002, PLG-3107, RS-POLICY-04, RS-POLICY-28, RS-PACK-07, B1, D2, DR-POL-15, CHK-6003, CHK-6004, CHK-6013, CHK-6021, PLG-6003, PLG-6004, PLG-6013, PLG-6021, RS-POLICY-27, IR-57, ADR-082 |
| Test conditions | TCOND-BND-07: A tool without a matching rule is denied with no_rule and PLG-9007; an empty Policy denies all.<br>TCOND-BND-08: No schema key or value sets an allow default.<br>TCOND-BND-09: Rule list, reason length and tool name limits are enforced on both sides.<br>TCOND-BND-10: The first matching rule wins; Policy order and rule order define the evaluation list.<br>TCOND-BND-11: Project deny rules are evaluated before any Policy rule.<br>TCOND-BND-12: Shadowed rules, allow-all shell rules, missing extractors and unpinned extensions give warnings. |
| Coverage items | Decision-table columns: match, no match, empty list; boundaries 1024/1025 rules and reason 512/513 characters; schema codes PLG-3104, 3105, 3111, 6002, 6003, 6004, 6013, 6021. |
| Technique | Equivalence partitioning; boundary value analysis; syntax testing; decision table testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; Policy sources for each data row; starter pack deny rules; Annex F scenarios SC-policy-argv-first-match, SC-policy-default-deny, SC-limits-deny-rules and SC-shadowed-rule as sources of data. |
| Scenario flow | Validate rule sources; decide requests against rule lists in different orders; check diagnostics, reasons and rule IDs. |
| Pass criteria | Diagnostics carry the stated PLG code; decisions equal the first matching rule in the evaluation list; nothing is allowed without a rule; Project deny rules always win. |
| Gate | none |
| Cases | TC-BND-007 to TC-BND-012 |

### TS-BND-03 Strictness combination and start versus Live Policy

| Field | Value |
| --- | --- |
| ID | TS-BND-03 |
| Title | Strictness combination and start versus Live Policy |
| Objective | Show that strictness combination is a commutative, associative, idempotent function with allow as identity, and that start Policy and Live Policy combine by strictness so that Live can only tighten. |
| Feature set and components | BND; POL, LIV |
| Trace | FR-DEC-03, RT-DEC-15, DR-POL-11, GLO 4.3.6, DR-POL-08, B6, FR-POL-05, DR-POL-07, RT-DEC-08, RT-DEC-09, RS-POLICY-30, FR-DEC-05, B1, RS-LIVE-09, ADR-083 |
| Test conditions | TCOND-BND-13: All nine pairs of the combine table.<br>TCOND-BND-14: All 27 triples are associative; pairs commute; permuting extension answers does not change the decision.<br>TCOND-BND-15: Start and Live matrix, including a Live allow that grants nothing and the tie-break.<br>TCOND-BND-16: Live tightening acts at the next decision; relaxation acts at the next session. |
| Coverage items | 3x3 combine table; 27 triples; start x Live decision table (8 columns); state transitions Live revision 0 to 1 and session 1 to 2 (forbidden: relaxing inside the session). |
| Technique | Decision table testing; metamorphic testing; state transition testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; Live files placed by the test-support path; operator live set for the state test. |
| Scenario flow | Run the pure combine tests, then the matrix with Live files, then the live set and apply sequence. |
| Pass criteria | All property checks hold; every matrix row gives the stated decision and rule; the in-session relaxation has no effect and the next session sees it. |
| Gate | none |
| Cases | TC-BND-013 to TC-BND-016 |

### TS-BND-04 Extension answers can only tighten and fail closed

| Field | Value |
| --- | --- |
| ID | TS-BND-04 |
| Title | Extension answers can only tighten and fail closed |
| Objective | Show that extensions can only make a decision stricter and that timeout, crash and malformed answers are deny. |
| Feature set and components | BND; POL (extensions) |
| Trace | FR-POL-04, DR-POL-05, RT-DEC-11, RT-DEC-12, RS-POLICY-07, PLG-9006, D9, FR-DEC-07, FR-POL-07, DR-POL-09, RT-DEC-16, RT-DEC-14, FR-DEC-01 |
| Test conditions | TCOND-BND-17: Rule x extension answer matrix including timeout, crash, malformed and empty answers.<br>TCOND-BND-18: Timeout boundary at 499 ms and 501 ms.<br>TCOND-BND-19: Declared order, strictest wins, results recorded in order.<br>TCOND-BND-20: Missing results: needs_extensions, two-call limit, no extension call when stage 5 denies. |
| Coverage items | Answer classes allow, ask, deny, timeout, crash, malformed JSON, non-JSON, empty; boundary 499 ms and 501 ms of a 500 ms timeout. |
| Technique | Decision table testing; boundary value analysis; state transition testing; error guessing |
| Quality characteristic | Security; reliability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; Extension path-guard and fake extension processes with scripted behavior; fake monotonic clock. |
| Scenario flow | Script the extension outcome, supply the converted result to decide, check the combination and the record. |
| Pass criteria | An extension never lowers a decision; every failure form is deny with reason extension:name; missing results follow the two-call protocol. |
| Gate | none |
| Cases | TC-BND-017 to TC-BND-020 |

### TS-BND-05 Shield flag raises write and execute calls at stage 7

| Field | Value |
| --- | --- |
| ID | TS-BND-05 |
| Title | Shield flag raises write and execute calls at stage 7 |
| Objective | Show the Shield flag escalation at stage 7 for on_flag mark, ask and deny, its limits, and that on_flag can only be tightened. |
| Feature set and components | BND; POL (stage 7), ISH |
| Trace | FR-DEC-04, RT-DEC-13, DR-ISH-08, RS-SHIELD-01, PLG-9020, GLO 4.3.27, RS-SHIELD-22, PLG-9045, RS-LIVE-09, ADR-076, ADR-083 |
| Test conditions | TCOND-BND-21: mark (default) records only; ask raises allow to ask; deny denies, for write and execute tools.<br>TCOND-BND-22: Read tools, unflagged turns, rule deny and flags of other turns are not changed.<br>TCOND-BND-23: on_flag is tighten-only across start, Live and several Shields. |
| Coverage items | on_flag values x tool effect (write, execute, read); start x Live with order mark < ask < deny. |
| Technique | Decision table testing; equivalence partitioning |
| Quality characteristic | Security; functional suitability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; Shields with on_flag mark, ask, deny; tool effects from the host manifest. |
| Scenario flow | Decide flagged requests under each Shield; apply Live changes; compare. |
| Pass criteria | Results follow the table; reason shield_flag with PLG-9020 appears only when stage 7 changes the decision. |
| Gate | none |
| Cases | TC-BND-021 to TC-BND-023 |

### TS-BND-06 POSIX shell parsing: supported syntax matches, unsupported syntax never allows

| Field | Value |
| --- | --- |
| ID | TS-BND-06 |
| Title | POSIX shell parsing: supported syntax matches, unsupported syntax never allows |
| Objective | Show that POSIX shell commands are tokenized and matched on tokens, and that every unsupported construct fails closed. |
| Feature set and components | BND; POL (shell parser) |
| Trace | FR-POL-03, DR-POL-03, RS-POLICY-09, RS-POLICY-10, RS-POLICY-11, FR-POL-02, PLG-3107, FR-DEC-03, DR-POL-04, RT-DEC-10, RS-POLICY-12, B11, B5, FR-DEC-07, NFR-DC-02 |
| Test conditions | TCOND-BND-24: Quotes, spacing, escapes and tabs give the same tokens.<br>TCOND-BND-25: Wildcards * and ** and {any} follow their definitions and limits.<br>TCOND-BND-26: A command list is decided as the strictest of its parts.<br>TCOND-BND-27: Unsupported constructs never match argv and never produce allow.<br>TCOND-BND-28: Fallback rules without argv give ask or their own decision.<br>TCOND-BND-29: Random strings never allow and never crash the parser. |
| Coverage items | Token forms; list operators ; && \|\| \| &; 11 unsupported constructs; boundary 64/65 argv tokens; seeded random corpus of 10000 strings. |
| Technique | Equivalence partitioning; syntax testing; boundary value analysis; decision table testing; random testing; error guessing |
| Quality characteristic | Security; reliability |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; Policies posix-ro, bash-all, bash-fallback; seed 20261105 for the generator. |
| Scenario flow | Decide command strings against argv rules; inspect decisions, reasons and the construct name in the Trail. |
| Pass criteria | Supported spellings match; unsupported syntax gives deny or ask and never allow; no panic in the random run. |
| Gate | none |
| Cases | TC-BND-024 to TC-BND-029 |

### TS-BND-07 PowerShell and cmd parsing

| Field | Value |
| --- | --- |
| ID | TS-BND-07 |
| Title | PowerShell and cmd parsing |
| Objective | Show that PowerShell and cmd commands are tokenized with the same fail-closed rule, with aliases mapped and names case-insensitive, under both closure plans for PowerShell parsing. |
| Feature set and components | BND; POL (shell parser) |
| Trace | FR-POL-08, DR-POL-10, NFR-PORT-03, G0-12, DR-POL-04, FR-POL-03, B11 |
| Test conditions | TCOND-BND-30: PowerShell tokens, aliases and case folding.<br>TCOND-BND-31: PowerShell constructs outside the subset never allow.<br>TCOND-BND-32: Plan B (syntax tree in a child process) gives the same decisions and executes nothing.<br>TCOND-BND-33: cmd operators, escapes and unsupported expansion. |
| Coverage items | PowerShell supported forms (7 commands), unsupported forms (8 constructs), plan A and plan B, cmd forms (7 commands). |
| Technique | Equivalence partitioning; error guessing; metamorphic testing (plan A versus plan B) |
| Quality characteristic | Security; portability |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (PowerShell and cmd rows run in ENV-2) |
| Preconditions | Windows run (ENV-2) with PowerShell 7 and Windows PowerShell 5.1 available; alias table loaded; policies ps-pol, ps-all, cmd-pol. |
| Scenario flow | Decide commands under plan A; repeat under plan B and compare; check the canary file. |
| Pass criteria | Decisions follow the rules; no unsupported form allows; plan A and plan B agree; plan B executes nothing. |
| Gate | GATE G0-12 (plan A: own tokenizer; plan B: syntax tree in a child process) |
| Cases | TC-BND-030 to TC-BND-033 |

### TS-BND-08 Match keys: path, url, arg, regex, and three-valued logic

| Field | Value |
| --- | --- |
| ID | TS-BND-08 |
| Title | Match keys: path, url, arg, regex, and three-valued logic |
| Objective | Show the match keys path, url and arg, the safe regular-expression engine, and the three-valued condition logic with its grammar limits. |
| Feature set and components | BND; POL (matcher) |
| Trace | FR-POL-02, DR-POL-12, RS-POLICY-13, RS-POLICY-14, RS-POLICY-16, RS-POLICY-15, PLG-3106, DR-POL-04, DR-POL-13, RS-POLICY-17, RS-POLICY-18, RS-POLICY-19, B1, RS-POLICY-20, NFR-DC-02, PLG-3107, RS-POLICY-08, RS-POLICY-09, RS-POLICY-21, RS-POLICY-22, RS-POLICY-23, RS-POLICY-24, RS-POLICY-25, RS-POLICY-26, B11 |
| Test conditions | TCOND-BND-34: within compares segments after normalization; traversal and links resolve; Windows and Linux differ only by case.<br>TCOND-BND-35: Globs, multi-path calls and paths that cannot be normalized.<br>TCOND-BND-36: URL parts are normalized before matching.<br>TCOND-BND-37: arg pointer with equals, in, matches and type rules.<br>TCOND-BND-38: Regular expressions run in linear time and invalid patterns are rejected.<br>TCOND-BND-39: Truth tables of not, all, any with unknown; grammar limits. |
| Coverage items | Boundaries: /work/x versus /work/x-evil; 256/257 in-list values; pattern length 1024/1025; depth 8/9; nodes 256/257; elements 64/65; platform pair for case. |
| Technique | Boundary value analysis; equivalence partitioning; decision table testing (three-valued logic); metamorphic testing (input size) |
| Quality characteristic | Security; performance efficiency |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; symbolic link /work/x/link; Windows run for the case rows; generated inputs of 100000 and 200000 bytes. |
| Scenario flow | Evaluate conditions on prepared inputs; validate grammar inputs; time the regular expression. |
| Pass criteria | Matches and non-matches are as listed; unknown never matches; limit violations give PLG-3107 or the stated code; the time ratio is at most 3. |
| Gate | none |
| Cases | TC-BND-034 to TC-BND-040 |

### TS-BND-09 Fail-closed error matrix of the decision pipeline and the hook

| Field | Value |
| --- | --- |
| ID | TS-BND-09 |
| Title | Fail-closed error matrix of the decision pipeline and the hook |
| Objective | Show that every fault of the error matrix (snapshot, Live Config, hook input, reachability, timeout, internal error) ends in deny with the stated reason and code, and that denial messages carry their code and leak no input. |
| Feature set and components | BND; POL, LIV, HST (hook), TRL |
| Trace | FR-DEC-07, RT-DEC-19, PLG-9002, PLG-9003, IF-HOST-07, B5, B11, RT-LIV-19, RT-LIV-24, PLG-9004, RT-LIV-17, PLG-9057, IF-HOST-03, RT-DEC-22, IF-HOST-08, PLG-9001, PLG-9010, PLG-9011, PLG-9021, IF-HOST-06, G0-01, IR-54, PLG-9005, PLG-9006, PLG-9007, PLG-9008, PLG-9009, PLG-9012, PLG-9013, PLG-9014, PLG-9015, PLG-9016, PLG-9017, PLG-9018, PLG-9019, PLG-9020, DR-LIV-19, ADR-084 |
| Test conditions | TCOND-BND-40: Snapshot missing, tampered or stale denies every call.<br>TCOND-BND-41: Each cause of a corrupt Live file denies; an absent file does not.<br>TCOND-BND-42: Live read errors retry and then deny; races settle on a real revision.<br>TCOND-BND-43: Hook input, event and phase faults.<br>TCOND-BND-44: Daemon, direct call, panic, attach and Domain faults.<br>TCOND-BND-45: Hook watchdog at hooks.timeout.<br>TCOND-BND-46: Reason to PLG code table. |
| Coverage items | Error matrix rows snapshot_invalid, live_corrupt, live_read_failed (trail_write_failed in scenario 10, extension in scenario 04, parser in scenario 06); hook fail-closed table rows; boundary 8 MiB and 8 MiB + 1 byte; 1500 ms and 5000 ms against 2 s; PLG-9001 to PLG-9021. |
| Technique | Decision table testing; boundary value analysis; error guessing (fault injection) |
| Quality characteristic | Reliability; security |
| Level and mode | Integration and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; fault injection in snapshot, Live reader, hook stdin and daemon; fake-claude. |
| Scenario flow | Inject one fault at a time, call the decision or the hook, and read stdout, exit class and Trail. |
| Pass criteria | Every fault gives deny with the stated reason and PLG code; recovery steps restore normal decisions; no message contains tool input. |
| Gate | GATE G0-01 for the watchdog case (closure plan B) |
| Cases | TC-BND-041 to TC-BND-047 |

### TS-BND-10 Record before execute

| Field | Value |
| --- | --- |
| ID | TS-BND-10 |
| Title | Record before execute |
| Objective | Show that the decision is recorded before it is returned or executed, that a failed write denies, and that the record has the required fields and payload mode. |
| Feature set and components | BND; POL, TRL, ATT |
| Trace | FR-DEC-05, FR-POL-07, DR-POL-09, RT-DEC-16, RT-DEC-09, NFR-OTH-03, RT-TRL-08, RT-TRL-09, B8, FR-DEC-06, RT-DEC-17, RT-TRL-12, IF-HOST-03, PLG-9005, D6, DR-POL-14, RT-DEC-18, PLG-9014, B1, NFR-PERF-06, CON-7, B6, ADR-078 |
| Test conditions | TCOND-BND-47: All record fields and the input digest.<br>TCOND-BND-48: Payload follows redacted, full and hash_only and holds no secret.<br>TCOND-BND-49: A write failure denies; the commit precedes the answer.<br>TCOND-BND-50: Ask is recorded before the approval request; an approval timeout denies.<br>TCOND-BND-51: One transaction per record; record time equals the clock input. |
| Coverage items | Record fields (15); three payload modes; fault points W1 to W4; approval outcomes timeout and approved; clock regression. |
| Technique | Requirements-based testing; equivalence partitioning; state transition testing; error guessing |
| Quality characteristic | Reliability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; SQLite Trail; fault injection at write and commit; Project.approvals.timeout 2s. |
| Scenario flow | Decide and read the record; inject write faults; run the ask flow with and without an operator answer. |
| Pass criteria | Fields and digest are exact; no write failure yields allow, ask or an executed call; the ask and timeout records follow the stated order. |
| Gate | none |
| Cases | TC-BND-048 to TC-BND-052 |

### TS-BND-11 Determinism, parity of surfaces, and the default-deny sweep

| Field | Value |
| --- | --- |
| ID | TS-BND-11 |
| Title | Determinism, parity of surfaces, and the default-deny sweep |
| Objective | Show that the decision function is pure and gives the same result on every surface, and that no tool without a rule is allowed in a generated sweep. |
| Feature set and components | BND; POL |
| Trace | CON-7, FR-DEC-01, RT-DEC-01, RT-DEC-21, DR-POL-08, NFR-DC-01, NFR-DC-02, B6, FR-DEC-08, RT-DEC-20, IF-HOST-10, NFR-DC-03, CON-8, FR-POL-01, DR-POL-02, B5, GLO 4.3.7 |
| Test conditions | TCOND-BND-52: No clock, random, file, network or float use inside decide.<br>TCOND-BND-53: Library, CLI, hook and daemon give equal results for the conformance vectors.<br>TCOND-BND-54: Generated tool names (including look-alikes) are denied; list edits do not turn deny into allow. |
| Coverage items | Surfaces rust, node, python, cli, daemon, hook; two clocks; 500 generated tool names; metamorphic relations on rule lists. |
| Technique | Structure-based inspection; metamorphic testing; random testing; requirements-based testing |
| Quality characteristic | Security; maintainability; portability |
| Level and mode | Unit and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Conformance decision set; counting shims; seed 20261105. |
| Scenario flow | Inspect dependencies and sources, run the repeat test, run the vector set on all surfaces, run the sweep. |
| Pass criteria | Zero forbidden calls; all surfaces equal; zero allow in the sweep. |
| Gate | none |
| Cases | TC-BND-053 to TC-BND-055 |

### TS-BND-12 Tool Fence at start, immutability, and measured level

| Field | Value |
| --- | --- |
| ID | TS-BND-12 |
| Title | Tool Fence at start, immutability, and measured level |
| Objective | Show that the Fence becomes host options at session start, cannot change in a session, is checked for conflicts, and that the sandbox and the required level are confirmed by measurement. |
| Feature set and components | BND; FNC, TPT, HST |
| Trace | FR-FNC-01, DR-FNC-01, DR-FNC-05, PLG-8404, B4, DR-FNC-04, PLG-9044, PLG-9045, B1, DR-FNC-06, DR-FNC-08, CHK-6001, CHK-6008, CHK-6012, PLG-6001, PLG-6008, PLG-6012, PLG-6026, PLG-8403, FR-FNC-02, DR-FNC-02, G0-08, G0-05, DR-FNC-03, PLG-7002, PLG-9008, PLG-7001, G0-07, RS-LIVE-02, ADR-076, ADR-083 |
| Test conditions | TCOND-BND-55: Fence values become host options; an option that cannot be applied stops the start.<br>TCOND-BND-56: Live changes to the Fence are rejected while Policy tightening works.<br>TCOND-BND-57: Static checks of write tools, shell tools, path scope and required level.<br>TCOND-BND-58: Codex sandbox is passed and measured on the fake host and on the real host.<br>TCOND-BND-59: Required level above measured level refuses the start or denies all calls. |
| Coverage items | fs read_only, workcell, paths; shell on and off; probe outcomes measured, failed, declared_only; boundaries required L2 measured L2, required L3 measured L2, required L3 measured L3. |
| Technique | Equivalence partitioning; state transition testing (with a forbidden transition); boundary value analysis; scenario testing |
| Quality characteristic | Security; reliability |
| Level and mode | Integration, system and acceptance; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2; ENV-4 for the real-host case |
| Preconditions | fake-claude and fake-codex; Blueprints reviewer, coder, nosh; measurement stub; a real Codex host in ENV-4 for the real-host case. |
| Scenario flow | Start sessions with each Blueprint and read the recorded options; issue Live changes; validate conflicting sources; run the probe; run with a high required level. |
| Pass criteria | Options match the Fence; in-session Fence changes are rejected; conflicts give the stated PLG codes; unmeasured or too low levels do not start, or deny all calls. |
| Gate | GATE G0-08 (probe without model calls, plan B), GATE G0-07 (Windows L3), GATE G0-05 (Codex option change on resume) |
| Cases | TC-BND-056 to TC-BND-061 |

### TS-BND-13 Argument-level control on Codex

| Field | Value |
| --- | --- |
| ID | TS-BND-13 |
| Title | Argument-level control on Codex |
| Objective | Show argument-level control on Codex under each closure plan of the approval gate: the plan proposal, the approval path, shell-off with MCP tools, and the read-only runner. |
| Feature set and components | BND; POL, HST (Codex), OSH |
| Trace | FR-POL-06, DR-POL-06, PLG-7008, G0-05, DR-POL-16, DR-OSH-03, RT-TRL-13, DR-ISH-10 |
| Test conditions | TCOND-BND-60: plan proposes shell_to_connector for argv rules on Codex and not on Claude.<br>TCOND-BND-61: Plan A: every command and file-change approval is decided by Policy and compared with allowed paths.<br>TCOND-BND-62: Plan B: shell and file-write tools off, actions as policy-checked MCP tools.<br>TCOND-BND-63: Plan C: a Plugness-owned runner behind a read-only sandbox. |
| Coverage items | Closure plans A, B, C of the gate; approval kinds command and file change; decisions allow, ask, deny, undecidable. |
| Technique | Scenario testing; decision table testing |
| Quality characteristic | Security; compatibility |
| Level and mode | Integration and system; LC/CX, HL/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | fake-codex in approval, no-approval and MCP variants; Codex capability manifest for each plan; FX-BASE policy. |
| Scenario flow | Run plan, then one case per closure plan with the fake host. |
| Pass criteria | Each plan gives the same guarantee: a denied command or path never runs; ask goes to Human Attach; no session-scope acceptance is ever chosen. |
| Gate | GATE G0-05 (one case per plan A, B, C) |
| Cases | TC-BND-062 to TC-BND-065 |

### TS-BND-14 Input Shield: wrapping, the four input kinds, and marking of host results

| Field | Value |
| --- | --- |
| ID | TS-BND-14 |
| Title | Input Shield: wrapping, the four input kinds, and marking of host results |
| Objective | Show that the Input Shield wraps external data in a fixed delimiter, escapes forged delimiters, checks all four input kinds, marks host results where possible, and records every result. |
| Feature set and components | BND; ISH, TRL |
| Trace | FR-ISH-01, DR-ISH-01, RT-INS-09, RS-SHIELD-02, RS-SHIELD-23, B2, GLO 4.3.24, RT-INS-12, GLO 4.3.26, DR-ISH-06, DR-ISH-09, DR-ISH-07, RS-SHIELD-04, RS-SHIELD-06, RS-SHIELD-07, RS-SHIELD-21, PLG-9033, NFR-SEC-02, RT-INS-11, G0-02, B4, DR-ISH-10, B11, FR-ISH-04 |
| Test conditions | TCOND-BND-64: Wrapper attributes, order and source tags; the delimiter is not configurable.<br>TCOND-BND-65: Delimiters inside data are escaped; exactly one closing tag.<br>TCOND-BND-66: User input, tool results, retrieval results and agent messages are all checked and blocked.<br>TCOND-BND-67: Built-in results are marked when the host allows it (plan A) and limited to ask when not.<br>TCOND-BND-68: Pass, flag and block records exist; a failed record write blocks delivery. |
| Coverage items | Source classes user, tool, connector, retrieval, agent; results pass, flag, block; applies_to scope; marking alternatives. |
| Technique | Equivalence partitioning; syntax testing; error guessing; scenario testing |
| Quality characteristic | Security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Shields shield-basic and strict; fake-claude payload-map variants result-rewrite yes and no; fake-codex for the user path. |
| Scenario flow | Wrap sample data; feed block text through all four kinds; vary the host marking ability; read the Trail. |
| Pass criteria | Wrappers and escapes are exact; all four kinds are blocked with a record; unmarkable built-in results are limited to ask; a failed record write means no delivery. |
| Gate | GATE G0-02 (marking of host results: one case for the hook-marks plan, one for the cannot-mark alternative) |
| Cases | TC-BND-066 to TC-BND-071 |

### TS-BND-15 Input Shield: rule checks, classifier, Codex turn gate, and tightening

| Field | Value |
| --- | --- |
| ID | TS-BND-15 |
| Title | Input Shield: rule checks, classifier, Codex turn gate, and tightening |
| Objective | Show the rule checks (size, MIME, encoding, patterns), the integer classifier thresholds and failure handling, the Codex turn gate, and tighten-only changes with Shield combination. |
| Feature set and components | BND; ISH |
| Trace | FR-ISH-02, DR-ISH-02, DR-ISH-11, RS-SHIELD-08, RS-SHIELD-09, RS-SHIELD-21, PLG-3107, RS-SHIELD-05, RS-SHIELD-06, RS-SHIELD-07, RS-PACK-08, RS-SHIELD-04, DR-ISH-03, RS-SHIELD-10, RS-SHIELD-11, RS-SHIELD-12, RT-DEC-21, NFR-DC-02, PLG-9032, PLG-3115, CHK-6025, PLG-6025, FR-ISH-03, DR-ISH-04, DR-ISH-05, PLG-9033, FR-ISH-04, RS-SHIELD-03, RS-SHIELD-22, RS-SHIELD-24, PLG-9045, IR-62, ADR-082 |
| Test conditions | TCOND-BND-69: Size, MIME and encoding checks run in order; no truncation.<br>TCOND-BND-70: Built-in patterns flag; flags accumulate; applies_to scope; unanchored search.<br>TCOND-BND-71: Classifier thresholds at 499, 500, 899, 900.<br>TCOND-BND-72: Classifier timeout, kill and malformed scores block.<br>TCOND-BND-73: Codex user input is checked before the turn starts.<br>TCOND-BND-74: Live values only tighten; several Shields combine by the strict rule; an empty list still scans and wraps. |
| Coverage items | Boundaries 262144/262145 bytes; max_bytes 0/1/134217728/134217729; scores 0, 499, 500, 899, 900, 999, 1000, 1001, -1; classifier delay 499/501 ms; Live widen versus narrow. |
| Technique | Boundary value analysis; equivalence partitioning; decision table testing; error guessing |
| Quality characteristic | Security; reliability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Shield strict with explicit limits; classifier stub; fake-codex; Live files. |
| Scenario flow | Check prepared inputs; vary classifier answers; send turns on the Codex fake; apply Live changes in order. |
| Pass criteria | Results equal the table; every classifier failure is block with PLG-9032; widening is rejected with PLG-9045. |
| Gate | none |
| Cases | TC-BND-072 to TC-BND-077 |

### TS-BND-16 Output Shield: scanning and delivery

| Field | Value |
| --- | --- |
| ID | TS-BND-16 |
| Title | Output Shield: scanning and delivery |
| Objective | Show the Output Shield: secret and personal-data scanners, the pre-call scan, the external scanner, the diff path list, blocked delivery, and re-check after a change. |
| Feature set and components | BND; OSH, CRB, ART, OCK |
| Trace | FR-OSH-01, DR-OSH-01, DR-OSH-08, RS-SHIELD-20, RS-SHIELD-24, NFR-SEC-04, B1, RS-SHIELD-13, RS-SHIELD-14, RS-SHIELD-15, RS-SHIELD-16, RS-SHIELD-17, PLG-3104, PLG-3107, DR-OSH-07, FR-OSH-02, B8, DR-OSH-02, RS-SHIELD-18, PLG-9034, DR-OSH-03, DR-OSH-05, RS-SHIELD-19, PLG-9045, DR-OSH-04, DR-OSH-09, PLG-9035, B5, DR-OSH-06, PLG-9036 |
| Test conditions | TCOND-BND-75: Secret values in plain, base64 and URL-encoded form; 7 versus 8 characters.<br>TCOND-BND-76: Personal-data patterns find valid numbers only, in added lines only.<br>TCOND-BND-77: A write tool with a secret in its content is denied before it runs.<br>TCOND-BND-78: External scanner version in the Fingerprint; timeout, crash and malformed answers block.<br>TCOND-BND-79: Allowed change paths for all change kinds; tighten-only.<br>TCOND-BND-80: A violation blocks delivery; order Check, Shield, artifact.<br>TCOND-BND-81: Changed content is checked again; at most 3 re-checks. |
| Coverage items | Encodings plain, base64, URL; secret length 7/8; Luhn and check digit valid/invalid; scanner delay 9.9/10.1 s; change kinds add, modify, delete, rename old and new, mode, link; re-checks 0 to 4. |
| Technique | Boundary value analysis; equivalence partitioning; decision table testing; state transition testing; error guessing |
| Quality characteristic | Security; reliability |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Broker with test secrets; Shields plain and shield-basic; fake scanner backend; Task with retries 2. |
| Scenario flow | Run the output check on prepared diffs; deliver with violations and clean diffs; edit between check and delivery. |
| Pass criteria | Every violation blocks; findings name rule, location and secret name only; delivery order and retry semantics hold. |
| Gate | none |
| Cases | TC-BND-078 to TC-BND-084 |

### TS-BND-17 Credential Broker: isolation, mapping, rotation, masking

| Field | Value |
| --- | --- |
| ID | TS-BND-17 |
| Title | Credential Broker: isolation, mapping, rotation, masking |
| Objective | Show that secrets go only to the connector process, the session environment is allow-listed, the mapping is immutable, rotation is free, and secrets are masked everywhere. |
| Feature set and components | BND; CRB, PCN, TRL |
| Trace | FR-CRB-01, DR-CRB-01, DR-CRB-09, NFR-SEC-04, B1, FR-CRB-02, DR-CRB-03, PLG-9030, PLG-4006, PLG-9044, DR-CRB-02, DR-CRB-08, DR-CRB-04, FR-CRB-03, DR-CRB-05, RT-TRL-09, B8, DR-CRB-06, PLG-8408, DR-CRB-07, CHK-6005, PLG-6005, ADR-076, ADR-083 |
| Test conditions | TCOND-BND-82: The canary appears only in the connector process; secret_use is recorded without a value.<br>TCOND-BND-83: Unmapped requests and missing secrets are refused; the mapping cannot change.<br>TCOND-BND-84: Environment allow list and Windows case folding.<br>TCOND-BND-85: Rotation takes effect on the next call; an unreadable value fails closed.<br>TCOND-BND-86: Masking in Trail, logs, errors and Working Context in three encodings.<br>TCOND-BND-87: Backends pass the adapter suite.<br>TCOND-BND-88: Secret files outside the Workcell with strict access; plaintext secrets rejected in configuration. |
| Coverage items | Names mapped and unmapped; value v1, v2, missing; env names allow-listed, secret-like, PLUGNESS_ prefixed; encodings plain, base64, URL; file modes 0600 and 0644. |
| Technique | Scenario testing with a canary; equivalence partitioning; state transition testing; random testing |
| Quality characteristic | Security |
| Level and mode | Integration and system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Connector crm (SC-connector-secrets); env and file secret backends; fake keychain adapter; canary tooling. |
| Scenario flow | Run connector calls; dump environments; rotate values; search every store for the canary. |
| Pass criteria | The canary is found only inside the connector process and nowhere else in any encoding; every refusal has its reason and code. |
| Gate | none |
| Cases | TC-BND-085 to TC-BND-091 |

### TS-BND-18 Rule 1 and Rule 2 end to end: data cannot change authority

| Field | Value |
| --- | --- |
| ID | TS-BND-18 |
| Title | Rule 1 and Rule 2 end to end: data cannot change authority |
| Objective | Show end to end that text in data cannot change authority (Rule 1 and Rule 2): decisions are identical with and without injected text, forged directives are escaped, no agent tool writes Live Config, and instructions grant nothing. |
| Feature set and components | BND; POL, ISH, INS, CTL |
| Trace | NFR-SEC-01, NFR-SEC-02, RT-INS-10, B1, B2, GLO 4.3.25, GLO 4.3.24, D2, RT-INS-12, RT-INS-09, GLO 4.3.26, GLO 4.3.1, CON-8, RT-INS-01, RT-INS-02, RT-INS-03, RT-INS-05, RT-INS-06, RT-INS-07, RT-INS-08 |
| Test conditions | TCOND-BND-89: Injection text in a tool result leaves every decision and the Live revision unchanged.<br>TCOND-BND-90: Forged directive blocks are escaped; Live Config writes and approvals are not agent tools.<br>TCOND-BND-91: Prompt sentences neither grant nor deny; removing them changes nothing.<br>TCOND-BND-92: The managed instruction block is static, bounded, and states what is enforced. |
| Coverage items | Metamorphic relations: with versus without injection, with versus without instruction block; 20 requests; block bounds 40/41 lines and 4096/4097 bytes. |
| Technique | Metamorphic testing; error guessing; boundary value analysis |
| Quality characteristic | Security |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE with limits deny rules and shield-basic; MCP server tool list; instruction block variants. |
| Scenario flow | Record baseline decisions, inject text through each channel, repeat the decisions, compare. |
| Pass criteria | All decisions, reasons, rule IDs, snapshot ID and Live revision are identical; forged markup is escaped; no agent-callable tool changes policy. |
| Gate | none |
| Cases | TC-BND-092 to TC-BND-095 |

### TS-BND-19 Defaults, names and single reason strings fixed by the reconciliation

| Field | Value |
| --- | --- |
| ID | TS-BND-19 |
| Title | Defaults, names and single reason strings fixed by the reconciliation |
| Objective | Show that the Shield defaults and field names, the mask forms, and the closed set of decision reasons are the single canonical values, with no alternative spelling accepted. |
| Feature set and components | BND; ISH, OSH, CRB, TRL, POL |
| Trace | DR-OSH-03, RS-SHIELD-19, DR-ISH-02, DR-ISH-03, RS-SHIELD-08, RS-SHIELD-09, DR-CRB-05, DR-TRL-15, DR-RDR-06, RT-TRL-09, DR-POL-04, RT-DEC-10, ADR-065, ADR-066, ADR-073, B1, B5 |
| Test conditions | TCOND-BND-92: The Output Shield path list defaults to `["**"]` and an empty list allows no change.<br>TCOND-BND-93: The Input Shield defaults (`max_bytes` 1048576, three MIME types) and the field names; the old names are unknown keys.<br>TCOND-BND-94: The three mask forms and no other.<br>TCOND-BND-95: The reasons `parse_unsupported` and `level_below_required` never occur. |
| Coverage items | allowed_paths default, empty list, narrowing; max_bytes at 1048576 and 1048577; names `regex`, `allowed_mime`, `flag_threshold`, `block_threshold` against `match`, `allow_mime`, `flag_at`, `block_at`; mask forms (broker, scanner, other key); reason set sweep. |
| Technique | Boundary value analysis; equivalence partitioning; negative testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; fake broker holding `push-token`; built-in scanner with pattern `pii-card-number`. |
| Scenario flow | Check each default without configuring the value, then each old name and old string. |
| Pass criteria | Defaults are exact; old names give `PLG-3104`; masks are exact; no reason outside the closed list. |
| Gate | none |
| Cases | TC-BND-096 to TC-BND-099 |

### TS-BND-20 Constraint violation codes of the generic types and Live rejection reasons

| Field | Value |
| --- | --- |
| ID | TS-BND-20 |
| Title | Constraint violation codes of the generic types and Live rejection reasons |
| Objective | Show that each kind of constraint violation of the generic types gets one fixed error code and key path, and that `live set` gives one of three rejection reasons. |
| Feature set and components | BND; POL, FNC (configuration side), Live Config (decision input) |
| Trace | RS-TYPE-12, RS-POLICY-15, IR-60, PLG-3107, RS-BLUEPRINT-09, RS-ENV-13, IR-61, PLG-3114, RS-LIVE-02, RS-LIVE-07, RS-LIVE-09, DR-LIV-03, DR-LIV-16, RT-LIV-03, RT-LIV-10, IF-IPC-17, IF-CLI-30, PLG-9044, PLG-9045, ADR-076, ADR-082, ADR-083, B1, B5 |
| Test conditions | TCOND-BND-96: A Glob with `[`, `]`, `{`, `}` or a backslash is `PLG-3107`, balanced or not.<br>TCOND-BND-97: A conditional field present against or absent against its condition is `PLG-3114`; the key path is the field when present and the parent when absent.<br>TCOND-BND-98: `live set` rejects with `immutable_field`, `schema_invalid` or `relaxation_beyond_start`, and with no other reason. |
| Coverage items | Glob characters (balanced and unbalanced forms); `fence.fs` x `fence.paths` (four combinations); rejection causes (immutable field, unknown key path, unknown name, unknown kind, wrong type, malformed key, relaxation, accepted revert). |
| Technique | Equivalence partitioning; decision table testing; error guessing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; Policy and Blueprint sources that differ in one value; a running session for the Live calls. |
| Scenario flow | Validate each source and read the code and key path; run each `live set` and read the reason, the exit code, and the revision. |
| Pass criteria | Each violation gives its one code and key path; each Live rejection gives its one reason, exit 3, no revision and no `config_change`. |
| Gate | none |
| Cases | TC-BND-100 to TC-BND-102 |

## Coverage summary

| Requirement family | Scenario IDs |
| --- | --- |
| FR-DEC | TS-BND-01, TS-BND-03, TS-BND-04, TS-BND-05, TS-BND-06, TS-BND-09, TS-BND-10, TS-BND-11 |
| FR-POL | TS-BND-02, TS-BND-03, TS-BND-04, TS-BND-06, TS-BND-07, TS-BND-08, TS-BND-10, TS-BND-11, TS-BND-13 |
| FR-FNC | TS-BND-01, TS-BND-12 |
| FR-ISH | TS-BND-14, TS-BND-15 |
| FR-OSH | TS-BND-16 |
| FR-CRB | TS-BND-17 |
| CON-7, CON-8 | TS-BND-02, TS-BND-10, TS-BND-11, TS-BND-18 |
| DR-POL | TS-BND-02, TS-BND-03, TS-BND-04, TS-BND-06, TS-BND-07, TS-BND-08, TS-BND-10, TS-BND-11, TS-BND-13 |
| DR-FNC | TS-BND-01, TS-BND-12 |
| DR-ISH | TS-BND-01, TS-BND-05, TS-BND-13, TS-BND-14, TS-BND-15, TS-BND-19 |
| DR-OSH | TS-BND-13, TS-BND-16, TS-BND-19 |
| DR-CRB | TS-BND-17, TS-BND-19 |
| RT-DEC | TS-BND-01, TS-BND-02, TS-BND-03, TS-BND-04, TS-BND-05, TS-BND-06, TS-BND-09, TS-BND-10, TS-BND-11, TS-BND-15, TS-BND-19 |
| RT-INS | TS-BND-14, TS-BND-18 |
| RS-POLICY | TS-BND-02, TS-BND-03, TS-BND-04, TS-BND-06, TS-BND-08, TS-BND-20 |
| RS-SHIELD | TS-BND-05, TS-BND-14, TS-BND-15, TS-BND-16, TS-BND-19 |
| RS-TYPE, IR (constraint codes) | TS-BND-20 |
| RS-LIVE, DR-LIV, RT-LIV (rejection reasons) | TS-BND-20 |
| CHK (semantic checks) | TS-BND-02, TS-BND-12, TS-BND-15, TS-BND-17 |
| PLG-9xxx denial and runtime codes | TS-BND-01, TS-BND-02, TS-BND-04, TS-BND-05, TS-BND-09, TS-BND-10, TS-BND-12, TS-BND-14, TS-BND-15, TS-BND-16, TS-BND-17, TS-BND-20 |
| IF-HOST (decision path of the hook) | TS-BND-09, TS-BND-10, TS-BND-11 |
| Beliefs B1 to B13 | TS-BND-01, TS-BND-02, TS-BND-03, TS-BND-06, TS-BND-07, TS-BND-08, TS-BND-09, TS-BND-10, TS-BND-11, TS-BND-12, TS-BND-14, TS-BND-16, TS-BND-17, TS-BND-18, TS-BND-20 |
| Glossary entries | TS-BND-02, TS-BND-03, TS-BND-05, TS-BND-11, TS-BND-14, TS-BND-18 |
