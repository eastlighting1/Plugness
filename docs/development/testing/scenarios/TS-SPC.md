# Plugness Test Scenarios: Area SPC (Space and Relations)

This part of the Test Design Specification covers the feature set SPC: Agent Domain (DOM), Workcell (WCL), Tool Port (TPT), Agent Handle (HDL), Dispatch Table (DSP), Web Gate (WEB), Egress Proxy (EGR), Private Connector (PCN), Agent Link (LNK), and Agent Hub (HUB). The requirement families are FR-DOM, FR-WCL, FR-TPT, FR-HDL, FR-DSP, FR-WEB, FR-EGR, FR-PCN, FR-LNK, FR-HUB and the matching DR rows of the ten components. The annexes used are A1 (component requirements), B (Blueprint, Connector, Egress, Routes fields and the semantic checks and error codes), C (proxy and connector gateway interface, MCP tools, CLI), E (decision stages, ledger and queue tables, recovery rules), and F (fixtures, fake hosts, fault points). The fields and rules are those of `Test-Scenarios.md` Sections 5 and 6. The cases are in `Implement/docs/development/testing/cases/TC-SPC.md`.

### TS-SPC-01 Domain required, declared, well-formed, and non-overlapping

| Field | Value |
| --- | --- |
| ID | TS-SPC-01 |
| Title | Domain required, declared, well-formed, and non-overlapping |
| Objective | Show that a session cannot start without a declared Domain, that Domain IDs follow one character set and length limit, and that default and overlapping Domain declarations are checked at configuration time. |
| Feature set and components | SPC: DOM |
| Trace | FR-DOM-01, DR-DOM-01, B5, RT-SES-02, PLG-4004, DR-DOM-07, PLG-3107, FR-DOM-05, DR-DOM-08, YF-MRG-18, PLG-6027, DR-DOM-09, CHK-6011, PLG-6011, YF-ENV-21, PLG-3110, IR-58, ADR-082 |
| Test conditions | TCOND-SPC-01a: Domain argument absent or undeclared stops the start before any resource exists.<br>TCOND-SPC-01b: Domain ID syntax at the length limits.<br>TCOND-SPC-01c: Default Domain field: zero, one, two defaults.<br>TCOND-SPC-01d: Overlapping Domain paths and monorepo compilation. |
| Coverage items | Partitions: absent, undeclared, declared; boundary values 64 and 65 characters; default count 0, 1, 2; codes PLG-4004, PLG-3107, PLG-6027, PLG-6011. |
| Technique | Equivalence partitioning; boundary value analysis; requirements-based testing |
| Quality characteristic | Functional suitability |
| Level and mode | Integration, unit; LC/CC, LC/CX (start), all (compile) |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project fixtures with the Domains named in the cases; fake-claude; a git fixture repository; empty Ledger. |
| Scenario flow | Start sessions with missing and undeclared Domains and confirm that nothing is created; validate Domain IDs at 64 and 65 characters; validate default markers; compile monorepo Domains and overlapping paths. |
| Pass criteria | Every refusal carries its code and creates no task, workcell, or session record; valid IDs and one default pass; overlapping paths give PLG-6011. |
| Gate | none |
| Cases | TC-SPC-001 to TC-SPC-005 |

### TS-SPC-02 Domain isolation in decision, records, and storage

| Field | Value |
| --- | --- |
| ID | TS-SPC-02 |
| Title | Domain isolation in decision, records, and storage |
| Objective | Show that a request Domain different from the target Domain is denied first after the stop flag, that every resource and every storage call carries a Domain, and that a running session cannot change its Domain. |
| Feature set and components | SPC: DOM |
| Trace | FR-DOM-03, DR-DOM-03, RT-DEC-02, RT-DEC-03, RT-DEC-04, B1, B5, DR-DOM-10, PLG-9005, B8, FR-DOM-02, DR-DOM-02, FR-DOM-04, DR-DOM-05, PLG-9022, DR-DOM-04, RT-SES-19, PLG-9023, ADR-076, ADR-083 |
| Test conditions | TCOND-SPC-02a: Stage order: stop flag, then Domain, with no later rule evaluated.<br>TCOND-SPC-02b: The denial is recorded in the request Domain's chain only, and a Trail failure still denies.<br>TCOND-SPC-02c: Every resource type carries the creating session's Domain.<br>TCOND-SPC-02d: Storage cannot be called, or written, without a Domain.<br>TCOND-SPC-02e: The session Domain is immutable. |
| Coverage items | Decision stages 0 and 1; resource types workcell, Trail, Ledger, artifact, cache, queue; code PLG-9022, PLG-9023, PLG-9005; reason domain_mismatch, stopped. |
| Technique | Decision table testing; random testing; error guessing; state transition testing |
| Quality characteristic | Security |
| Level and mode | Unit, integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Two Domains with separate Trail chains; a Policy rule that allows the tool in question; Rust workspace with Node and Python bindings. |
| Scenario flow | Decide cross-Domain calls with and without the stop flag; read the Trail chains; create resources in two Domains; call storage without a Domain; try to change the Domain of a running session. |
| Pass criteria | deny/domain_mismatch lists only stages 0 and 1; all rows and keys carry the right Domain; calls without Domain fail to compile or raise errors; the change request is rejected. |
| Gate | none |
| Cases | TC-SPC-006 to TC-SPC-010 |

### TS-SPC-03 Headless Domain resolution

| Field | Value |
| --- | --- |
| ID | TS-SPC-03 |
| Title | Headless Domain resolution |
| Objective | Show that a host-started session gets its Domain from a fixed order of sources, that the Project default is used when no hint exists, and that every call is denied when no Domain can be determined. |
| Feature set and components | SPC: DOM |
| Trace | FR-DOM-05, DR-DOM-06, PLG-9021, CON-8, B5, DR-DOM-08, DR-DOM-01, IF-HOST-09, RT-SES-02, PLG-4004 |
| Test conditions | TCOND-SPC-03a: No hint and no default: deny all, reason domain_undetermined.<br>TCOND-SPC-03b: Order of sources: environment, launcher, working directory, default.<br>TCOND-SPC-03c: Attach with an undeclared Domain is denied. |
| Coverage items | Four resolution sources; default present or absent; code PLG-9021, PLG-4004. |
| Technique | Decision table testing; equivalence partitioning |
| Quality characteristic | Security |
| Level and mode | Integration; HL/CC, HL/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Headless fake host; Project with several Domains and path mappings. |
| Scenario flow | Send hook calls with no hint and no default; set the four sources one by one; attach with an undeclared Domain. |
| Pass criteria | Denials carry reason domain_undetermined or PLG-4004; resolution follows the stated order. |
| Gate | none |
| Cases | TC-SPC-011 to TC-SPC-013 |

### TS-SPC-04 Workcell creation: path, mode, permissions, and reuse

| Field | Value |
| --- | --- |
| ID | TS-SPC-04 |
| Title | Workcell creation: path, mode, permissions, and reuse |
| Objective | Show that the workcell has the fixed path, is a worktree at the resolved base commit or a recorded copy, is owner-only, and is reused only when the base commit matches. |
| Feature set and components | SPC: WCL |
| Trace | FR-WCL-01, DR-WCL-01, DR-WCL-07, RT-SES-08, PLG-8401, FR-WCL-02, DR-WCL-02, DR-WCL-03, AS-2, DR-WCL-08, FR-WCL-04, RT-REC-03 |
| Test conditions | TCOND-SPC-04a: Path is root, Domain, task, and only that tree is created.<br>TCOND-SPC-04b: Worktree at a resolved 40-character commit.<br>TCOND-SPC-04c: Copy mode for non-git targets and when git is missing; forced worktree fails.<br>TCOND-SPC-04d: Retry reuses the workcell when the base commit equals the stored one. |
| Coverage items | Modes worktree, copy, auto; base commit HEAD, HEAD~1, unresolvable; code PLG-8401; Fingerprint field workcell_mode. |
| Technique | Equivalence partitioning; state transition testing |
| Quality characteristic | Functional suitability |
| Level and mode | Integration; all modes that create a workcell |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Git fixture with three commits; plain directory fixture; Linux and Windows file systems. |
| Scenario flow | Start sessions in git and non-git targets, read the path, permissions, commit, and Fingerprint; re-claim a task after a lost attempt with equal and different base commits. |
| Pass criteria | Path, commit, mode, and permissions are as stated; mismatches fail with PLG-8401 and delete nothing. |
| Gate | none |
| Cases | TC-SPC-014 to TC-SPC-017 |

### TS-SPC-05 Workcell cleanup order and failure

| Field | Value |
| --- | --- |
| ID | TS-SPC-05 |
| Title | Workcell cleanup order and failure |
| Objective | Show that the diff is saved before the workcell is deleted, that a failed save keeps the workcell, and that cleanup holds for every end path and waits during checking. |
| Feature set and components | SPC: WCL |
| Trace | FR-WCL-03, DR-WCL-04, RT-SES-17, B8, PLG-8402, DR-WCL-10, RT-SES-18 |
| Test conditions | TCOND-SPC-05a: Save, checksum, then delete in that order.<br>TCOND-SPC-05b: A save fault keeps the workcell and reports PLG-8402.<br>TCOND-SPC-05c: Failed, cancelled, empty-diff, and checking cases. |
| Coverage items | End states done, failed, cancelled; checking; fault point on the artifact write; code PLG-8402. |
| Technique | Scenario testing; fault injection; state transition testing |
| Quality characteristic | Reliability |
| Level and mode | Integration; all modes that create a workcell |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake Artifact Store and file system with an ordered event log; tasks in the stated states. |
| Scenario flow | Finish sessions in several end states, inject the write fault, and read the event log, the Trail, and the directory. |
| Pass criteria | The event order is put, checksum, delete; the directory stays after a fault; a zero-length diff is stored for no changes. |
| Gate | none |
| Cases | TC-SPC-018 to TC-SPC-020 |

### TS-SPC-06 Workcell path validation and immutability

| Field | Value |
| --- | --- |
| ID | TS-SPC-06 |
| Title | Workcell path validation and immutability |
| Objective | Show that traversal, links, junctions, reserved names, and over-long paths are rejected, and that the workcell path and base commit cannot change. |
| Feature set and components | SPC: WCL |
| Trace | FR-WCL-05, DR-WCL-06, NFR-PORT-02, PLG-9017, PLG-8401, DR-WCL-09, FR-WCL-04, DR-WCL-05, RT-SES-19, PLG-9023, ADR-076, ADR-083 |
| Test conditions | TCOND-SPC-06a: Parent traversal and malformed names.<br>TCOND-SPC-06b: Symbolic links and junctions leaving the root.<br>TCOND-SPC-06c: Reserved device names with near-miss names.<br>TCOND-SPC-06d: Windows root length 120 and 121.<br>TCOND-SPC-06e: Immutability of path, mode, and base commit. |
| Coverage items | Names and links by class; boundary values COM9/COM10 and 120/121 characters; random paths; code PLG-9017, PLG-8401, PLG-9023. |
| Technique | Error guessing; boundary value analysis; random testing |
| Quality characteristic | Security |
| Level and mode | Unit, integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Running session with a workcell root; links created in the workcell; Windows machine for junction and length cases. |
| Scenario flow | Use the attack names as file targets and task ids; create links; try reserved names; set root lengths; request changes of path and commit. |
| Pass criteria | Every path outside the root or with a reserved name is rejected with PLG-9017 or PLG-8401 without panic; near-miss names are accepted; changes are rejected. |
| Gate | none |
| Cases | TC-SPC-021 to TC-SPC-025 |

### TS-SPC-07 Tool Port declaration and start-time comparison

| Field | Value |
| --- | --- |
| ID | TS-SPC-07 |
| Title | Tool Port declaration and start-time comparison |
| Objective | Show that tool lists are explicit, that the effective Port is computed from the Blueprint, and that any difference between the loaded and the declared tools stops the session. |
| Feature set and components | SPC: TPT |
| Trace | FR-TPT-01, DR-TPT-01, CHK-6002, PLG-6002, RS-BLUEPRINT-06, B5, DR-TPT-06, DR-TPT-07, IF-MCP-03, IF-MCP-04, PLG-6028, PLG-5101, FR-TPT-02, DR-TPT-02, RT-LDG-06, DR-TPT-08, PLG-8403, RT-LDG-23, B4 |
| Test conditions | TCOND-SPC-07a: Wildcard entries rejected, exact names accepted.<br>TCOND-SPC-07b: Effective Port with and without delegation and knowledge; Project limit.<br>TCOND-SPC-07c: Loaded list equal, extra, missing, absent; timeout boundary.<br>TCOND-SPC-07d: Real hosts detect an added host tool. |
| Coverage items | Wildcard characters * ? [ ] { }; list outcomes equal, extra, missing, absent; boundary 29999 and 30001 ms; code PLG-6002, PLG-6028, PLG-5101, PLG-8403. |
| Technique | Equivalence partitioning; boundary value analysis; decision table testing |
| Quality characteristic | Security |
| Level and mode | Unit, integration, acceptance; LC/CC, LC/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | fake-claude tool-list script; Blueprints named in the cases; real hosts for the last case. |
| Scenario flow | Validate lists, compute the Port, run starts with each reported list and with no report, then repeat on real hosts. |
| Pass criteria | Wildcards give PLG-6002; equal sets run; a difference or missing report fails the task with PLG-8403 or tool_list_timeout and a host_event record. |
| Gate | none |
| Cases | TC-SPC-026 to TC-SPC-031 |

### TS-SPC-08 Tool Port at run time and the Codex configuration directory

| Field | Value |
| --- | --- |
| ID | TS-SPC-08 |
| Title | Tool Port at run time and the Codex configuration directory |
| Objective | Show that the tool list is fixed during a session, that tools are switched off only by Policy tightening, that headless calls outside the Port are denied, and that Codex sessions ignore user-global settings. |
| Feature set and components | SPC: TPT |
| Trace | FR-TPT-05, DR-TPT-05, PLG-9016, B5, FR-TPT-04, DR-TPT-04, FR-TPT-02, DR-TPT-02, PLG-8403, B1, FR-TPT-03, DR-TPT-03, PLG-8404, RT-LDG-23, ADR-076, ADR-083 |
| Test conditions | TCOND-SPC-08a: Headless denial of unlisted tools with exact name comparison.<br>TCOND-SPC-08b: Immutable list; Policy tightening at the next decision.<br>TCOND-SPC-08c: Headless mismatch denies every call.<br>TCOND-SPC-08d: Dedicated configuration directory under each closure plan.<br>TCOND-SPC-08e: Directory failure stops the start. |
| Coverage items | In Port, outside, wrong case; closure plans A, B, C for the configuration directory; code PLG-9016, PLG-8403, PLG-8404. |
| Technique | Equivalence partitioning; state transition testing; scenario testing |
| Quality characteristic | Security |
| Level and mode | Integration; HL/CC, LC/CX, HL/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Headless fake host; fake-codex with a sentinel user-global configuration in a fake home. |
| Scenario flow | Send calls outside the Port; attempt to change the list; add a deny rule; start Codex sessions with a sentinel file present; make the directory unwritable. |
| Pass criteria | Unlisted tools are denied with not_in_port; list changes are rejected; the sentinel never appears in the effective configuration; failures give PLG-8404. |
| Gate | GATE G0-05 (Policy tightening on Codex built-in tools); GATE G0-06 (plans A, B, C of the configuration directory) |
| Cases | TC-SPC-032 to TC-SPC-037 |

### TS-SPC-09 Handle: format, mapping, and single active session

| Field | Value |
| --- | --- |
| ID | TS-SPC-09 |
| Title | Handle: format, mapping, and single active session |
| Objective | Show that Handles have one valid form, that the Handle-to-session mapping changes only by compare-and-set in the Ledger, and that no Handle has two active sessions. |
| Feature set and components | SPC: HDL |
| Trace | FR-HDL-01, DR-HDL-01, DR-HDL-08, RS-BLUEPRINT-03, PLG-3107, PLG-4004, FR-HDL-02, CHK-6015, PLG-6015, DR-HDL-02, RT-LDG-41, PLG-9024, DR-HDL-03, DR-HDL-06, B7, DR-HDL-04, PLG-9025, DR-HDL-07, FR-SES-04, IF-HOST-09, DR-HDL-05, PLG-9026, B11 |
| Test conditions | TCOND-SPC-09a: Handle form at the length limits; upper case rejected.<br>TCOND-SPC-09b: Duplicate and foreign-Domain Handles in configuration.<br>TCOND-SPC-09c: Compare-and-set under concurrency and a kill.<br>TCOND-SPC-09d: Replacement and end change only the mapping.<br>TCOND-SPC-09e: At most one active session, including headless binding.<br>TCOND-SPC-09f: Unknown or inactive Handle fails closed. |
| Coverage items | Length 64 and 65; states bound, replaced, ended; 50 writers and 16 starters; 500 random operations; code PLG-3107, PLG-4004, PLG-6015, PLG-9024, PLG-9025, PLG-9026. |
| Technique | Boundary value analysis; random testing; state transition testing |
| Quality characteristic | Reliability |
| Level and mode | Unit, integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Ledger on disk; Handles named in the cases; headless fake host for the binding case. |
| Scenario flow | Validate Handle strings; run concurrent updates with a kill; replace and end sessions; run random operations; bind headless sessions; look up unknown Handles. |
| Pass criteria | Versions are consecutive with no torn row; never more than one active session per Handle; failures carry the stated codes. |
| Gate | none |
| Cases | TC-SPC-038 to TC-SPC-044 |

### TS-SPC-10 Dispatch table and delegation limits

| Field | Value |
| --- | --- |
| ID | TS-SPC-10 |
| Title | Dispatch table and delegation limits |
| Objective | Show that delegation targets and tool sets come from a fixed table, that the table can only tighten and is read at each delegation, and that delegations are bounded by the delegator and recorded. |
| Feature set and components | SPC: DSP |
| Trace | FR-DSP-01, DR-DSP-01, CHK-6023, PLG-6023, PLG-6002, RS-BLUEPRINT-18, RS-BLUEPRINT-19, RS-BLUEPRINT-20, DR-DSP-02, PLG-9019, B1, DR-DSP-06, DR-DSP-09, RT-DLG-04, IF-MCP-20, IF-MCP-03, CON-8, DR-DSP-05, DR-DSP-07, IF-MCP-19, IF-MCP-26, PLG-9027, DR-DSP-08, RT-DLG-02, IF-MCP-18, B8, FR-DSP-02, DR-DSP-03, RS-BLUEPRINT-21, B6, DR-DSP-04, ADR-076, ADR-083 |
| Test conditions | TCOND-SPC-10a: Entry validation: wildcard and subset rules.<br>TCOND-SPC-10b: Target check at stage 4.<br>TCOND-SPC-10c: Two-level delegation and empty table.<br>TCOND-SPC-10d: Live tightening only.<br>TCOND-SPC-10e: Authority bound at the limit.<br>TCOND-SPC-10f: Trail record before the task is visible.<br>TCOND-SPC-10g: Direct dispatch by task type without a model.<br>TCOND-SPC-10h: Codex thread table.<br>TCOND-SPC-10i: Sub-agent definition per closure plan. |
| Coverage items | In table, outside table; budget 10 and 11; task type known and unknown; closure plans A and B for the sub-agent definition; code PLG-6002, PLG-6023, PLG-9019, PLG-9027. |
| Technique | Equivalence partitioning; boundary value analysis; state transition testing |
| Quality characteristic | Security |
| Level and mode | Unit, integration; LC/CC, LC/CX, HL/CC, HL/CX |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Blueprints lead, tester, reviewer, deployer; fake Main Agent and Sub-agent scripts; fake-codex. |
| Scenario flow | Validate entries; decide delegation calls; tighten the Live table; delegate at and above the budget; read the Trail; dispatch by task type; start Codex threads; inspect sub-agent definitions. |
| Pass criteria | Outside targets are denied with delegate_denied; relaxations are rejected; over-authority delegations give PLG-9027; no model request is made for clear task types. |
| Gate | GATE G0-04 (plan A: generated definition file; plan B: separate Plugness-launched process) |
| Cases | TC-SPC-045 to TC-SPC-053 |

### TS-SPC-11 Web Gate

| Field | Value |
| --- | --- |
| ID | TS-SPC-11 |
| Title | Web Gate |
| Objective | Show that web access is off by default, that web on needs an Egress reference, that web responses pass the Input Shield, and that the change off to on is refused while on to off tightens at P1 or P2. |
| Feature set and components | SPC: WEB |
| Trace | FR-WEB-01, DR-WEB-01, DR-WEB-06, IF-PRX-06, B5, FR-WEB-02, DR-WEB-04, DR-WEB-05, CHK-6010, PLG-6010, PLG-4001, RS-BLUEPRINT-16, RS-BLUEPRINT-17, DR-WEB-02, DR-WEB-07, IF-PRX-14, B2, DR-WEB-03, ADR-076, ADR-083 |
| Test conditions | TCOND-SPC-11a: Default off; detection of web tools by manifest and by http connector.<br>TCOND-SPC-11b: Egress reference rules including a single implicit resource.<br>TCOND-SPC-11c: On path: proxy, Shield, and URL check.<br>TCOND-SPC-11d: Off to on rejected.<br>TCOND-SPC-11e: On to off on Claude at P1.<br>TCOND-SPC-11f: On to off on Codex at P2 with a network-off sandbox. |
| Coverage items | Web on/off; fence.net off/egress; Egress field present, absent, unique, ambiguous, unknown; code PLG-6010, PLG-4001; reasons web_off, egress_not_allowed. |
| Technique | Decision table testing; state transition testing; scenario testing |
| Quality characteristic | Security |
| Level and mode | Unit, integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake web server; Egress resources as named; manifest marking WebFetch as a web tool; fake-codex for the last case. |
| Scenario flow | Read the default; validate Egress references; fetch allowed, disallowed, and injection pages; attempt off to on; set on to off on each host. |
| Pass criteria | Web tools are denied with web_off when off; configuration errors carry PLG-6010 or PLG-4001; the tightening takes effect at the stated apply point. |
| Gate | GATE G0-05 and GATE G0-07 (Codex network-off sandbox on resume) |
| Cases | TC-SPC-054 to TC-SPC-059 |

### TS-SPC-12 Egress proxy: per-session address, allow list, and tunnels

| Field | Value |
| --- | --- |
| ID | TS-SPC-12 |
| Title | Egress proxy: per-session address, allow list, and tunnels |
| Objective | Show that each session has its own protected loopback proxy, that disallowed hosts get 403 with a record, that allow-list entries match as defined, that HTTPS is decided by host and port without interception, and that Live Config narrows the list and limits per request. |
| Feature set and components | SPC: EGR |
| Trace | FR-EGR-01, DR-EGR-01, DR-EGR-12, IF-PRX-01, IF-PRX-02, FR-EGR-03, DR-EGR-04, IF-PRX-08, IF-PRX-09, IF-PRX-11, RS-EGRESS-10, B8, DR-EGR-08, CHK-6018, PLG-6018, PLG-3107, RS-EGRESS-01, FR-EGR-06, DR-EGR-07, EI-23, IF-PRX-03, IF-PRX-04, RS-EGRESS-08, RS-EGRESS-03, FR-EGR-04, DR-EGR-05, IF-PRX-05, RS-EGRESS-09, RS-EGRESS-04, PLG-9004, DR-EGR-09, IF-PRX-10, RS-EGRESS-05 |
| Test conditions | TCOND-SPC-12a: One proxy per session, loopback only, token required.<br>TCOND-SPC-12b: 403 with Trail records before forwarding.<br>TCOND-SPC-12c: Entry matching and invalid entries.<br>TCOND-SPC-12d: CONNECT decided on host and port.<br>TCOND-SPC-12e: Intersection of start and Live; minimum of limits.<br>TCOND-SPC-12f: Size limits at the boundary. |
| Coverage items | Entries exact, wildcard, port; hosts in start only, Live only, both; response sizes 100 and 101 bytes; code PLG-3107, PLG-6018, PLG-9004; status 200, 403, 407, 413, 502. |
| Technique | Equivalence partitioning; boundary value analysis; requirements-based testing |
| Quality characteristic | Security |
| Level and mode | Integration, system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fake web, resolver hook, and TLS server on loopback; two concurrent sessions; Egress resources as named. |
| Scenario flow | Read the session environments; send allowed and disallowed requests; validate entries; open tunnels; change Live Config; send oversized responses. |
| Pass criteria | Statuses and Trail records are as stated; the TLS handshake shows the server's own certificate; the effective list is the intersection. |
| Gate | none |
| Cases | TC-SPC-060 to TC-SPC-065 |

### TS-SPC-13 Egress network safety, enforcement levels, and proxy failure

| Field | Value |
| --- | --- |
| ID | TS-SPC-13 |
| Title | Egress network safety, enforcement levels, and proxy failure |
| Objective | Show that private and similar destinations are blocked with a DNS re-check, that enforcement levels are measured and a session does not start below the required level, and that proxy failure fails closed. |
| Feature set and components | SPC: EGR, WEB |
| Trace | FR-EGR-05, DR-EGR-06, IF-PRX-07, RS-EGRESS-07, IF-PRX-12, RS-EGRESS-02, FR-EGR-02, DR-EGR-02, IF-PRX-13, B4, GLO 5, DR-EGR-03, RS-EGRESS-11, RS-EGRESS-06, CHK-6008, PLG-6008, PLG-7002, PLG-9008, B5, DR-EGR-10, DR-EGR-11, DR-WEB-02, DR-EGR-01, FR-EGR-01, RT-SES-10, PLG-8405 |
| Test conditions | TCOND-SPC-13a: Blocked ranges with boundary addresses and literal forms.<br>TCOND-SPC-13b: DNS rebinding, redirects, and explicit allow_ip.<br>TCOND-SPC-13c: Doctor measures levels and lists probe attempts.<br>TCOND-SPC-13d: Refusal below the required level; Blueprint cannot lower the Project level.<br>TCOND-SPC-13e: Windows without a container never reports L3.<br>TCOND-SPC-13f: Proxy death and bind failure. |
| Coverage items | Range edges 172.15.255.255, 172.16.0.0, 172.31.255.255, 172.32.0.0, 100.64.0.0/10; levels L0 to L3; required equal and above measured; code PLG-7002, PLG-9008, PLG-6008, PLG-8405. |
| Technique | Boundary value analysis; error guessing; fault injection |
| Quality characteristic | Security |
| Level and mode | Integration, system; all; Windows for the closure case |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Resolver fixture with first and second answers; fake server with a connection counter; hosts with and without a network sandbox. |
| Scenario flow | Request blocked and passing addresses; run the rebinding and redirect fixtures; run doctor with --probe; start sessions with required levels; kill the proxy; occupy the proxy port. |
| Pass criteria | No connection is opened to a blocked address; unproved levels are not reported as measured; sessions below the required level do not start (exit 4); a dead proxy denies web calls. |
| Gate | GATE G0-08 (probe without model calls); GATE G0-07 plan C (Windows: L2 only without a container) |
| Cases | TC-SPC-066 to TC-SPC-071 |

### TS-SPC-14 Connector call safety: schema, fixed query, returned fields

| Field | Value |
| --- | --- |
| ID | TS-SPC-14 |
| Title | Connector call safety: schema, fixed query, returned fields |
| Objective | Show that connector input is schema-checked before any query, that free SQL, URL, command, and path arguments are rejected in configuration and neutralized at run time, and that returned fields and sizes are limited without silent cuts. |
| Feature set and components | SPC: PCN |
| Trace | FR-PCN-01, DR-PCN-01, RS-CONNECTOR-07, IF-PRX-15, IF-PRX-17, PLG-9028, CHK-6007, PLG-6007, DR-PCN-02, RS-CONNECTOR-43, RS-CONNECTOR-44, RS-CONNECTOR-46, PLG-3107, RS-CONNECTOR-45, IF-PRX-16, B1, DR-PCN-03, RS-CONNECTOR-47 |
| Test conditions | TCOND-SPC-14a: Schema violations rejected before execution.<br>TCOND-SPC-14b: Each condition of the free-argument check, positive and negative.<br>TCOND-SPC-14c: Injection strings and target-changing values at run time.<br>TCOND-SPC-14d: Returned-field allow list, row limit, and byte limit at the boundary. |
| Coverage items | Input classes wrong type, extra, missing, valid; conditions (a) to (e) of the SQL check and the http, command, file conditions; sizes 1048576 and 1048577; code PLG-9028, PLG-6007, PLG-3107. |
| Technique | Equivalence partitioning; boundary value analysis; random testing; error guessing |
| Quality characteristic | Security |
| Level and mode | Unit, integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | SQLite fixture with an orders table; stub HTTP service; connectors as named. |
| Scenario flow | Call tools with invalid, valid, and hostile inputs; validate crafted connectors; compare executed statements and targets with the declarations; return large and wide results. |
| Pass criteria | Invalid calls never execute; the executed statement and target equal the declaration; over-size results give result_too_large with no partial data. |
| Gate | none |
| Cases | TC-SPC-072 to TC-SPC-075 |

### TS-SPC-15 Connector types, MCP gateway, code hash, and tightening

| Field | Value |
| --- | --- |
| ID | TS-SPC-15 |
| Title | Connector types, MCP gateway, code hash, and tightening |
| Objective | Show that the five connector types work as declared, that the MCP type is proxied with schema checks under each closure plan, that code hashes enter the Fingerprint and pins block changes, and that Live Config only tightens. |
| Feature set and components | SPC: PCN |
| Trace | FR-PCN-02, DR-PCN-08, RS-CONNECTOR-01, PLG-3104, PLG-3114, RS-CONNECTOR-50, IF-PRX-22, PLG-9013, DR-PCN-01, FR-PCN-03, DR-PCN-04, RS-CONNECTOR-03, RS-CONNECTOR-52, PLG-8406, FR-PCN-05, DR-PCN-05, RS-CONNECTOR-53, IF-PRX-21, IR-61, ADR-076, ADR-082, ADR-083 |
| Test conditions | TCOND-SPC-15a: One working tool per type; unknown and foreign fields rejected.<br>TCOND-SPC-15b: MCP gateway with schema pass-through and mismatch denial.<br>TCOND-SPC-15c: MCP fallbacks: native re-implementation and helper library.<br>TCOND-SPC-15d: Hash recorded; stale pin blocks loading.<br>TCOND-SPC-15e: Live tightening applies at the next call; widening rejected. |
| Coverage items | Types sql, http, command, file, mcp; closure plans A, B, C of the MCP gateway; hash changes of a query and of an executable; code PLG-3104, PLG-3114, PLG-9013, PLG-8406. |
| Technique | Equivalence partitioning; scenario testing per closure plan; metamorphic testing |
| Quality characteristic | Functional suitability |
| Level and mode | Integration, system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Stub MCP server over stdio; helper-library variant; command and file fixtures; connectors as named. |
| Scenario flow | Call a tool of each type; change the advertised MCP schema; compare Fingerprints after one-character changes; tighten and try to widen with live set. |
| Pass criteria | Each type returns its declared result with no code in Plugness; schema mismatch is denied; only the changed connector's hash differs; widening is rejected. |
| Gate | GATE G0-11 (plan A: Plugness MCP server proxies; plan B: native re-implementation; plan C: helper library) |
| Cases | TC-SPC-076 to TC-SPC-080 |

### TS-SPC-16 Connector writes, timeouts, secrets, and call records

| Field | Value |
| --- | --- |
| ID | TS-SPC-16 |
| Title | Connector writes, timeouts, secrets, and call records |
| Objective | Show that write tools are idempotent and reconciled after a lost response, that calls time out, that secrets reach only the connector, and that every call is recorded after the Input Shield. |
| Feature set and components | SPC: PCN |
| Trace | FR-PCN-04, DR-PCN-07, IF-PRX-18, RS-CONNECTOR-48, IF-PRX-19, RS-CONNECTOR-49, RT-LDG-14, RT-LDG-15, RT-LDG-16, RT-REC-12, DR-PCN-09, FR-PCN-01, PLG-9029, RS-CONNECTOR-02, DR-PCN-10, IF-PRX-20, RS-CONNECTOR-51, PLG-4005, PLG-9030, NFR-SEC-04, B2, FR-PCN-03, DR-PCN-06, IF-PRX-15, B8, DR-PCN-11, DR-PCN-12, CHK-6014, PLG-6014 |
| Test conditions | TCOND-SPC-16a: Idempotency key required, replayed, and conflicting; key length boundary.<br>TCOND-SPC-16b: Lost response: reconcile, status query, failure.<br>TCOND-SPC-16c: Timeout at 30 s.<br>TCOND-SPC-16d: Secrets only through the Broker; missing secret fails closed.<br>TCOND-SPC-16e: Shield result and Trail records without secrets.<br>TCOND-SPC-16f: Warnings for undeclared write safety; Codex plan. |
| Coverage items | Key lengths 0, 1, 128, 129; reconcile outcomes confirmed, absent, unknown; timeout 29000 and 31000 ms; code PLG-9029, PLG-9030, PLG-4005, PLG-6014. |
| Technique | State transition testing; boundary value analysis; fault injection |
| Quality characteristic | Reliability |
| Level and mode | Integration, system; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Write tool over SQLite with and without a status query; fake clock; secret backend with TESTSECRET values; fault point after the effect. |
| Scenario flow | Call write tools with keys; kill after the effect; wait for timeouts; read command lines and environments; call a tool whose result matches a Shield pattern; validate and plan. |
| Pass criteria | One effect per key; reconcile paths end as stated; no secret text appears in the Trail, response, command line, or environment. |
| Gate | none |
| Cases | TC-SPC-081 to TC-SPC-086 |

### TS-SPC-17 Agent Link: direction, chain, schema, Domain, tightening, cycles

| Field | Value |
| --- | --- |
| ID | TS-SPC-17 |
| Title | Agent Link: direction, chain, schema, Domain, tightening, cycles |
| Objective | Show that Links are directed, that a repeated Handle in the call chain is denied, that input and output are schema-checked, that Domains are not crossed, that Live Config only tightens, and that cycles are reported at configuration time. |
| Feature set and components | SPC: LNK |
| Trace | FR-LNK-01, DR-LNK-01, RS-BLUEPRINT-23, RS-BLUEPRINT-24, PLG-9019, GLO 4.5.9, DR-LNK-02, DR-LNK-06, B1, DR-LNK-03, DR-LNK-07, RS-BLUEPRINT-22, DR-LNK-08, DR-DOM-03, FR-DOM-03, FR-LNK-02, DR-LNK-04, RS-BLUEPRINT-25, PLG-3107, DR-LNK-05, CHK-6006, PLG-6006, ADR-076, ADR-083 |
| Test conditions | TCOND-SPC-17a: Listed, reverse, and unlisted pairs.<br>TCOND-SPC-17b: Repeated Handle; chain length 16 and 17.<br>TCOND-SPC-17c: Input and output schema; Trail record per call.<br>TCOND-SPC-17d: Cross-Domain link denied at stage 1.<br>TCOND-SPC-17e: Allow list and depth only tighten; depth range.<br>TCOND-SPC-17f: Cycle detection. |
| Coverage items | Pairs by direction; chains over five Handles; lengths 16 and 17; depth 0, 1, 16, 17; cycle shapes self, two-node, three-node, two components; code PLG-9019, PLG-3107, PLG-6006. |
| Technique | Equivalence partitioning; boundary value analysis; random testing |
| Quality characteristic | Security |
| Level and mode | Unit, integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Blueprints a, b, c, d, e with Handles in Domain main and one Blueprint in Domain other. |
| Scenario flow | Decide link calls in both directions; evaluate random chains; send invalid and valid payloads; call across Domains; tighten and widen Live values; validate cyclic and acyclic graphs. |
| Pass criteria | Denials carry delegate_denied with the stated detail or domain_mismatch; Live widening is rejected; PLG-6006 lists one cycle per component. |
| Gate | none |
| Cases | TC-SPC-087 to TC-SPC-092 |

### TS-SPC-18 Agent Hub: queue, schema, routing, delivery, and backpressure

| Field | Value |
| --- | --- |
| ID | TS-SPC-18 |
| Title | Agent Hub: queue, schema, routing, delivery, and backpressure |
| Objective | Show that the Hub queue sits behind a store interface with a SQLite default, that malformed messages are dead-lettered once, that routing uses the table only, that delivery is at least once with duplicate removal, and that the queue limit rejects new messages. |
| Feature set and components | SPC: HUB |
| Trace | FR-HUB-01, DR-HUB-01, IF-CLI-41, FR-HUB-02, FR-HUB-03, DR-HUB-02, DR-HUB-04, RT-DLG-05, RT-DLG-06, RS-ROUTES-22, RS-ROUTES-20, DR-HUB-03, DR-HUB-07, RS-ROUTES-12, RS-ROUTES-13, RS-ROUTES-15, RS-ROUTES-16, RS-ROUTES-17, RS-ROUTES-23, B6, FR-HUB-04, DR-HUB-06, RS-ROUTES-25, B7, RS-ROUTES-19, RT-DLG-18, PLG-9031, FR-HUB-05, DR-HUB-05, DR-HUB-12, RS-ROUTES-24, IF-CLI-35, IF-MCP-15, DR-HUB-08, DR-HUB-09, FR-LNK-01, FR-DOM-03, RS-ROUTES-18, PLG-3115, DR-HUB-10, DR-HUB-11, IR-62, ADR-082 |
| Test conditions | TCOND-SPC-18a: Store interface conformance and default tables.<br>TCOND-SPC-18b: Schema, type, mode, field, and size checks with dead letters.<br>TCOND-SPC-18c: First-match routing, no route, no model, FIFO.<br>TCOND-SPC-18d: Redelivery after a lost acknowledgement; dedup by message_id.<br>TCOND-SPC-18e: Queue limit 1000 and 1001; dead queue full.<br>TCOND-SPC-18f: Route change applies to the next message; send without daemon.<br>TCOND-SPC-18g: Chain loop and cross-Domain messages.<br>TCOND-SPC-18h: Records per hop; handlers do state changes. |
| Coverage items | Message types six plus invalid; payload sizes 65536 and 65537; queue lengths 1000 and 1001; lease expiry; code PLG-9031, PLG-3115; dead-letter reasons no_route, missing_mode, bad_type, schema_invalid, link_cycle, domain_mismatch, invalid_transition. |
| Technique | Equivalence partitioning; boundary value analysis; fault injection; state transition testing |
| Quality characteristic | Reliability |
| Level and mode | Unit, integration; all, with and without the daemon |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | SQLite queue; in-memory adapter; fake clock; model client replaced by a failing function; Routes as named. |
| Scenario flow | Run the conformance suite; send valid and invalid messages; route 1000 messages; kill a receiver before the acknowledgement; fill the queue; switch routes; send loop and cross-Domain messages; read the Trail. |
| Pass criteria | Every invalid message is in hub_dead once; the model is never called; a redelivered message is processed once; the 1001st message gets backpressure; the old route keeps earlier messages. |
| Gate | none |
| Cases | TC-SPC-093 to TC-SPC-100 |

### TS-SPC-19 Reconciled Domain path rule and Egress denial reasons

| Field | Value |
| --- | --- |
| ID | TS-SPC-19 |
| Title | Reconciled Domain path rule and Egress denial reasons |
| Objective | Show that Domain paths that are equal or nested are rejected on a segment basis, and that every refused proxy request carries one reason string in the header, the JSON body and the Trail record. |
| Feature set and components | SPC; DOM, EGR, WEB |
| Trace | DR-DOM-09, DR-DOM-06, CHK-6011, PLG-6011, DR-EGR-04, DR-EGR-05, DR-EGR-06, DR-EGR-09, DR-WEB-07, IF-PRX-08, IF-PRX-09, IF-PRX-11, ADR-049, ADR-050, B5, B8 |
| Test conditions | TCOND-SPC-19a: Equal paths, nested paths and look-alike sibling paths are told apart on path segments.<br>TCOND-SPC-19b: Each of the seven refusal reasons is the same string in header, body and Trail record. |
| Coverage items | paths `/r/a` against `/r/a`, `/r/a/`, `/r/a/b`, `/r/ab`, `.`; reasons not_in_allow_list, blocked_address, web_off, size_limit, live_unreadable, trail_write_failed, bad_target. |
| Technique | Boundary value analysis; decision table testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture `monorepo-2-domains`; fake web server; Egress resources as named in the cases. |
| Scenario flow | Validate the path pairs; provoke each refusal and read the response and the Trail. |
| Pass criteria | Equal and nested paths give PLG-6011 and sibling look-alikes are valid; all three places hold the same reason string for each refusal. |
| Gate | none |
| Cases | TC-SPC-101 to TC-SPC-102 |

### TS-SPC-20 Dispatch Table well-formedness: self reference and repeated entries

| Field | Value |
| --- | --- |
| ID | TS-SPC-20 |
| Title | Dispatch Table well-formedness: self reference and repeated entries |
| Objective | Show that a delegate entry naming its own Blueprint and two entries with one target each get the one fixed error code and key path. |
| Feature set and components | SPC; DSP |
| Trace | FR-DSP-01, RS-BLUEPRINT-18, RS-BLUEPRINT-19, IR-58, IR-59, PLG-3107, PLG-3110, ADR-082, B10 |
| Test conditions | TCOND-SPC-20a: `delegate[].to` equal to the declaring Blueprint is `PLG-3107` at `spec.delegate[<to>].to`.<br>TCOND-SPC-20b: Two delegate entries with the same `to` are `PLG-3110` at `spec.delegate[<to>]`. |
| Coverage items | `to` equal to self, to another Blueprint; one and two entries with one `to`. |
| Technique | Equivalence partitioning; boundary value analysis |
| Quality characteristic | Functional suitability |
| Level and mode | Unit; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Blueprints `coder`, `tester`, `reviewer` in the source. |
| Scenario flow | Validate each source and read the code and key path. |
| Pass criteria | Self reference gives `PLG-3107`; a repeated target gives `PLG-3110`; valid tables give exit 0. |
| Gate | none |
| Cases | TC-SPC-103 to TC-SPC-104 |

## Coverage summary

| Requirement family | Scenarios |
| --- | --- |
| DR-DOM-* | TS-SPC-01, TS-SPC-02, TS-SPC-03, TS-SPC-17, TS-SPC-19 |
| FR-DOM-* | TS-SPC-01, TS-SPC-02, TS-SPC-03, TS-SPC-17, TS-SPC-18 |
| DR-DSP-* | TS-SPC-10, TS-SPC-20 |
| FR-DSP-* | TS-SPC-10, TS-SPC-20 |
| DR-EGR-* | TS-SPC-12, TS-SPC-13, TS-SPC-19 |
| FR-EGR-* | TS-SPC-12, TS-SPC-13 |
| DR-HDL-* | TS-SPC-09 |
| FR-HDL-* | TS-SPC-09 |
| DR-HUB-* | TS-SPC-18 |
| FR-HUB-* | TS-SPC-18 |
| DR-LNK-* | TS-SPC-17 |
| FR-LNK-* | TS-SPC-17, TS-SPC-18 |
| DR-PCN-* | TS-SPC-14, TS-SPC-15, TS-SPC-16 |
| FR-PCN-* | TS-SPC-14, TS-SPC-15, TS-SPC-16 |
| DR-TPT-* | TS-SPC-07, TS-SPC-08 |
| FR-TPT-* | TS-SPC-07, TS-SPC-08 |
| DR-WCL-* | TS-SPC-04, TS-SPC-05, TS-SPC-06 |
| FR-WCL-* | TS-SPC-04, TS-SPC-05, TS-SPC-06 |
| DR-WEB-* | TS-SPC-11, TS-SPC-13, TS-SPC-19 |
| FR-WEB-* | TS-SPC-11 |
| CHK-* | TS-SPC-01, TS-SPC-07, TS-SPC-09, TS-SPC-10, TS-SPC-11, TS-SPC-12, TS-SPC-13, TS-SPC-14, TS-SPC-16, TS-SPC-17 |
| PLG-* | TS-SPC-01, TS-SPC-02, TS-SPC-03, TS-SPC-04, TS-SPC-05, TS-SPC-06, TS-SPC-07, TS-SPC-08, TS-SPC-09, TS-SPC-10, TS-SPC-11, TS-SPC-12, TS-SPC-13, TS-SPC-14, TS-SPC-15, TS-SPC-16, TS-SPC-17, TS-SPC-18, TS-SPC-20 |
| IF-* | TS-SPC-03, TS-SPC-07, TS-SPC-09, TS-SPC-10, TS-SPC-11, TS-SPC-12, TS-SPC-13, TS-SPC-14, TS-SPC-15, TS-SPC-16, TS-SPC-18 |
| RS-* | TS-SPC-07, TS-SPC-09, TS-SPC-10, TS-SPC-11, TS-SPC-12, TS-SPC-13, TS-SPC-14, TS-SPC-15, TS-SPC-16, TS-SPC-17, TS-SPC-18, TS-SPC-20 |
| RT-* | TS-SPC-01, TS-SPC-02, TS-SPC-03, TS-SPC-04, TS-SPC-05, TS-SPC-06, TS-SPC-07, TS-SPC-08, TS-SPC-09, TS-SPC-10, TS-SPC-13, TS-SPC-16, TS-SPC-18 |
| YF-* | TS-SPC-01 |
| NFR-* | TS-SPC-06, TS-SPC-16 |
| EI-* | TS-SPC-12 |
| CON-* | TS-SPC-03, TS-SPC-10 |
| AS-* | TS-SPC-04 |
