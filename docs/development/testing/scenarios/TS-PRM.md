# Test Scenarios: Area PRM (Parameter Catalog: Defaults, Limits, and Boundaries)

This part holds the test scenarios of area PRM. Its cases are in `cases/TC-PRM.md`. The standards, levels, environments, priorities, scenario fields, techniques and rules are those of `Test-Scenarios.md`, Sections 1 to 6.

**Feature set.** The parameter catalog of the IR and resource specification (the rows `RS-PARAM-01` to `RS-PARAM-118`): every default, limit, timeout, count, constant, and fixed name. The scenarios are grouped by the component or mechanism that uses the parameters.

**What each scenario shows.** For every parameter of its group: (1) the default is in force when the setting is omitted, and the result is observable; (2) the value at each limit passes (or is the last accepted value) and the value one beyond it fails with the code and behavior of the requirement (integers: one off; timeouts: clock values, because the decision functions take the clock as input); (3) for a tunable parameter, a change inside the range takes effect at the stated apply point (P1 to P4) and a change beyond the range or beyond the start value is rejected (configuration error, or Live rejection with `PLG-9044`, `PLG-9045`, or `PLG-9046`).

**Priorities.** Parameters that bound security or data safety (parser and IR limits, hook timeout, approval timeout, retention, proxy and connector limits, Shield limits, Trail, Live read retries) are P1. The others are P2, and the observability defaults are P3.

**Reading note.** After the reconciliation of the annexes each default has one value: `approvals.timeout` 15m, `Cache.ttl` 1h, `Budget.spec.waiting_timeout` 1h, cost rounded up per token kind, white space inside a string kept in the cache key. The two Project fields without a catalog row, `control.stop_grace` (10s, immutable, P4) and `approvals.grant_ttl` (10m, free, P1), are tested by TC-PRM-094 and TC-PRM-095 against the field tables.

### TS-PRM-01 Envelope, protocol, and hash constants

| Field | Value |
| --- | --- |
| ID | TS-PRM-01 |
| Title | Envelope, protocol, and hash constants |
| Objective | Show that the fixed identifiers of the catalog (versions, kinds, hash form, canonical JSON, host identifiers, merge values) are accepted at their value and rejected beside it. |
| Feature set and components | PRM; core IR loader, schema generator, snapshot (RBL, RDR) |
| Trace | RS-PARAM-01, RS-PARAM-02, RS-ENV-02, PLG-3101, PLG-3102, PLG-3001, RS-PARAM-03, RS-PARAM-04, RS-EXTENSION-04, IF-FEP-02, PLG-8103, PLG-3106, PLG-3107, RS-PARAM-05, RS-PARAM-117, RS-PARAM-118, RS-LIVE-01, RS-LIVE-04, PLG-3103, RS-PARAM-08, RS-PARAM-09, RS-PARAM-10, IR-24, IR-25 |
| Test conditions | TCOND-PRM-01: apiVersion and irVersion accept exactly one value each.<br>TCOND-PRM-02: frontend protocol and extension protocol accept exactly the integer 1.<br>TCOND-PRM-03: the kind set is 14 kinds plus Extension; the merge annotation set is five values.<br>TCOND-PRM-04: hash string form, file form, and RFC 8785 ordering. |
| Coverage items | Boundary values: `v1alpha1`, `v1alpha2`, `v1`; protocol 0, 1, 2, "1"; 14 kinds + 1 unknown kind; hash upper case versus lower case; key order permutations. |
| Technique | Boundary value analysis; equivalence partitioning; requirements-based testing |
| Quality characteristic | Functional suitability; compatibility |
| Level and mode | Unit and integration; all modes |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project directory with the CFG fixture `IR-BASE`; fake frontend `plugness-frontend-fake`; fixture `all-kinds`; reference implementation of RFC 8785 in the test harness. |
| Scenario flow | 1. Validate IR variants with each version value.<br>2. Run the fake frontend handshake and the extension loader with each protocol value.<br>3. Validate the all-kinds fixture and a fixture with an unknown kind; export the Live Schema.<br>4. Compute snapshot hashes and compare with the reference. |
| Pass criteria | Every accepted value is accepted with exit code 0; every neighbouring value is rejected with the stated `PLG-` code and exit code 3; hash strings match the reference byte for byte. |
| Gate | none |
| Cases | TC-PRM-001 to TC-PRM-004 |

### TS-PRM-02 Names, handles, and path limits

| Field | Value |
| --- | --- |
| ID | TS-PRM-02 |
| Title | Names, handles, and path limits |
| Objective | Show the boundaries of the resource name pattern, the handle pattern, the ProjectPath length, and the Windows reserved names. |
| Feature set and components | PRM; core schema validation (RBL); Domain and Workcell path rules (DOM, WCL, HDL) |
| Trace | RS-PARAM-06, RS-ENV-06, RS-TYPE-01, PLG-3108, RS-PARAM-07, RS-TYPE-03, RS-BLUEPRINT-03, PLG-3107, PLG-6015, RS-PARAM-108, RS-PARAM-113, RS-TYPE-09 |
| Test conditions | TCOND-PRM-05: name length 64 passes, 65 fails; leading hyphen fails.<br>TCOND-PRM-06: handle parts of 64 characters pass, 65 fail.<br>TCOND-PRM-07: ProjectPath of 240 characters passes, 241 fails; reserved names fail with or without extension. |
| Coverage items | Boundary values: name 64/65; handle part 64/65; path 240/241; reserved names COM0, COM1, COM9, COM10, LPT1. |
| Technique | Boundary value analysis; syntax testing |
| Quality characteristic | Functional suitability; portability |
| Level and mode | Unit |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CFG fixture `IR-BASE`; Blueprint `reviewer` with `domains [dom-a]`; Project domain `dom-a`. |
| Scenario flow | Substitute each value into one field of IR-BASE, validate, and compare exit code and code. |
| Pass criteria | Accepted values give exit 0; rejected values give exit 3 with the stated code at the right key path. |
| Gate | none |
| Cases | TC-PRM-005 to TC-PRM-007 |

### TS-PRM-03 Parser, IR, condition, regular expression, and secret-scan limits

| Field | Value |
| --- | --- |
| ID | TS-PRM-03 |
| Title | Parser, IR, condition, regular expression, and secret-scan limits |
| Objective | Show that every size limit that bounds untrusted input has a passing value at the limit and a rejecting value one beyond it, with the stated code. |
| Feature set and components | PRM; core IR loader (RBL, RDR), Policy engine (POL), secret scanner (CRB, ISH) |
| Trace | RS-PARAM-107, IR-12, PLG-3003, RS-PARAM-49, RS-POLICY-25, RS-POLICY-09, RS-POLICY-01, PLG-3107, RS-PARAM-50, RS-TYPE-13, RS-PARAM-109, CHK-6005, PLG-6005 |
| Test conditions | TCOND-PRM-08: IR size, resource count, depth, and input count.<br>TCOND-PRM-09: condition depth, node count, argv tokens, rules per Policy.<br>TCOND-PRM-10: regular expression length, repetition bound, forbidden features, linear time.<br>TCOND-PRM-11: entropy test applies from 20 to 256 characters at 4000 millibits per character. |
| Coverage items | Boundary values: 8388608/8388609 bytes; 2048/2049; 32/33; 4096/4097; depth 8/9; nodes 256/257; tokens 64/65; rules 1024/1025; regex 1024/1025 and 1000/1001; secret length 19/20/256/257. |
| Technique | Boundary value analysis; error guessing; metamorphic testing (linear time) |
| Quality characteristic | Security; performance efficiency |
| Level and mode | Unit |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | CFG fixture `IR-BASE`; generator that pads or nests a document to an exact size, depth, or count. |
| Scenario flow | Generate each document at the limit and at the limit plus one; validate; compare exit code, code, and message. |
| Pass criteria | The limit value passes with exit 0; the value beyond it fails with exit 3 and the code of the row; no partial snapshot is written for a failing run. |
| Gate | none |
| Cases | TC-PRM-008 to TC-PRM-011 |

### TS-PRM-04 Hook timeout and observation fail-open

| Field | Value |
| --- | --- |
| ID | TS-PRM-04 |
| Title | Hook timeout and observation fail-open |
| Objective | Show the default 2 s hook budget, the exact timeout boundary on both sides, the allowed range, the apply point P4, and the fail-closed rule for security events. |
| Feature set and components | PRM; hook binary and Host Adapter (HST), Action Trail (TRL), Policy (POL) |
| Trace | RS-PARAM-11, RS-PROJECT-47, IF-HOST-06, PLG-9001, RS-PROJECT-51, RS-TYPE-06, PLG-9044, PLG-3107, PLG-7006, RS-PARAM-12, RS-PROJECT-48, IF-HOST-07, PLG-3106, ADR-007 |
| Test conditions | TCOND-PRM-12: default `2s` is in force when `hooks` is omitted.<br>TCOND-PRM-13: a decision shorter than the budget returns; a decision of the budget length or longer is denied.<br>TCOND-PRM-14: the value is immutable at run time (P4) and bounded by the host hook timeout at `plan`.<br>TCOND-PRM-15: `observe_fail_open` default false; security events never fail open. |
| Coverage items | Boundary values: decision time 1999, 2000, 2001 ms; explicit 3 s with 2999, 3000 ms; values `1ms`, `0s`, `5s`, `5001ms`; fail_open false/true x event class. |
| Technique | Boundary value analysis; decision table testing (fail_open x event class); state transition testing |
| Quality characteristic | Security; reliability |
| Level and mode | Integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture FX-BASE (BND part) with a fake clock; hook simulator `hook-sim` with an injected decision duration in milliseconds. |
| Scenario flow | Set the injected decision duration; run the hook; compare the output and the Trail record. |
| Pass criteria | Timeouts always deny with `PLG-9001` and reason `hook_timeout`; only observation events may fail open and only when the setting is true. |
| Gate | GATE G0-01 for the plan check only |
| Cases | TC-PRM-012 to TC-PRM-015 |

### TS-PRM-05 Approval timeout and notifier channel

| Field | Value |
| --- | --- |
| ID | TS-PRM-05 |
| Title | Approval timeout and notifier channel |
| Objective | Show that an unanswered approval is denied at exactly the default 15 minutes, that a one-millisecond-earlier answer still counts, that a Live change applies to the next request only, and that the notifier channel default and its conditional target are enforced. |
| Feature set and components | PRM; Human Attach (ATT), Notifier, Live Config (LIV) |
| Trace | RS-PARAM-13, RS-PROJECT-38, DR-ATT-02, PLG-9014, PLG-9042, DR-ATT-06, DR-ATT-05, RS-TYPE-06, PLG-3106, PLG-3107, RS-PARAM-14, RS-PROJECT-39, RS-PROJECT-40, PLG-3114, PLG-3111, RS-PROJECT-54, DR-ATT-11, RT-LDG-24 |
| Test conditions | TCOND-PRM-16: expiry is creation time plus the effective timeout; read on every access.<br>TCOND-PRM-17: a Live change (free, P1) applies from the next request.<br>TCOND-PRM-18: value range of the timeout and the values of `notify`. |
| Coverage items | Boundary values: clock T0+899999 ms, T0+900000 ms, T0+900001 ms; durations `1m`, `0s`, `3651d`; `notify` stdout/file/webhook/sms; `notify_target` absent for `file`; `grant_ttl` clock T0+599999 ms and T0+600000 ms, durations `1ms`, `0ms`, `3651d`. |
| Technique | Boundary value analysis; state transition testing (pending, approved, expired); equivalence partitioning |
| Quality characteristic | Security; reliability |
| Level and mode | Integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE with a policy rule that returns `ask` for `Bash git push`; fake clock `T0 = 1760000000000`; operator token present. |
| Scenario flow | Create an `ask` request at T0; read or answer it at the boundary clock values. |
| Pass criteria | At and after the expiry the request is `expired`, the host receives deny with reason `approval_timeout`, and a late answer is refused. |
| Gate | none |
| Cases | TC-PRM-016 to TC-PRM-019, TC-PRM-095 |

### TS-PRM-06 Retention, payload mode, and Trail record types

| Field | Value |
| --- | --- |
| ID | TS-PRM-06 |
| Title | Retention, payload mode, and Trail record types |
| Objective | Show the default retention values, the rule that the Trail is never kept shorter than the Ledger, the expiry boundary of payloads and session volumes, the three payload modes, and the closed set of Trail record types. |
| Feature set and components | PRM; Action Trail (TRL), Ledger (LDG), Session Volume (SVL) |
| Trace | RS-PARAM-15, RS-PARAM-16, RS-PARAM-17, RS-PARAM-18, RS-PROJECT-43, RS-PROJECT-44, RS-PROJECT-45, RS-PROJECT-46, RS-PROJECT-52, PLG-3115, PLG-3111, RT-TRL-10, DR-TRL-11, NFR-DATA-04, RT-DLG-13, DR-LIV-21, RT-TRL-08, PLG-9044, RS-PARAM-114, RT-TRL-01, DR-TRL-17, PLG-9005 |
| Test conditions | TCOND-PRM-19: defaults 365d, 365d, 30d, `redacted`.<br>TCOND-PRM-20: Trail retention not shorter than Ledger retention.<br>TCOND-PRM-21: expiry removes the payload but keeps the digest and the chain.<br>TCOND-PRM-22: retention fields are immutable at run time.<br>TCOND-PRM-94: the Trail accepts 19 record types plus `cache_hit` and no other. |
| Coverage items | Boundary values: record age 365d minus 1 ms and plus 1 ms; session age 30d minus 1 ms and plus 1 ms; trail 364d against ledger 365d; payload modes full, redacted, hash_only, none. |
| Technique | Boundary value analysis; equivalence partitioning; state transition testing |
| Quality characteristic | Reliability; security |
| Level and mode | Integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE with a fake clock; retention operation callable with a clock value; `trail verify` available. |
| Scenario flow | Write records and sessions at known clock values; run retention at boundary clock values; verify the chain. |
| Pass criteria | Nothing is removed before the period; after the period the payload is null, the digest stays, a `redaction` record exists, and `trail verify` passes. |
| Gate | none |
| Cases | TC-PRM-020 to TC-PRM-024 |

### TS-PRM-07 Workcell, enforcement level, and control defaults

| Field | Value |
| --- | --- |
| ID | TS-PRM-07 |
| Title | Workcell, enforcement level, and control defaults |
| Objective | Show the defaults of the Workcell root and mode, the egress level L1, the level order, and the control command and issuer sets. |
| Feature set and components | PRM; Workcell (WCL), Egress Proxy (EGR), Agent Control (CTL), Run Fingerprint (FPR) |
| Trace | RS-PARAM-19, RS-PARAM-21, RS-PROJECT-06, PLG-3107, RS-PARAM-20, RS-PROJECT-07, PLG-3111, RS-PARAM-22, RS-PARAM-23, RS-PROJECT-15, RS-EGRESS-06, RS-EGRESS-11, CHK-6008, PLG-7002, PLG-6008, RS-PARAM-24, RS-PARAM-25, RS-PROJECT-41, RS-PROJECT-42, PLG-9038, PLG-9039, RS-PROJECT-53, DR-CTL-03, PLG-9044, PLG-3106 |
| Test conditions | TCOND-PRM-23: workcell root default and the fixed path form; root `.` is refused.<br>TCOND-PRM-24: mode `auto` chooses worktree in a git repository and copy elsewhere.<br>TCOND-PRM-25: required level defaults to L1; a measured level below the required level refuses the start.<br>TCOND-PRM-26: five control commands, issuer set `[operator]`. |
| Coverage items | Equivalence partitions: git versus non-git project; levels L0 to L3 required x measured; commands (5 + 1 unknown) x issuers (3); `stop_grace` clock T0+9999 ms and T0+10000 ms, durations `1ms`, `0ms`, `3651d`, and the refused Live change. |
| Technique | Equivalence partitioning; decision table testing; boundary value analysis (level order) |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake Claude host; a git repository fixture and a plain directory fixture; fake clock; operator token. |
| Scenario flow | Start sessions and issue commands; read the workcell directory, the Fingerprint, and the response codes. |
| Pass criteria | Defaults are observable without any setting; wrong values are rejected with the stated codes. |
| Gate | none |
| Cases | TC-PRM-025 to TC-PRM-028, TC-PRM-094 |

### TS-PRM-08 Bundled packs, class presets, shell and write tool sets

| Field | Value |
| --- | --- |
| ID | TS-PRM-08 |
| Title | Bundled packs, class presets, shell and write tool sets |
| Objective | Show the six bundled packs with their versions, the class presets and level of `starter@1`, the operator sub-command denial list, and the two fixed tool sets. |
| Feature set and components | PRM; YAML frontend packs (YF), Rule Builder (RBL), Policy (POL), Fence (FNC) |
| Trace | RS-PARAM-26, RS-PARAM-27, RS-PARAM-28, RS-PACK-01, RS-PACK-11, FR-YML-10, RS-PARAM-29, RS-PACK-07, RS-POLICY-29, FR-YML-11, RS-PARAM-36, RS-BLUEPRINT-11, CHK-6012, PLG-6012, RS-PARAM-37, RS-BLUEPRINT-39, CHK-6001, PLG-6001, PLG-6010 |
| Test conditions | TCOND-PRM-27: six packs at version 1, each valid alone.<br>TCOND-PRM-28: `starter@1` class values and level.<br>TCOND-PRM-29: seven operator sub-command words are denied for three shells.<br>TCOND-PRM-30: shell-class and write-class tool sets drive CHK-6012 and CHK-6001. |
| Coverage items | Pack names (6); class presets (3); sub-command words (7) x shells (3); shell tools (3); write tools (5); manifest extension (1). |
| Technique | Requirements-based testing; equivalence partitioning; combinatorial testing (each-choice) |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | YAML frontend; minimal project per pack; FX-BASE for decisions; local test manifest MAN-EXT that adds the shell tool `shell`. |
| Scenario flow | List packs; validate each alone; read starter values; decide the operator commands; validate Blueprints with each tool. |
| Pass criteria | Values equal the catalog; each denial names the expected rule id; each check reports the expected code. |
| Gate | none |
| Cases | TC-PRM-029 to TC-PRM-032 |

### TS-PRM-09 Blueprint defaults and limits

| Field | Value |
| --- | --- |
| ID | TS-PRM-09 |
| Title | Blueprint defaults and limits |
| Objective | Show the Blueprint defaults, the link depth range and its Live tightening, the instruction size limit, and the web and on_unavailable settings. |
| Feature set and components | PRM; Blueprint (BPT), Fence (FNC), Link (LNK), Web Gate (WEB), Class (CLS) |
| Trace | RS-PARAM-30, RS-PARAM-31, RS-PARAM-32, RS-PARAM-33, RS-PARAM-34, RS-PARAM-35, RS-BLUEPRINT-05, RS-BLUEPRINT-07, RS-BLUEPRINT-13, RS-BLUEPRINT-17, RS-BLUEPRINT-22, RS-BLUEPRINT-37, RS-ENV-12, RS-BLUEPRINT-25, RS-PROJECT-36, RS-LIVE-07, PLG-3107, PLG-5101, PLG-9045, RS-PARAM-46, RS-BLUEPRINT-04, PLG-3105, RS-LIVE-08, PLG-9018, PLG-3111 |
| Test conditions | TCOND-PRM-31: every omitted Blueprint field takes its catalog default.<br>TCOND-PRM-32: link depth 1 to 16, default 2; Project ceiling; Live tighten only.<br>TCOND-PRM-33: instruction size is counted in UTF-8 bytes.<br>TCOND-PRM-34: web default off; relaxing it in a session is refused. |
| Coverage items | Boundary values: max_depth 0/1/2/16/17; ceiling 3 with 4; instructions 0/1/65536/65537 bytes; web off to on and on to off. |
| Technique | Boundary value analysis; equivalence partitioning; state transition testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE; `Blueprint/reviewer` with only `instructions` and `tools [Read]`; FX-BASE for Live steps. |
| Scenario flow | Validate variants and read the snapshot; run Live commands in a session. |
| Pass criteria | Defaults appear in the snapshot with origin layer `default`; boundary values pass; values beyond fail with the stated code. |
| Gate | none |
| Cases | TC-PRM-033 to TC-PRM-036 |

### TS-PRM-10 Decision defaults: default deny and strictness order

| Field | Value |
| --- | --- |
| ID | TS-PRM-10 |
| Title | Decision defaults: default deny and strictness order |
| Objective | Show that no rule means deny, that no field can set an allow default, and that the strictness order is deny over ask over allow in every combination. |
| Feature set and components | PRM; Policy engine (POL), Decision Pipeline (DEC), Input Shield (ISH) |
| Trace | RS-PARAM-47, RS-POLICY-29, FR-POL-01, PLG-9007, PLG-3104, RS-PARAM-48, FR-DEC-03, RS-EXTENSION-10, RS-LIVE-08 |
| Test conditions | TCOND-PRM-35: with no matching rule the decision is deny with reason `no_rule`.<br>TCOND-PRM-36: combinations of two decisions give the stricter one. |
| Coverage items | Decision table: 3 x 3 pairs of decisions (nine columns); empty rule list; unknown field `default`. |
| Technique | Decision table testing; equivalence partitioning |
| Quality characteristic | Security |
| Level and mode | Unit |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE; Policy and extension stubs returning a given decision. |
| Scenario flow | Decide with empty and non-matching rule sets; decide with every pair of decisions from two sources. |
| Pass criteria | No path yields `allow` without an allowing rule; the result of a pair is its maximum under deny > ask > allow. |
| Gate | none |
| Cases | TC-PRM-037 to TC-PRM-038 |

### TS-PRM-11 Check parameters: no-progress, retries, command timeout, exit codes

| Field | Value |
| --- | --- |
| ID | TS-PRM-11 |
| Title | Check parameters: no-progress, retries, command timeout, exit codes |
| Objective | Show the defaults and ranges of the Check, the tightening-only Live change, and the runtime boundaries of the no-progress rule, the repair rounds, the command timeout, and the exit code set. |
| Feature set and components | PRM; Output Check (OCK), Ledger (LDG), Turn loop |
| Trace | RS-PARAM-38, RS-PARAM-39, RS-PARAM-40, RS-PARAM-41, RS-PARAM-42, RS-CHECK-05, RS-CHECK-06, RS-CHECK-07, RS-CHECK-08, RS-CHECK-11, RS-CHECK-09, RS-CHECK-10, PLG-3107, DR-OCK-03, DR-OCK-07, DR-OCK-04, RS-LIVE-07, PLG-9045, RS-PARAM-43, RS-CHECK-14, RS-CHECK-15 |
| Test conditions | TCOND-PRM-37: defaults 3, 4, 2, `5m`, `[0]` and ranges 2 to 1000, 1 to 1000, 0 to 100, 0 to 255.<br>TCOND-PRM-38: the rule fires at the stated count and not one before.<br>TCOND-PRM-39: a command that runs shorter than the timeout passes, longer is `error`.<br>TCOND-PRM-40: three result values only. |
| Coverage items | Boundary values: same_call 1/2/3/1000/1001; idle_turns 0/1/4/1000/1001; retries -1/0/2/100/101; ok_exit 255/256; command 299999/300001 ms. |
| Technique | Boundary value analysis; state transition testing; equivalence partitioning |
| Quality characteristic | Reliability; security |
| Level and mode | Integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE with a Check bound to `Blueprint/reviewer`; fake host; fake clock; workcell with a test command `check.sh`. |
| Scenario flow | Validate ranges; run sessions with scripted tool calls and diffs; run check commands with injected duration and exit code. |
| Pass criteria | Counts and times behave as stated at the boundary; Live changes only tighten; results are `pass`, `fail`, or `error`. |
| Gate | none |
| Cases | TC-PRM-039 to TC-PRM-043 |

### TS-PRM-12 Brief variables and template size

| Field | Value |
| --- | --- |
| ID | TS-PRM-12 |
| Title | Brief variables and template size |
| Objective | Show the four required Brief variables as the default, the failure of each omission, and the template size limit. |
| Feature set and components | PRM; Brief (BRF), Working Context (WKC) |
| Trace | RS-PARAM-44, RS-BRIEF-01, RS-BRIEF-09, PLG-3105, PLG-3107, RS-PARAM-45, RS-BRIEF-04 |
| Test conditions | TCOND-PRM-41: `required` defaults to four names; a template that drops one is refused.<br>TCOND-PRM-42: an instance missing a required value fails the render and the session does not start.<br>TCOND-PRM-43: the template is 1 to 65536 bytes. |
| Coverage items | Boundary values: each of four variables omitted; template 0/1/65536/65537 bytes. |
| Technique | Boundary value analysis; equivalence partitioning |
| Quality characteristic | Functional suitability |
| Level and mode | Unit and integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | IR-BASE plus `Brief/task-brief` (template) and an instance; fake host. |
| Scenario flow | Validate templates; render instances missing one value at a time. |
| Pass criteria | Each omission reports `PLG-3105` with the variable name as key path; sizes obey the limit. |
| Gate | none |
| Cases | TC-PRM-044 to TC-PRM-045 |

### TS-PRM-13 Shield parameters: flag action, size, MIME, paths, thresholds, wrapping

| Field | Value |
| --- | --- |
| ID | TS-PRM-13 |
| Title | Shield parameters: flag action, size, MIME, paths, thresholds, wrapping |
| Objective | Show the Shield defaults, the size and MIME boundaries of the Input Shield, the tightening-only Live changes, the permille scale of classifier thresholds, and the fixed wrapping and directive formats. |
| Feature set and components | PRM; Input Shield (ISH), Output Shield (OSH), Working Context (WKC), Live Config (LIV) |
| Trace | RS-PARAM-51, RS-SHIELD-01, FR-DEC-04, PLG-9020, PLG-3111, RS-PARAM-52, RS-SHIELD-08, DR-ISH-02, PLG-3107, PLG-9045, RS-PARAM-53, RS-PARAM-54, RS-SHIELD-09, RS-SHIELD-19, RS-PARAM-55, RS-TYPE-16, RS-SHIELD-11, RS-SHIELD-12, RS-SHIELD-21, PLG-3115, PLG-6025, PLG-9032, RS-PARAM-56, RS-PARAM-57, RS-SHIELD-23, RS-SHIELD-24, RS-SHIELD-20, DR-ISH-01, DR-WKC-03, PLG-3104 |
| Test conditions | TCOND-PRM-44: `on_flag` defaults to `mark`; ask and deny raise a later write.<br>TCOND-PRM-45: an input item of 1048576 bytes passes and one of 1048577 bytes is blocked.<br>TCOND-PRM-46: default MIME set and default allowed paths; Live may only narrow them.<br>TCOND-PRM-47: thresholds are integers from 0 to 1000; block is not below flag.<br>TCOND-PRM-48: the wrapper and the directive block have a fixed form and cannot be configured. |
| Coverage items | Boundary values: input 1048576/1048577 bytes; range 0/1/134217728/134217729; thresholds -1/0/1000/1001; scores 499/500/899/900/1000; 3 default MIME types + 3 others. |
| Technique | Boundary value analysis; equivalence partitioning; decision table testing |
| Quality characteristic | Security |
| Level and mode | Unit and integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE with Shield `shield-basic`; fake classifier extension; fake host; operator Live commands. |
| Scenario flow | Present inputs and outputs at the boundary; read the Shield result, the wrapper text, and the decision. |
| Pass criteria | Boundary inputs behave as stated; Live changes outside the start range are rejected with `PLG-9045`; the wrapper contains exactly one opening and one closing tag. |
| Gate | none |
| Cases | TC-PRM-046 to TC-PRM-050 |

### TS-PRM-14 Connector parameters: timeout, result limits, types, tool count

| Field | Value |
| --- | --- |
| ID | TS-PRM-14 |
| Title | Connector parameters: timeout, result limits, types, tool count |
| Objective | Show the connector call timeout, the result size and row limits, the five connector types, and the tools-per-connector limit. |
| Feature set and components | PRM; Private Connector (PCN), Credential Broker (CRB) |
| Trace | RS-PARAM-58, RS-CONNECTOR-02, PLG-9029, PLG-3107, RS-PARAM-59, RS-CONNECTOR-09, RS-CONNECTOR-47, DR-PCN-03, PLG-9045, RS-PARAM-60, RS-CONNECTOR-17, PLG-3114, RS-PARAM-61, RS-PARAM-62, RS-CONNECTOR-01, RS-CONNECTOR-04, PLG-3111 |
| Test conditions | TCOND-PRM-49: a call shorter than 30 s returns; a call longer than 30 s fails with `PLG-9029`.<br>TCOND-PRM-50: a result of 1048576 bytes passes; 1048577 bytes is `result_too_large`.<br>TCOND-PRM-51: 100 rows pass; the 101st row is cut with `truncated: true`.<br>TCOND-PRM-52: types are five; 1 to 64 tools per connector. |
| Coverage items | Boundary values: call 29999/30001 ms; result 1048576/1048577 bytes; rows 100/101; range max_rows 0/1/100000/100001; tools 0/1/64/65. |
| Technique | Boundary value analysis; equivalence partitioning |
| Quality characteristic | Security; reliability |
| Level and mode | Integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake clock; sqlite fixture database `people.db` with 150 rows; fake `command` connector with injected duration and output size. |
| Scenario flow | Call tools with injected duration and result sizes; validate range variants. |
| Pass criteria | Boundary results are as stated; no partial data is returned for an oversized result. |
| Gate | none |
| Cases | TC-PRM-051 to TC-PRM-054 |

### TS-PRM-15 Egress proxy limits: ports, sizes, blocked addresses, status, TLS

| Field | Value |
| --- | --- |
| ID | TS-PRM-15 |
| Title | Egress proxy limits: ports, sizes, blocked addresses, status, TLS |
| Objective | Show the default port list, the response and request size limits at their boundaries, the blocked address classes including their edges, the fixed 403 status, and the absence of TLS interception. |
| Feature set and components | PRM; Egress Proxy (EGR), Web Gate (WEB), Action Trail (TRL) |
| Trace | RS-PARAM-63, RS-EGRESS-03, DR-EGR-07, PLG-3107, PLG-9045, RS-PARAM-64, RS-PARAM-65, RS-EGRESS-04, RS-EGRESS-05, RS-PROJECT-27, DR-EGR-09, IF-PRX-08, PLG-5101, RS-PARAM-66, RS-EGRESS-02, RS-EGRESS-07, DR-EGR-06, CHK-6018, PLG-6018, RS-PARAM-67, RS-PARAM-68, RS-EGRESS-08, IF-PRX-09, PLG-3104 |
| Test conditions | TCOND-PRM-53: ports default `[80, 443]`; a CONNECT to another port is refused.<br>TCOND-PRM-54: response 10485760 bytes pass, one more is stopped; request 1048576 pass, one more gets 413.<br>TCOND-PRM-55: edges of the blocked ranges, including 172.15.255.255 and 172.32.0.1 which are not blocked.<br>TCOND-PRM-56: every policy denial is HTTP 403; TLS is relayed without interception. |
| Coverage items | Boundary values: ports 0/1/65535/65536; response 10485760/10485761; request 1048576/1048577; range 0/1/2147483647/2147483648; address edges 172.15.255.255/172.16.0.0/172.31.255.255/172.32.0.0. |
| Technique | Boundary value analysis; equivalence partitioning; error guessing |
| Quality characteristic | Security |
| Level and mode | Integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Egress proxy on a loopback test port; fake upstream; fake DNS table; Egress `web-allow` with `allow ["allowed.example.test"]`; Trail readable. |
| Scenario flow | Send requests through the proxy; read status, body, Trail `egress` records, and the bytes at the upstream. |
| Pass criteria | Allowed requests are relayed; refused requests get the stated status and reason; each request has a Trail record. |
| Gate | none |
| Cases | TC-PRM-055 to TC-PRM-058 |

### TS-PRM-16 Hub limits and message format

| Field | Value |
| --- | --- |
| ID | TS-PRM-16 |
| Title | Hub limits and message format |
| Objective | Show the Hub queue limit and payload limit at their boundaries, their ranges, their free Live change, and the fixed message members and types. |
| Feature set and components | PRM; Agent Hub (HUB), QueueStore |
| Trace | RS-PARAM-69, RS-ROUTES-19, DR-HUB-06, PLG-9031, PLG-3107, RS-PARAM-70, RS-PARAM-71, RS-PARAM-72, RS-ROUTES-20, RS-ROUTES-22, DR-HUB-02, DR-HUB-04 |
| Test conditions | TCOND-PRM-57: the 1001st message of a Domain is refused with backpressure.<br>TCOND-PRM-58: a payload of 65536 bytes is delivered and one of 65537 bytes is dead-lettered.<br>TCOND-PRM-59: six members, six types; anything else is dead-lettered. |
| Coverage items | Boundary values: queue 1000/1001; payload 65536/65537; range queue_limit 0/1/1000000/1000001 and payload 0/1/16777216/16777217; types 6 + 1. |
| Technique | Boundary value analysis; equivalence partitioning |
| Quality characteristic | Reliability; security |
| Level and mode | Integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Routes with `hub.routes [{id: r1, from: "*@dom-a", to: "worker@dom-a"}]`; Domains `dom-a` and `dom-b`; fake clock. |
| Scenario flow | Enqueue messages; read `hub_queue` and `hub_dead` and the sender response. |
| Pass criteria | Boundary messages are accepted or refused as stated; refused messages are not stored in `hub_queue`. |
| Gate | none |
| Cases | TC-PRM-059 to TC-PRM-060 |

### TS-PRM-17 Router priority and no-match action

| Field | Value |
| --- | --- |
| ID | TS-PRM-17 |
| Title | Router priority and no-match action |
| Objective | Show the fixed router priority order and its recorded basis, the default human review when nothing matches, and the alternative `reject`. |
| Feature set and components | PRM; Intent Router (RTR) |
| Trace | RS-PARAM-73, RS-ROUTES-21, RS-ROUTES-08, RS-ROUTES-10, RS-PARAM-74, RS-ROUTES-11, PLG-3111 |
| Test conditions | TCOND-PRM-60: task_type, then keywords, then classification.<br>TCOND-PRM-61: no match with classification off gives `human_review` by default. |
| Coverage items | Equivalence partitions: request with task_type; request with only a keyword; request with neither and classify on; neither and classify off; classifier output outside the enumeration. |
| Technique | Equivalence partitioning; decision table testing |
| Quality characteristic | Functional suitability |
| Level and mode | Integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Routes with `intent.task_types {review: reviewer}`, `keywords [{id: k1, any: ["audit"], blueprint: auditor}]`, `classify {enabled: false}`; fake classifier. |
| Scenario flow | Route requests of each partition; read the chosen Blueprint and the recorded basis. |
| Pass criteria | The first matching priority decides and its basis is recorded; no match follows `on_no_match`. |
| Gate | none |
| Cases | TC-PRM-061 to TC-PRM-062 |

### TS-PRM-18 Budget units, money arithmetic, exhaustion, and waiting timeout

| Field | Value |
| --- | --- |
| ID | TS-PRM-18 |
| Title | Budget units, money arithmetic, exhaustion, and waiting timeout |
| Objective | Show the four budget scopes, integer money with rounding up, the exhaustion boundary, the default action and waiting timeout, the UTC day boundary, and the approval rule for raising a limit. |
| Feature set and components | PRM; Budget Guard (BUD), Ledger (LDG), Live Config (LIV) |
| Trace | RS-PARAM-75, RS-PARAM-79, RS-BUDGET-01, RS-BUDGET-02, RS-BUDGET-05, RS-TYPE-07, DR-BUD-05, PLG-3115, PLG-3107, RS-PARAM-76, RS-BUDGET-16, RS-BUDGET-11, RT-CMP-13, RS-PARAM-77, RS-BUDGET-14, RS-BUDGET-19, DR-BUD-02, DR-BUD-06, RT-CMP-17, PLG-3111, RS-PARAM-78, RS-BUDGET-15, RT-LDG-32, RT-CMP-18, DR-BUD-04, RT-CMP-15, PLG-9046, PLG-9045 |
| Test conditions | TCOND-PRM-62: four scopes; the smallest headroom decides; ties go in the order session, task, domain, day.<br>TCOND-PRM-63: cost is integer micro-USD, rounded up per token kind.<br>TCOND-PRM-64: spending at or above the limit closes the gate; the default action is `waiting`.<br>TCOND-PRM-65: `waiting_timeout` defaults to `1h`.<br>TCOND-PRM-66: the day boundary is UTC. |
| Coverage items | Boundary values: cumulative cost 999/1000/1200 micro-USD against a limit of 1000; waiting 3599999/3600001 ms; clock 23:59:59.999 and 00:00:00.000 UTC; tokens 999999/1000000/1000001 at price 1 micro-USD; amounts with 6 and 7 fractional digits. |
| Technique | Boundary value analysis; equivalence partitioning; state transition testing |
| Quality characteristic | Reliability; functional suitability |
| Level and mode | Unit and integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Budget `b1` with the price table of the OBS fixture `SC-budget-per-review` (model `m-mid`: input 3000000, output 15000000 micro-USD per million tokens; cache prices default to input); fake clock; fake host that reports usage. |
| Scenario flow | Run turns with scripted usage; read the gate, the task state and reason, and the totals. |
| Pass criteria | The gate closes exactly at the limit; costs equal the integer reference; the task state and reason are as stated; no float is used. |
| Gate | none |
| Cases | TC-PRM-063 to TC-PRM-067 |

### TS-PRM-19 Dispatcher: concurrency, lease, heartbeat, and Ledger states

| Field | Value |
| --- | --- |
| ID | TS-PRM-19 |
| Title | Dispatcher: concurrency, lease, heartbeat, and Ledger states |
| Objective | Show the default concurrency slots, the lease expiry boundary, the heartbeat extension by the stored lease, the lease to heartbeat ratio, and the closed set of Ledger states. |
| Feature set and components | PRM; Work Dispatcher (DSC), Ledger (LDG) |
| Trace | RS-PARAM-80, RS-OPERATIONS-02, DR-DSC-06, DR-DSC-04, PLG-9061, PLG-3107, RS-PARAM-81, RS-OPERATIONS-03, RS-OPERATIONS-21, DR-DSC-02, DR-DSC-03, RT-LDG-07, PLG-9044, RS-PARAM-82, RS-OPERATIONS-04, RS-OPERATIONS-19, CHK-6019, PLG-6019, RS-PARAM-90, RT-LDG-05, PLG-9058 |
| Test conditions | TCOND-PRM-67: 4 occupied slots stop the next claim; 3 do not.<br>TCOND-PRM-68: a lease expires when `lease_expires <= clock`.<br>TCOND-PRM-69: lease is at least three times heartbeat.<br>TCOND-PRM-70: ten Ledger states and no other. |
| Coverage items | Boundary values: occupied slots 3/4; lease clock T+599999/T+600000; heartbeat 200s/201s with lease 10m; lease 3m/179s with heartbeat 1m; range max_concurrent 0/1/1024/1025. |
| Technique | Boundary value analysis; equivalence partitioning; state transition testing |
| Quality characteristic | Reliability |
| Level and mode | Integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Ledger on SQLite; fake clock `T = 1760000000000`; tasks created in given states by the test API. |
| Scenario flow | Create tasks in given states; claim; advance the clock; run the sweeper and heartbeat. |
| Pass criteria | Boundary claims, expiries, and extensions behave as stated; wrong ratios and states are rejected. |
| Gate | none |
| Cases | TC-PRM-068 to TC-PRM-071 |

### TS-PRM-20 Scaler: target count, cycle, idle timeout, retries, backoff

| Field | Value |
| --- | --- |
| ID | TS-PRM-20 |
| Title | Scaler: target count, cycle, idle timeout, retries, backoff |
| Objective | Show the integer target formula, the allowed ranges, the evaluation cycle, the idle timeout boundary, the retry limit, and the backoff and jitter values. |
| Feature set and components | PRM; Agent Scaler (SCL), Ledger (LDG), Work Dispatcher (DSC) |
| Trace | RS-PARAM-83, RS-PARAM-84, RS-OPERATIONS-10, RS-OPERATIONS-11, RS-OPERATIONS-18, DR-SCL-01, PLG-3107, RS-PARAM-85, RS-PARAM-86, RS-OPERATIONS-12, RS-OPERATIONS-13, DR-SCL-02, DR-SCL-04, RT-CMP-09, RS-PARAM-87, RS-OPERATIONS-14, DR-SCL-03, RT-CMP-11, RT-REC-03, RS-PARAM-88, RS-PARAM-89, RS-OPERATIONS-15, RS-OPERATIONS-16, RS-OPERATIONS-17, RT-CMP-12, RS-TYPE-16 |
| Test conditions | TCOND-PRM-71: target = min(max, ceil(queue / k)) in integer arithmetic.<br>TCOND-PRM-72: `scale` values are free and apply at P3 (next cycle).<br>TCOND-PRM-73: a session idle longer than 10 minutes is stopped, then requeued after confirmation.<br>TCOND-PRM-74: the third lost attempt fails the task; delays double from 5 s to a cap of 5 minutes. |
| Coverage items | Boundary values: queue 0/1/4/5/100 at defaults; max 0/1/1024/1025; k 0/1/1000/1001; idle 599999/600001 ms; attempt 2/3; retries.max 0/100/101; delay n=1..8; jitter_permille 0/100/1000/1001. |
| Technique | Boundary value analysis; equivalence partitioning; metamorphic testing (replay) |
| Quality characteristic | Reliability; performance efficiency |
| Level and mode | Unit and integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake clock; fake host sessions; Ledger; `Operations/ops` variants. |
| Scenario flow | Evaluate cycles at given clock values; kill sessions; read the Ledger. |
| Pass criteria | Counts and times are as stated; replay with the same clock gives the same `not_before`. |
| Gate | none |
| Cases | TC-PRM-072 to TC-PRM-075 |

### TS-PRM-21 Knowledge chunking, search, and file size

| Field | Value |
| --- | --- |
| ID | TS-PRM-21 |
| Title | Knowledge chunking, search, and file size |
| Objective | Show the chunk size and overlap defaults with a line-range vector, the search defaults, the ranges, and the file size limit. |
| Feature set and components | PRM; Knowledge Index (KIX) |
| Trace | RS-PARAM-91, RS-KNOWLEDGE-06, RS-KNOWLEDGE-07, RS-KNOWLEDGE-08, DR-KIX-06, PLG-3107, RS-PARAM-92, RS-KNOWLEDGE-10, RS-KNOWLEDGE-11, RS-KNOWLEDGE-12, RS-KNOWLEDGE-13, DR-KIX-02, PLG-6024, RS-PARAM-93, RS-KNOWLEDGE-15, RS-KNOWLEDGE-18 |
| Test conditions | TCOND-PRM-75: 40-line chunks with 5 lines of overlap.<br>TCOND-PRM-76: top_k 5, keyword mode, min_score 0, snippet 800 characters.<br>TCOND-PRM-77: files above 1048576 bytes are skipped and reported. |
| Coverage items | Boundary values: max_lines 0/1/2000/2001; overlap 0/9/10 with max_lines 10 and 100/101; top_k 0/1/50/51; snippet 0/1/10000/10001; min_score 1000/1001; file 1048576/1048577 bytes. |
| Technique | Boundary value analysis; equivalence partitioning |
| Quality characteristic | Functional suitability |
| Level and mode | Integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project with `docs/` files; `Knowledge/k1` with one source `docs/**/*.md`; SQLite FTS5 index. |
| Scenario flow | Build the index; search; read chunks and results. |
| Pass criteria | Chunk ranges equal the vector; result counts and snippets obey the defaults; out-of-range values are rejected. |
| Gate | none |
| Cases | TC-PRM-076 to TC-PRM-078 |

### TS-PRM-22 Cache lifetime, size, and key

| Field | Value |
| --- | --- |
| ID | TS-PRM-22 |
| Title | Cache lifetime, size, and key |
| Objective | Show the cache TTL boundary, its free P3 change, the entry bound, and the cache key rule with its normalization. |
| Feature set and components | PRM; Result Cache (RCH) |
| Trace | RS-PARAM-94, RS-CACHE-02, DR-RCH-04, RT-CMP-25, PLG-3107, RS-PARAM-95, RS-CACHE-04, RS-PARAM-96, RS-CACHE-05, DR-RCH-01, DR-RCH-05, RT-CMP-22 |
| Test conditions | TCOND-PRM-78: an entry lives for 1 hour by default.<br>TCOND-PRM-79: at most 10000 entries.<br>TCOND-PRM-80: the key is the SHA-256 of the canonical JSON of four values after input normalization. |
| Coverage items | Boundary values: lookup at 3599999/3600001 ms; TTL change to 1s; max_entries 0/1/10000000/10000001; key vectors. |
| Technique | Boundary value analysis; metamorphic testing (equal keys for equal normalized input) |
| Quality characteristic | Performance efficiency; functional suitability |
| Level and mode | Unit and integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Read-only Blueprint `reviewer` with `Cache/c1`; fake clock; reference key function. |
| Scenario flow | Store and look up at clock values; compute keys for input pairs. |
| Pass criteria | Hits and misses follow the clock; equal normalized inputs give equal keys. |
| Gate | none |
| Cases | TC-PRM-079 to TC-PRM-081 |

### TS-PRM-23 Watch export and alarm defaults, metric groups

| Field | Value |
| --- | --- |
| ID | TS-PRM-23 |
| Title | Watch export and alarm defaults, metric groups |
| Objective | Show that export is off by default and opens no connection, the export interval and alarm window defaults, and the five metric groups. |
| Feature set and components | PRM; Agent Watch (WCH), Notifier |
| Trace | RS-PARAM-97, RS-PARAM-98, RS-WATCH-01, RS-WATCH-03, RS-WATCH-05, RS-WATCH-16, PLG-3105, PLG-9044, RS-PARAM-99, RS-WATCH-11, RS-WATCH-14, DR-WCH-04 |
| Test conditions | TCOND-PRM-81: with the defaults no byte leaves the machine.<br>TCOND-PRM-82: interval `1m` and window `5m`.<br>TCOND-PRM-83: five metric groups with three labels. |
| Coverage items | Boundary values: export clock T+59999/T+60000; window default; enabled without endpoint. |
| Technique | Equivalence partitioning; boundary value analysis |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration |
| Priority | P3 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake OTLP collector on a loopback port; network monitor; fake clock; `Watch/main`. |
| Scenario flow | Run a session with and without export; count connections and exports; read metric samples. |
| Pass criteria | No connection when disabled; exports at the interval; five groups present. |
| Gate | none |
| Cases | TC-PRM-082 to TC-PRM-083 |

### TS-PRM-24 Extension mode, timeout, and start-up timeout

| Field | Value |
| --- | --- |
| ID | TS-PRM-24 |
| Title | Extension mode, timeout, and start-up timeout |
| Objective | Show the default extension mode, the required per-call timeout with its deny on expiry, and the resident start-up timeout. |
| Feature set and components | PRM; Extension loader, Policy (POL), Output Check (OCK) |
| Trace | RS-PARAM-100, RS-EXTENSION-05, PLG-3111, RS-PARAM-101, RS-EXTENSION-03, RS-EXTENSION-11, PLG-3105, PLG-3107, PLG-9006, RS-PARAM-102, RS-EXTENSION-09, PLG-3114 |
| Test conditions | TCOND-PRM-84: `mode` defaults to `command`.<br>TCOND-PRM-85: `timeout` has no default; a call longer than it is denied.<br>TCOND-PRM-86: `startup_timeout` defaults to `5s` for `resident` only. |
| Coverage items | Boundary values: extension answer at 499/501 ms with timeout 500ms; first answer at 4999/5001 ms. |
| Technique | Boundary value analysis; equivalence partitioning |
| Quality characteristic | Security; reliability |
| Level and mode | Integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake extension executable with an injected answer delay; fake clock; FX-BASE. |
| Scenario flow | Call the extension with injected delays; read the decision and the process table. |
| Pass criteria | A late or missing answer is `deny` with reason `extension:<name>`; defaults are as stated. |
| Gate | none |
| Cases | TC-PRM-084 to TC-PRM-086 |

### TS-PRM-25 Backends, state layout, generated blocks, and fingerprint input

| Field | Value |
| --- | --- |
| ID | TS-PRM-25 |
| Title | Backends, state layout, generated blocks, and fingerprint input |
| Objective | Show the twelve backend keys and their built-in defaults, the fixed state paths, the managed block markers, the instruction block limits, the Fingerprint brief hash, and the performance target values. |
| Feature set and components | PRM; Storage backends, Host Adapter (HST), Run Fingerprint (FPR), core |
| Trace | RS-PARAM-103, RS-PARAM-104, RS-PARAM-111, RS-PROJECT-12, PLG-3104, RS-PARAM-105, RS-PARAM-112, IF-HOST-51, PLG-7009, RS-PARAM-116, IR-56, IR-40, RS-BRIEF-12, RS-BRIEF-13, RS-PARAM-106, NFR-PERF-01, NFR-PERF-02, NFR-PERF-03 |
| Test conditions | TCOND-PRM-87: exactly twelve backend keys; built-in defaults need no option.<br>TCOND-PRM-88: state files are created at the stated paths.<br>TCOND-PRM-89: managed block markers; warning above 75 percent of the host limit.<br>TCOND-PRM-90: `brief_hash` follows the stated formula. |
| Coverage items | Boundary values: instruction block 6144/6145 bytes against a limit of 8192; 40/41 lines; backend keys 12 + 1 unknown. |
| Technique | Equivalence partitioning; boundary value analysis; requirements-based testing |
| Quality characteristic | Portability; maintainability; performance efficiency |
| Level and mode | Integration |
| Priority | P2 |
| Environment | ENV-1, ENV-2; the performance case ENV-5 |
| Preconditions | Empty project; MAN-A (instruction size limit `8192`); fake hosts; hash tool. |
| Scenario flow | Apply and run a session; list files; read generated files; compute hashes. |
| Pass criteria | Paths, markers, and hashes are exactly as stated. |
| Gate | none |
| Cases | TC-PRM-087 to TC-PRM-090 |

### TS-PRM-26 Bounded retries and single definition of defaults

| Field | Value |
| --- | --- |
| ID | TS-PRM-26 |
| Title | Bounded retries and single definition of defaults |
| Objective | Show the bound of three retries within 20 ms for Live reads and the three re-reads of the Reader, and that frontends carry no default of the core. |
| Feature set and components | PRM; Live Config (LIV), Reader (RDR), frontends (YF, OF), core |
| Trace | RS-PARAM-110, FR-DEC-07, RT-LIV-19, PLG-9057, FR-RDR-10, DR-RDR-17, PLG-9056, RS-PARAM-115, RS-ENV-12, YF-MRG-02, OF-PRJ-03 |
| Test conditions | TCOND-PRM-91: a Live read that fails four times in a row denies; one that succeeds at the third retry within 20 ms is used.<br>TCOND-PRM-92: a Reader `latest` read gives up after three re-reads.<br>TCOND-PRM-93: defaults exist only in the core. |
| Coverage items | Boundary values: Live success at retry 3 / failure at retry 4; success at 19 ms / 21 ms; Reader source stable after 2 changes / changing for 4 reads. |
| Technique | Boundary value analysis; inspection |
| Quality characteristic | Reliability; maintainability |
| Level and mode | Integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FX-BASE with a Live deny rule for `Bash git status`; failpoint `live.read.fail` with a count; fake clock; Reader fixture R-SNAP and a source file that a harness changes on each read. |
| Scenario flow | Inject read failures with counts and delays; read the decision; change the source during Reader reads. |
| Pass criteria | Boundaries behave as stated; the default scan finds no default in a frontend. |
| Gate | none |
| Cases | TC-PRM-091 to TC-PRM-093 |

## Coverage summary: parameter group to scenarios

Every row `RS-PARAM-01` to `RS-PARAM-118` of the parameter catalog is in the Trace of at least one case of this part or of another area part. The table lists the rows that the cases of this part cover, by group.

| Parameter group | Parameter rows | Scenario | Cases |
| --- | --- | --- | --- |
| Envelope, protocol, and hash constants | RS-PARAM-01, RS-PARAM-02, RS-PARAM-03, RS-PARAM-04, RS-PARAM-05, RS-PARAM-08, RS-PARAM-09, RS-PARAM-10, RS-PARAM-117, RS-PARAM-118 | TS-PRM-01 | TC-PRM-001 to TC-PRM-004 |
| Names, handles, and path limits | RS-PARAM-06, RS-PARAM-07, RS-PARAM-108, RS-PARAM-113 | TS-PRM-02 | TC-PRM-005 to TC-PRM-007 |
| Parser, IR, condition, regular expression, and secret-scan limits | RS-PARAM-107, RS-PARAM-109, RS-PARAM-49, RS-PARAM-50 | TS-PRM-03 | TC-PRM-008 to TC-PRM-011 |
| Hook timeout and observation fail-open | RS-PARAM-11, RS-PARAM-12 | TS-PRM-04 | TC-PRM-012 to TC-PRM-015 |
| Approval timeout and notifier channel | RS-PARAM-13, RS-PARAM-14 (and the field `approvals.grant_ttl`, RS-PROJECT-54) | TS-PRM-05 | TC-PRM-016 to TC-PRM-019, TC-PRM-095 |
| Retention, payload mode, and Trail record types | RS-PARAM-114, RS-PARAM-15, RS-PARAM-16, RS-PARAM-17, RS-PARAM-18 | TS-PRM-06 | TC-PRM-020 to TC-PRM-024 |
| Workcell, enforcement level, and control defaults | RS-PARAM-19, RS-PARAM-20, RS-PARAM-21, RS-PARAM-22, RS-PARAM-23, RS-PARAM-24, RS-PARAM-25 (and the field `control.stop_grace`, RS-PROJECT-53) | TS-PRM-07 | TC-PRM-025 to TC-PRM-028, TC-PRM-094 |
| Bundled packs, class presets, shell and write tool sets | RS-PARAM-26, RS-PARAM-27, RS-PARAM-28, RS-PARAM-29, RS-PARAM-36, RS-PARAM-37 | TS-PRM-08 | TC-PRM-029 to TC-PRM-032 |
| Blueprint defaults and limits | RS-PARAM-30, RS-PARAM-31, RS-PARAM-32, RS-PARAM-33, RS-PARAM-34, RS-PARAM-35, RS-PARAM-46 | TS-PRM-09 | TC-PRM-033 to TC-PRM-036 |
| Decision defaults: default deny and strictness order | RS-PARAM-47, RS-PARAM-48 | TS-PRM-10 | TC-PRM-037 to TC-PRM-038 |
| Check parameters: no-progress, retries, command timeout, exit codes | RS-PARAM-38, RS-PARAM-39, RS-PARAM-40, RS-PARAM-41, RS-PARAM-42, RS-PARAM-43 | TS-PRM-11 | TC-PRM-039 to TC-PRM-043 |
| Brief variables and template size | RS-PARAM-44, RS-PARAM-45 | TS-PRM-12 | TC-PRM-044 to TC-PRM-045 |
| Shield parameters: flag action, size, MIME, paths, thresholds, wrapping | RS-PARAM-51, RS-PARAM-52, RS-PARAM-53, RS-PARAM-54, RS-PARAM-55, RS-PARAM-56, RS-PARAM-57 | TS-PRM-13 | TC-PRM-046 to TC-PRM-050 |
| Connector parameters: timeout, result limits, types, tool count | RS-PARAM-58, RS-PARAM-59, RS-PARAM-60, RS-PARAM-61, RS-PARAM-62 | TS-PRM-14 | TC-PRM-051 to TC-PRM-054 |
| Egress proxy limits: ports, sizes, blocked addresses, status, TLS | RS-PARAM-63, RS-PARAM-64, RS-PARAM-65, RS-PARAM-66, RS-PARAM-67, RS-PARAM-68 | TS-PRM-15 | TC-PRM-055 to TC-PRM-058 |
| Hub limits and message format | RS-PARAM-69, RS-PARAM-70, RS-PARAM-71, RS-PARAM-72 | TS-PRM-16 | TC-PRM-059 to TC-PRM-060 |
| Router priority and no-match action | RS-PARAM-73, RS-PARAM-74 | TS-PRM-17 | TC-PRM-061 to TC-PRM-062 |
| Budget units, money arithmetic, exhaustion, and waiting timeout | RS-PARAM-75, RS-PARAM-76, RS-PARAM-77, RS-PARAM-78, RS-PARAM-79 | TS-PRM-18 | TC-PRM-063 to TC-PRM-067 |
| Dispatcher: concurrency, lease, heartbeat, and Ledger states | RS-PARAM-80, RS-PARAM-81, RS-PARAM-82, RS-PARAM-90 | TS-PRM-19 | TC-PRM-068 to TC-PRM-071 |
| Scaler: target count, cycle, idle timeout, retries, backoff | RS-PARAM-83, RS-PARAM-84, RS-PARAM-85, RS-PARAM-86, RS-PARAM-87, RS-PARAM-88, RS-PARAM-89 | TS-PRM-20 | TC-PRM-072 to TC-PRM-075 |
| Knowledge chunking, search, and file size | RS-PARAM-91, RS-PARAM-92, RS-PARAM-93 | TS-PRM-21 | TC-PRM-076 to TC-PRM-078 |
| Cache lifetime, size, and key | RS-PARAM-94, RS-PARAM-95, RS-PARAM-96 | TS-PRM-22 | TC-PRM-079 to TC-PRM-081 |
| Watch export and alarm defaults, metric groups | RS-PARAM-97, RS-PARAM-98, RS-PARAM-99 | TS-PRM-23 | TC-PRM-082 to TC-PRM-083 |
| Extension mode, timeout, and start-up timeout | RS-PARAM-100, RS-PARAM-101, RS-PARAM-102 | TS-PRM-24 | TC-PRM-084 to TC-PRM-086 |
| Backends, state layout, generated blocks, and fingerprint input | RS-PARAM-103, RS-PARAM-104, RS-PARAM-105, RS-PARAM-106, RS-PARAM-111, RS-PARAM-112, RS-PARAM-116 | TS-PRM-25 | TC-PRM-087 to TC-PRM-090 |
| Bounded retries and single definition of defaults | RS-PARAM-110, RS-PARAM-115 | TS-PRM-26 | TC-PRM-091 to TC-PRM-093 |

Rows covered by this part: 118 of 118. Counts: 26 scenarios, 95 cases.
