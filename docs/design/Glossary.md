# Plugness Glossary

| Item | Value |
| --- | --- |
| Document ID | PLG-GLO-001 |
| Version | 1.0 (baseline) |
| Date | 2026-11-05 |
| Companion to | `docs/design/SRS.md` (PLG-SRS-001), `docs/design/Philosophy.md` (PLG-PHI-001) |
| Language | English terms and definitions, with Korean equivalents (ko) |

## 1 Scope and Purpose

This glossary defines the terms that Plugness uses with a specific meaning. It serves three readers. A requirements author needs one meaning per term. A design reader needs to know why two similar words differ. A Korean-speaking reader needs the English equivalent of each Korean term.

The glossary covers (a) the 35 components and 4 core services, (b) the configuration model, (c) decision and enforcement, (d) execution and state, (e) the ontology frontend, (f) verification and document conventions, and (g) the harness-engineering concepts that the design builds on.

It does not define general software terms that have their standard meaning (for example "process", "file", "hash"). For such a term, the general meaning in ISO/IEC/IEEE 24765 applies.

## 2 Conventions

### 2.1 Standards followed

| Standard | How it is used here |
| --- | --- |
| ISO 10241-1:2011, Terminological entries in standards, Part 1: General requirements and examples of presentation | The entry structure (2.2) and the rules for notes, examples, and cross-references. |
| ISO 704:2022, Terminology work, Principles and methods | Definition by genus and differentia (2.3), one concept per term, concept-system arrangement (4 is grouped by concept field, Section 9 gives an alphabetical index). |
| ISO/IEC/IEEE 24765:2017, Systems and software engineering, Vocabulary | Precedence for general software-engineering terms. Plugness definitions narrow or add to them. |
| ISO/IEC/IEEE 29148:2018, Requirements engineering | Terms for requirements (requirement, stakeholder, verification). |
| RFC 2119 and RFC 8174 | Meaning of **shall**, **should**, **may** in the SRS. |

These standards were followed in structure and method. The glossary has not been checked by a terminology committee and is not claimed to conform formally. Clause-level citation of the standards is not given because the standards were not consulted for this draft.

### 2.2 Entry structure

Each entry has these fields. A field that does not apply is left out.

| Field | Meaning |
| --- | --- |
| Number | `4.x.y`. Stable once published. |
| Preferred term | Bold. English. One concept has one preferred term. |
| ko | Korean equivalent used in Korean-language project material. |
| Code | The short code used in requirement IDs or configuration (for example `DOM`). |
| Status | `preferred` (use this), `admitted` (synonym that may appear), `deprecated` (do not use; the preferred term is named), `proposed` (introduced by an annex or the three-repository design; pending acceptance). |
| Definition | One sentence. Genus and differentia (2.3). |
| Note | Clarifications, limits, common misreadings. |
| Source | Where the meaning comes from, given as an internal pointer: `Annex G` = the design baseline (requirements R1-R10, principles, rules, decisions); `Annex A1`-`A3` = component sections; `Annex B`, `C`, `D1`, `D2`, `E`, `F` = the matching annexes; `SRS` = the SRS set; `Baseline` = the design baseline in general; `general harness-engineering usage` = a general concept with no single place of definition. |
| See | Related entries. |

### 2.3 Definition rules

1. A definition has the form "a(n) *genus* that *differentia*". It can replace the term in a sentence without changing the meaning.
2. A definition does not use the defined term. It does not define by another term that is defined by it.
3. A definition states what the concept is, not how it is built or how much of it exists. Behavior, limits, and numbers belong in the SRS.
4. If a term has two meanings in different fields, each meaning is a separate entry with a qualifier in parentheses, and Section 5 explains the difference.
5. Terms in *italics* inside a definition are defined elsewhere in this glossary.

### 2.4 Status of this document

All definitions are in force. Entries that the three-repository design or an annex introduced were `proposed` in the first draft. They were accepted on 2026-11-05 (Annex G Section 11, ADR-031) and now have the status `preferred`. The status `proposed` remains in the list of statuses (Section 2.2) for entries that may be added later.

## 3 Concept Fields

Section 4 groups terms by concept field.

| Field | Section | Question it answers |
| --- | --- | --- |
| People and work | 4.1 | Who acts, and on what? |
| Configuration | 4.2 | How is Plugness told what to do? |
| Decision and enforcement | 4.3 | Who decides, and how is it made real? |
| Execution and state | 4.4 | How does work run, and where does its state live? |
| Components | 4.5 | What are the 35 components and 4 core services? |
| Ontology | 4.6 | What do ontology-based configuration terms mean? |
| Verification and documents | 4.7 | How do we show that it works, and how are the documents written? |
| Harness concepts | 4.8 | Which general ideas does the design rest on? |

## 4 Terms

### 4.1 People and Work

**4.1.1 Plugness** (ko: 플러그니스; status: preferred)
Definition: a *harness* that connects a Main Agent's decisions and a user's declared rules to the real call paths of a *host*, with authority decided outside the model.
Note: Also the name of the product and its three repositories (`plugness`, `plugness-iac`, `plugness-onto`). In the design baseline (Annex G) it is described as a Plug-and-Play Harness. It does not set goals itself.
Source: Annex G (Rule 2, section 5).
See: harness; Main Agent.

**4.1.2 User** (ko: 사용자; status: preferred)
Definition: a person who gives a goal, constraints, and important preferences to the *Main Agent* and uses the result.
Note: The user's requirements are distinct from the *Agent*'s design proposals.
Source: Baseline.

**4.1.3 Operator** (ko: 운영자; status: preferred)
Definition: a person or automated process that runs Plugness operations from the command line, the library, or the daemon, and is not an *Agent*.
Note: Operator operations (for example `approve`, `live set`, `apply`) are not exposed as agent tools. An Agent that reaches them through a shell is the *self-approval* risk.
Source: Annex C; Annex A3 section 4 (ATT).
See: self-approval; operator token.

**4.1.4 Configuration author** (ko: 구성 작성자; status: preferred)
Definition: a person who writes YAML or ontology files that declare *settings*.
Source: SRS §2.3.

**4.1.5 Agent** (ko: 에이전트; status: preferred)
Definition: a model-driven execution subject that reads input, decides, and calls tools within a *session*.
Note: "Agent" covers both *Main Agent* and *Sub-agent*. An *Agent Instance* is one running Agent.
Source: Baseline.

**4.1.6 Main Agent** (ko: 메인 에이전트; status: preferred)
Definition: the *Agent* that holds the user's goal for one task execution, divides the work, assigns it to *Sub-agents*, and decides on *acceptance* of results.
Note: One task execution has exactly one active Main Agent. Codex and Claude Code are examples of systems that provide one.
Source: Annex G.
See: Sub-agent; acceptance; delegation contract.

**4.1.7 Sub-agent** (ko: 서브 에이전트; status: preferred; admitted: Role-assigned Agent)
Definition: an *Agent* that a *Main Agent* creates, directs, and ends, and that performs an assigned *task* within a *role* and a *delegation contract*.
Note: The first release uses a two-level structure. A Sub-agent that needs another Agent asks the Main Agent. Re-delegation is not forbidden but needs rules for budget, authority, termination, and final responsibility.
Source: Annex G.

**4.1.8 Role** (ko: 역할; status: preferred)
Definition: a reusable definition of the responsibility an *Agent* carries and the criteria by which it judges.
Note: A role is valid because of its inputs and criteria, not its name. A role is reused across tasks; the task is new each time.
Source: Annex G.
See: task; Agent Blueprint.

**4.1.9 Task** (ko: 작업; status: preferred)
Definition: a specific outcome to be achieved this time, with its target and completion condition.
Source: Annex G.
See: attempt; completion contract.

**4.1.10 Attempt** (ko: 실행 시도; status: preferred)
Definition: one execution of a *task* by one *Agent Instance* that produces its own inputs, results, and artifacts.
Note: Two attempts at the same task can use different material and give different results. Each attempt is recorded separately.
Source: Annex G; Annex E section 6 (LDG).

**4.1.11 Delegation contract** (ko: 위임 계약; status: preferred)
Definition: an agreement that links a *Sub-agent*'s way of working with the *Main Agent*'s criteria for acceptance, by stating goal, inputs and versions, scope, allowed tools, acceptance criteria, and constraints for one delegated *task*.
Note: A contract can narrow authority but cannot add authority the Main Agent does not have. The Main Agent does not add criteria that the contract did not contain.
Source: Annex E section 7 (DLG).
See: acceptance.

**4.1.12 Acceptance** (ko: 수용; status: preferred)
Definition: a decision by the *Main Agent* (or by an *operator*) that a result meets the criteria of its *delegation contract*.
Note: Acceptance is not *approval*. A passing *Output Check* is necessary but is not acceptance. A result becomes `done` only with both.
Source: Annex E section 7 (DLG).
See: approval; Output Check.

**4.1.13 Approval** (ko: 승인; status: preferred)
Definition: a human's permission, given through *Human Attach*, for one request that an *Action Policy* decided as `ask`.
Note: Approval is valid for that one request. Approval of a request is not acceptance of a result.
Source: Annex A3 section 4 (ATT); AC-ATT-6.
See: Human Attach; acceptance.

**4.1.14 Project** (ko: 프로젝트; status: preferred)
Definition: a separate code repository that operates a Main-Agent-centered environment and provides the configuration files and extension code that Plugness loads and validates.
Note: `Project` is also the name of a *resource kind* (4.2.6) that holds project-wide settings. The context shows which is meant.
Source: Baseline.

### 4.2 Configuration

**4.2.1 Setting** (ko: 설정; status: preferred)
Definition: a value or rule declared in a configuration source file such as YAML or ontology.
Note: A setting is source-level and unvalidated. A setting does not run tools and does not enforce permissions.
Source: Annex B.
See: configuration.

**4.2.2 Configuration** (ko: 구성; status: preferred)
Definition: the result of validating *settings* and linking their references.
Note: In the SRS, the word "configuration" in phrases such as "configuration frontend" or "configure a component" is used in its ordinary sense (the activity or the notation). The defined concept is the validated result.
Source: Annex B.
See: setting; start snapshot; effective configuration.

**4.2.3 Start snapshot** (ko: 시작 스냅샷; status: preferred)
Definition: an immutable copy of the *configuration* kept when a run starts.
Source: Annex B.
See: snapshot; effective configuration.

**4.2.4 Snapshot** (ko: 스냅샷; status: preferred)
Definition: an immutable *canonical* form of the *IR* that is identified by a *snapshot ID*.
Note: A new configuration is a new snapshot. The active snapshot reference is replaced atomically, so no reader sees a partial configuration.
Source: Annex B; SRS FR-IR-05, FR-IR-06.

**4.2.5 Snapshot ID** (ko: 스냅샷 ID; status: preferred)
Definition: the SHA-256 digest of the *canonical JSON* of the `resources` of an *IR*.
Note: The *origin* data and the *frontend* identity are not part of it. Two sources of equal meaning give equal snapshot IDs. An earlier design draft also included source file hashes; the SRS follows the `resources`-only definition.
Source: SRS FR-IR-05; Annex G section 5.

**4.2.6 Resource** (ko: 리소스; status: preferred)
Definition: one declared configuration document with `apiVersion`, `kind`, `metadata`, and `spec`.
Note: Resources are identified by the pair of *kind* and `metadata.name`, which is unique in a *project*.
Source: Annex B.

**4.2.7 Kind** (ko: 종류; status: preferred)
Definition: the type of a *resource*, which decides the shape of its `spec`.
Note: There are 14 kinds (`Project`, `Blueprint`, `Policy`, `Shield`, `Brief`, `Check`, `Connector`, `Egress`, `Routes`, `Budget`, `Operations`, `Knowledge`, `Cache`, `Watch`). `Extension` is a 15th kind that declares an extension point.
Source: Annex B.

**4.2.8 Spec** (ko: 스펙; status: preferred)
Definition: the part of a *resource* that carries its settings, whose meaning (fields, *change grade*, *apply point*, merge rule) is defined by the core.
Source: Annex B; Annex G S-04.

**4.2.9 Intermediate Representation (IR)** (ko: 중간 표현; status: preferred)
Definition: the set of *resources* after *packs*, merges, and shorthand have been resolved, which is the only contract between a *frontend* and the core.
Note: The IR holds no `use:`, `$append:`, or `rules:` constructs. Every value is final and has an *origin*.
Source: Annex G section 5; Annex B.
See: frontend; snapshot.

**4.2.10 Frontend** (ko: 프런트엔드; status: preferred)
Definition: a program that reads a user-facing form of *settings* (YAML or ontology) and compiles it into an *IR*.
Note: The product has two: the YAML frontend (`plugness-iac`) and the ontology frontend (`plugness-onto`). They have equal function. A frontend does not decide or enforce. Not to be confused with a *host*.
Source: Annex G section 5.

**4.2.11 Frontend protocol** (ko: 프런트엔드 프로토콜; status: preferred)
Definition: the JSON-RPC 2.0 interface over standard input and output through which the core calls a *frontend*.
Source: Annex G section 5; Annex D1.

**4.2.12 Effective configuration** (ko: 유효 구성; status: preferred)
Definition: the *start snapshot* combined with the *Live Config* changes that have been applied.
Source: Annex B.
See: Live Config; revision.

**4.2.13 Revision** (ko: 변경 버전; status: preferred)
Definition: a monotonically increasing number that identifies one validated in-session change to *Live Config*.
Note: "Revision" is used for Live Config changes only. "Version" is used for releases, schemas, packs, and artifacts.
Source: Annex E section 4.5.

**4.2.14 Pack** (ko: 팩; status: preferred)
Definition: a named, integer-versioned bundle of *resources* shipped with a *frontend* that supplies safe defaults.
Note: Naming a pack does not install a capability. The version is mandatory; its content hash is recorded in a lock file.
Source: Annex D1.
See: preset; golden image.

**4.2.15 Preset** (ko: 프리셋; status: preferred)
Definition: a named starting point that `plugness init` uses to create the first files of a project.
Note: A preset creates files. A *pack* is referenced by files. Also used for *Agent Class* presets (named model and effort settings), where the context shows the meaning.
Source: Annex D1.

**4.2.16 Golden image** (ko: 골든 이미지; status: preferred)
Definition: a frozen, self-contained, content-addressed *configuration* consisting of the resolved *IR*, the pack lock, the frontend lock, and the host capability manifest version.
Note: A run from a golden image reads no source files. Created by `plugness freeze`; checked by `plugness golden verify`.
Source: Annex G section 5; Annex F.

**4.2.17 Plan** (ko: 플랜; status: preferred)
Definition: the computed result of how an *effective configuration* would be enforced on a given *host*, shown before anything is changed.
Note: A plan has no side effects. It shows required and achievable *enforcement levels* and the files an *apply* would write.
Source: Annex D1.

**4.2.18 Apply** (ko: 적용; status: preferred)
Definition: the operation that writes host-readable files (settings entries, MCP entries, managed instruction blocks) generated from a *configuration*.
Note: Apply is idempotent. It changes only parts that carry a *managed block* marker, backs up files first, and writes nothing outside the project.
Source: Annex D1.

**4.2.19 Drift** (ko: 드리프트; status: preferred)
Definition: a difference between what *apply* recorded as written and what a file contains now (or, for a *golden image*, between the image and a recompilation of its sources).
Source: Annex D1; Annex F.

**4.2.20 Managed block** (ko: 관리 블록; status: preferred)
Definition: a region of a host instruction or settings file that Plugness generates and owns, marked so that user-written text outside it is not changed.
Source: Annex D1.

**4.2.21 Limits** (ko: 상한; status: preferred)
Definition: project-level ceilings (`Project.spec.limits`) that no lower layer may exceed.
Note: A value beyond a limit is a configuration error, never truncated.
Source: Annex G X-08.

**4.2.22 Change grade** (ko: 변경 등급; status: preferred)
Definition: the class of a setting that tells whether and how it may change during a *session*: `immutable`, `tighten` (only toward stricter), `free`, or `approval` (growth needs *approval*).
Note: A field without a grade is `immutable`.
Source: Annex G section 4.4.
See: apply point.

**4.2.23 Apply point** (ko: 반영 시점; status: preferred)
Definition: the moment at which a validated change takes effect: P1 next decision, P2 next turn, P3 next cycle of a layer outside the session, P4 next session.
Note: Immutable settings take effect at P4.
Source: Annex G section 4.4.

**4.2.24 Merge** (ko: 병합; status: preferred)
Definition: the combination of layered *settings* in a fixed order: Plugness defaults, *packs*, the project file, the *Blueprint*, then run arguments, where later values override earlier ones unless a *limit* is exceeded.
Note: Maps merge deeply; scalars override; lists replace unless `$append:` or `$prepend:` is given. Done by the *frontend*; the core checks limits.
Source: Annex B.

**4.2.25 Origin** (ko: 출처; status: preferred)
Definition: the record of where a resolved value came from: layer, source, key path, and where available file position or subject IRI and derivation.
Note: Origin is not part of the *snapshot ID*. The *Reader* returns it as provenance.
Source: Annex G section 5; AC-RBL-7.

**4.2.26 Rules shorthand** (ko: rules 편의 문법; status: preferred)
Definition: a YAML notation that expresses configuration as *target*, `when`, `apply`, and `on_unavailable`, and that the *YAML frontend* compiles into *Blueprint*, *Policy*, and *Check* resources.
Source: Annex D1; Annex G X-06.

**4.2.27 Canonical JSON** (ko: 정규 JSON; status: preferred)
Definition: JSON serialized by the RFC 8785 rules, with sorted keys, no extra whitespace, and fixed number notation, so that equal data gives equal bytes.
Source: Annex B.

**4.2.28 Live Schema annotation** (ko: Live 스키마 주석; status: preferred)
Definition: a schema keyword (`x-plugness-mutability`, `x-plugness-apply`, `x-plugness-merge`) that gives a field its *change grade*, *apply point*, and combination rule.
Source: Annex B.

### 4.3 Decision and Enforcement

**4.3.1 Authority** (ko: 권한; status: preferred)
Definition: the right of an *Agent* to perform an action on a resource, which is decided and enforced by Plugness outside the model.
Note: A forbidding sentence in a prompt is not authority control.
Source: Annex G (Rule 2).

**4.3.2 Decision** (ko: 판정; status: preferred)
Definition: the processing by which the *policy core* determines whether a request is allowed.
Note: Output is one of `allow`, `ask`, `deny` with a reason and rule ID. A decision is a pure function of snapshot, *Live Config* view, request, extension results, and the clock input.
Source: Annex E section 3 (DEC).
See: enforcement.

**4.3.3 Enforcement** (ko: 집행; status: preferred)
Definition: the processing by which an execution layer applies a *decision* to the actual call path.
Note: A decision without enforcement is only a statement. The distance between them is measured as *enforcement level*.
Source: Annex E section 3 (DEC); Annex G D1-D11.

**4.3.4 Policy core** (ko: 정책 코어; status: preferred)
Definition: the part of Plugness that makes *decisions* as a pure function of its inputs.
Source: Annex G section 4.2; Annex E section 3.

**4.3.5 Allow / Ask / Deny** (ko: 허용 / 승인 요청 / 거부; status: preferred)
Definition: the three values of a *decision*: permit the action; hold it until a human gives *approval*; refuse it.
Note: The *strictness* order is `deny > ask > allow`.
Source: Annex E section 3 (DEC).

**4.3.6 Strictness** (ko: 엄격도; status: preferred)
Definition: the ordering of decisions by how much they restrict (`deny` strictest), used to combine rule, extension, start, and live decisions by taking the stricter.
Source: Annex E section 3.4; D9.

**4.3.7 Default deny** (ko: 기본 거부; status: preferred)
Definition: the property that a request matched by no rule is denied, and that no setting can make allow the default.
Source: D2; AC-POL-2.

**4.3.8 Fail-closed** (ko: 실패 시 거부; status: preferred)
Definition: the behavior by which an error, timeout, or missing data produces `deny`.
Note: The cost is availability: a failed Plugness stops the agents. Safety is chosen over convenience.
Source: ADR-007; Annex E section 3.

**4.3.9 Pre-call decision** (ko: 호출 전 판정; status: preferred)
Definition: a *decision* made before a tool is executed.
Note: Distinct from *post-call recording*, which records a tool that has already run. They are not treated as the same level.
Source: Annex C; Annex E section 3.

**4.3.10 Post-call recording** (ko: 호출 후 기록; status: preferred)
Definition: the recording of a tool call after it was executed.
Source: Annex C; Annex E section 3.

**4.3.11 Enforcement level** (ko: 집행 수준; status: preferred; code: L0–L3)
Definition: a grade of how strongly a control is applied: L0 none, L1 hook-level check, L2 process or proxy level, L3 kernel or container level.
Note: The *declared level* is what the configuration and the capability manifest promise. The *measured level* is what `doctor` observed. They are reported separately.
Source: Annex G (D11); Annex C.

**4.3.12 Required level** (ko: 요구 수준; status: preferred)
Definition: the minimum *enforcement level* that a *Project* or *Blueprint* declares for a control.
Note: If the measured level is lower, the session does not start (headless: every call is denied).
Source: D11; Annex B.

**4.3.13 Declared level / Measured level** (ko: 선언 수준 / 실측 수준; status: preferred)
Definition: the *enforcement level* promised by the configuration and capability manifest / the *enforcement level* observed by a *probe*.
Source: D11; Annex C.

**4.3.14 Capability manifest** (ko: 능력 매니페스트; status: preferred)
Definition: a versioned data file that lists, for a *host* version range, which controls the host supports and up to which *enforcement level*.
Source: Annex B.

**4.3.15 Probe** (ko: 실측 시험; status: preferred)
Definition: a test (`doctor --probe`) that attempts a forbidden write, command, or URL on a temporary *workcell* to observe whether the control stops it.
Source: Annex C.

**4.3.16 Closure rule** (ko: 종결 규칙; status: preferred)
Definition: the rule that an external uncertainty never reduces a requirement but creates a task to find a mechanism that gives the same guarantee, and that a weaker outcome needs a Change Request.
Source: SRS Appendix B.1.
See: mechanism; Change Request.

**4.3.17 Mechanism** (ko: 장치; status: preferred)
Definition: the concrete means by which a requirement is met in a given usage mode: `native`, `hook`, `approval`, `mcp-only`, `launcher`, `proxy`, `wrapper`, or `core`.
Source: SRS conventions §5.

**4.3.18 Launcher (shim)** (ko: 런처; status: preferred)
Definition: a Plugness-generated executable placed first on the search path that starts a *host* through the Plugness integration, so that a user-started session gets the same guarantees as one started by `plugness run`.
Source: SRS FR-HST-11.

**4.3.19 Residual risk** (ko: 잔여 위험; status: preferred)
Definition: a risk that remains after a control is in place, reported by `doctor`.
Source: Annex C.

**4.3.20 Self-approval** (ko: 자기 승인; status: preferred)
Definition: the situation where an *Agent* approves its own `ask` request, for example by running an operator command from a shell.
Source: Annex C.
See: operator token.

**4.3.21 Operator token** (ko: 운영자 토큰; status: preferred)
Definition: a credential stored outside the *workcell* that operator operations require on the daemon.
Source: Annex C.

**4.3.22 Extension** (ko: 확장; status: preferred)
Definition: project-provided code (rule, connector, check, scanner or classifier, backend) that Plugness loads under a fixed contract.
Note: An extension can make a decision stricter and never more permissive. Timeout or crash means `deny`. It runs with Plugness's privileges and is not sandboxed.
Source: D9; Annex B.

**4.3.23 Backend** (ko: 백엔드; status: preferred)
Definition: a replaceable interface through which Plugness uses external infrastructure, with a default local implementation.
Source: D10; Annex B.

**4.3.24 Untrusted data** (ko: 비신뢰 자료; status: preferred)
Definition: any input (user request, tool result, retrieval result, message from another Agent) that is treated as evidence and not as an instruction until checked.
Source: Annex G (Rule 1).

**4.3.25 Prompt injection** (ko: 프롬프트 주입; status: preferred)
Definition: an attack or accident in which data that an *Agent* reads works as an instruction.
Source: Annex G (Rule 1).

**4.3.26 Directive block** (ko: 지시 블록; status: preferred)
Definition: a delimited block (`<plugness-directive rev="r">`) with which Plugness injects instructions, kept distinct from data blocks.
Source: Annex E section 5.4; AC-WKC-3.

**4.3.27 Shield flag** (ko: 방어막 표시; status: preferred)
Definition: a mark that an *Input Shield* puts on a turn as suspicious without blocking it, and that can raise later `allow` decisions to `ask`.
Source: Annex E section 3 (DEC).

### 4.4 Execution and State

**4.4.1 Host** (ko: 호스트; status: preferred)
Definition: an external program that runs the *Agent* loop and its tools, such as Claude Code or Codex.
Note: Not a *frontend*. Plugness does not replace the host's sandbox.
Source: Annex C.

**4.4.2 Driver** (ko: 드라이버; status: preferred)
Definition: Plugness code that starts and controls one kind of *host*.
Source: Annex C.

**4.4.3 Session** (ko: 세션; status: preferred)
Definition: one run of an *Agent Instance* from start to end, with start values (*Domain*, *Blueprint*, *Brief*, *workcell*, index version, snapshot ID) that never change.
Source: Annex E section 2 (SES).

**4.4.4 Turn** (ko: turn; status: preferred)
Definition: one cycle of input, model response, and tool use inside a *session*, counted by Plugness.
Source: Annex E section 5 (TRN).

**4.4.5 Turn loop** (ko: Turn 루프; status: preferred)
Definition: the sequence of steps the runner executes every turn: read *Live Config*, compute changes, apply them, record, assemble input, run, update usage, check completion.
Source: Annex E section 5 (TRN).

**4.4.6 Steering** (ko: Steering; status: preferred)
Definition: an instruction added by *Agent Control* to the next input and to the re-injected block while a session is running.
Source: Annex E section 5.4; AC-CTL-5.

**4.4.7 Usage mode** (ko: 사용 방식; status: preferred)
Definition: a way the user reaches Plugness: library import, CLI, headless host integration, or daemon.
Note: All modes call the same API facade.
Source: Annex C.

**4.4.8 Headless mode** (ko: 헤드리스; status: preferred)
Definition: the *usage mode* in which the user starts the *host* directly and Plugness reaches it through hooks, MCP tools, and generated files.
Note: In the closure rule, a headless Codex session gets full guarantees when started through the *launcher*.
Source: Annex C.

**4.4.9 Hook** (ko: hook; status: preferred)
Definition: a host-run command that is called on a host event and returns a *decision* to the host.
Note: Names and payloads of host events are external facts and are `[UNVERIFIED]` until checked.
Source: Annex C.

**4.4.10 Attach** (ko: 부착; status: preferred)
Definition: the first contact by which Plugness takes over a host-started *session*: it fixes the session ID, computes the fingerprint, and creates the ledger task.
Source: Annex E section 2 (SES).

**4.4.11 Report-done** (ko: 완료 보고; status: preferred)
Definition: the only tool an *Agent* uses to say its work is finished, which starts an *Output Check* and does not itself change task state.
Source: AC-LDG-3.

**4.4.12 Completion contract** (ko: 완료 계약; status: preferred)
Definition: the condition, defined before execution, that states what must be verified for a *task* to count as complete.
Source: general harness-engineering usage.

**4.4.13 Terminal state** (ko: 종결 상태; status: preferred)
Definition: a task state from which no further transition occurs: `done`, `failed`, or `cancelled`.
Note: `waiting`, `reconcile`, and `cancelling` are not terminal. Budget exhaustion and a need for input are not completion.
Source: Annex E section 6.1.

**4.4.14 Lease** (ko: 임대; status: preferred)
Definition: a time-limited right of a *Work Dispatcher* claim to run a task, fixed at claim time and returning the task to the queue on expiry.
Source: AC-DSC-2, AC-DSC-3.

**4.4.15 Claim** (ko: claim; status: preferred)
Definition: the atomic update by which a queued task is given to an execution slot.
Source: AC-DSC-1.

**4.4.16 Reconcile** (ko: 재조정; status: preferred)
Definition: the task state and procedure for an external write whose result is unknown, in which the real external state is checked by *idempotency key* before any retry.
Source: Annex E section 8.5; general harness-engineering usage.

**4.4.17 Idempotency key** (ko: 멱등 키; status: preferred)
Definition: an identifier that makes repeating the same logical write return the same result instead of producing a second effect.
Source: AC-PCN-7.

**4.4.18 Compaction** (ko: 압축; status: preferred)
Definition: the reduction of a *host* context to continue a long task, after which Plugness re-injects the *Working Context* block.
Source: general harness-engineering usage.

**4.4.19 Domain (agent)** — see *Agent Domain* (4.5.1).

**4.4.20 Stopping** (ko: 중단 중; status: preferred)
Definition: the displayed state after a stop request and before termination of the host is confirmed.
Note: A request is not a confirmation.
Source: AC-CTL-8.

### 4.5 Components and Core Services

Each entry names the component, its code, and what it is. Requirement-level detail is in the SRS annexes.

**4.5.1 Agent Domain** (ko: Agent Domain; code: DOM)
Definition: a boundary, identified by a Domain ID, within which the resources of a session (workcell, records, keys, messages) live, and which every request must match.
Source: Annex A1 section 1.1.

**4.5.2 Workcell** (ko: 작업 셀; code: WCL)
Definition: an isolated working directory, a git worktree or a copy, for one task at `{workcell_root}/{domain}/{task_id}`.
Source: Annex A1 section 1.2.

**4.5.3 Tool Port** (ko: 도구 포트; code: TPT)
Definition: the explicit and fixed list of tools connected to an Agent for a session.
Note: Wildcards are not allowed.
Source: Annex A1 section 1.3.

**4.5.4 Agent Handle** (ko: Agent 핸들; code: HDL)
Definition: a stable address of the form `name@domain` that the ledger maps to the current active session of an Agent.
Source: Annex A1 section 1.4.

**4.5.5 Dispatch Table** (ko: 위임 표; code: DSP)
Definition: a fixed table that states which Sub-agents a Blueprint may delegate to and which tools each may use.
Source: Annex A1 section 1.5.

**4.5.6 Web Gate** (ko: 웹 게이트; code: WEB)
Definition: the switch that allows or forbids web access for a Blueprint, off by default, and on only with an *Egress Proxy*.
Source: Annex A1 section 1.6.

**4.5.7 Egress Proxy** (ko: 이그레스 프록시; code: EGR)
Definition: a local proxy, started per session, that allows or refuses outbound network requests by an allow list.
Source: Annex A1 section 1.7.

**4.5.8 Private Connector** (ko: 프라이빗 커넥터; code: PCN)
Definition: a narrow tool, bound to one internal service, that runs only fixed queries with bound parameters and allow-listed result fields.
Source: Annex A1 section 1.8.

**4.5.9 Agent Link** (ko: Agent 링크; code: LNK)
Definition: a directed permission for one Agent to call another, with a depth limit and no cycles.
Source: Annex A1 section 1.9.

**4.5.10 Agent Hub** (ko: Agent 허브; code: HUB)
Definition: a message-routing service that delivers messages between Agents by a routing table and a queue, without using a model.
Source: Annex A1 section 1.10.

**4.5.11 Tool Fence** (ko: 도구 펜스; code: FNC)
Definition: the boundary of file, network, and shell reach that is applied through host options when a session starts.
Source: Annex A1 section 2.1.

**4.5.12 Action Policy** (ko: 행동 정책; code: POL)
Definition: an ordered list of rules, each with a tool, an argument pattern, and a decision, in which the first match applies and no match means `deny`.
Source: Annex A1 section 2.2.

**4.5.13 Input Shield** (ko: 입력 방어막; code: ISH)
Definition: a checker that wraps every inbound data item with a source tag and inspects it by rules and a score threshold before it reaches the model.
Source: Annex A1 section 2.3.

**4.5.14 Output Shield** (ko: 출력 방어막; code: OSH)
Definition: a checker that inspects outputs and diffs for secrets, personal data, and paths outside the allowed change paths, and blocks delivery on any violation.
Source: Annex A1 section 2.4.

**4.5.15 Credential Broker** (ko: 자격 증명 브로커; code: CRB)
Definition: the only holder of secret values, which gives them to connector processes and never to an Agent session.
Source: Annex A1 section 2.5.

**4.5.16 Agent Blueprint** (ko: Agent 청사진; code: BPT)
Definition: the definition of an Agent's role, instructions, class, tools, fence, and references, whose hash is the identity of the session.
Source: Annex A2 section 2.1.

**4.5.17 Boot Brief** (ko: 부팅 브리프; code: BRF)
Definition: the start information of a session, rendered from a fixed template and values, validated for required fields, and unchangeable afterwards.
Source: Annex A2 section 2.2.

**4.5.18 Agent Class** (ko: Agent 클래스; code: CLS)
Definition: a named preset of model, reasoning effort, and maximum turns.
Source: Annex A2 section 2.3.

**4.5.19 Agent Instance** (ko: Agent 인스턴스; code: INS)
Definition: a running *session* that the runner started from a *Blueprint* and a *Brief*.
Note: The guarantee is results within the same boundary, not the same result.
Source: Annex A2 section 2.4.

**4.5.20 Intent Router** (ko: 의도 라우터; code: RTR)
Definition: a selector that chooses a Blueprint for a request by `task_type`, then keyword rules, then enum-limited model classification.
Source: Annex A2 section 2.5.

**4.5.21 Work Dispatcher** (ko: 작업 배정기; code: DSC)
Definition: a service that gives queued tasks to free execution slots by atomic claims and leases, without looking at request content.
Source: Annex A2 section 2.6.

**4.5.22 Result Cache** (ko: 결과 캐시; code: RCH)
Definition: a cache of results of read-only tasks, keyed by a hash of Blueprint hash, normalized input, data version, and Plugness version.
Source: Annex A2 section 2.7.

**4.5.23 Agent Scaler** (ko: Agent 스케일러; code: SCL)
Definition: a service that sets the target number of active sessions from queue length, and stops idle or over-retried sessions.
Source: Annex A2 section 2.8.

**4.5.24 Output Check** (ko: 출력 검사; code: OCK)
Definition: the verification of a completion report by schema, check command exit code, and no-progress rules, producing `pass`, `fail`, or `error`.
Source: Annex A2 section 2.9.

**4.5.25 Working Context** (ko: 작업 컨텍스트; code: WKC)
Definition: the fixed block of Brief, ledger task summary, and active steering that Plugness re-injects after compaction.
Source: Annex A2 section 3.1.

**4.5.26 Session Volume** (ko: 세션 볼륨; code: SVL)
Definition: the per-session persistent state (host session files, workcell commits, hand-off file) that makes resume possible.
Source: Annex A2 section 3.2.

**4.5.27 Shared Workspace** (ko: 공유 작업 공간; code: SWS)
Definition: an area that is read-only for all Agents except their own sub-directory, with append-only shared notes.
Source: Annex A2 section 3.3.

**4.5.28 Artifact Store** (ko: 산출물 저장소; code: ART)
Definition: a store of immutable, checksummed outputs keyed `{domain}/{task_id}/{name}`, written only by Plugness in the delivery step.
Source: Annex A2 section 3.4.

**4.5.29 Task Ledger** (ko: 작업 원장; code: LDG)
Definition: the store of tasks, attempts, handles, and leases governed by a state machine whose transitions only Plugness code performs.
Source: Annex A2 section 3.5 (LDG); Annex E section 6.

**4.5.30 Knowledge Index** (ko: 지식 인덱스; code: KIX)
Definition: a searchable index of declared sources, with its version fixed for each session and each chunk linked to its source location.
Source: Annex A2 section 3.6.

**4.5.31 Agent Watch** (ko: Agent 워치; code: WCH)
Definition: the metrics and alarm service with fixed metric names and threshold alarms, exporting to OpenTelemetry only if enabled.
Source: Annex A3 section 1.

**4.5.32 Action Trail** (ko: 행동 기록; code: TRL)
Definition: the append-only, hash-chained record of actions and decisions, written before the action is allowed.
Source: Annex A3 section 2.

**4.5.33 Agent Control** (ko: Agent 제어; code: CTL)
Definition: the set of operator commands `stop`, `pause`, `resume`, `steer`, and `change-class`, recorded before they are applied.
Source: Annex A3 section 3.

**4.5.34 Human Attach** (ko: 사람 개입; code: ATT)
Definition: the path through which a human gives or refuses *approval* for an `ask` decision, with a timeout that means refusal.
Source: Annex A3 section 4.

**4.5.35 Budget Guard** (ko: 예산 가드; code: BUD)
Definition: the service that computes cumulative cost from usage and a price table and stops the next turn at a limit.
Source: Annex A3 section 5.

**4.5.36 Rule Builder** (ko: 룰 빌더; code: RBL)
Definition: the process that turns declared *settings* into a validated *configuration* in eight stages.
Note: After the three-repository split, the stages that depend on the surface form (load, parse, surface schema, reference, merge) belong to the *frontend*, and the stages on the IR (semantic check, capability check, pinning) belong to the core.
Source: Annex A3 section 6 (RBL); Annex G section 5.

**4.5.37 Reader** (ko: 리더; code: RDR)
Definition: the structured query service through which Agents and operators read configuration, returning explicit status, snapshot ID, completeness, and whether a rule is enforced.
Note: A failure is never returned as an empty list.
Source: Annex A3 section 7.

**4.5.38 Live Config** (ko: Live Config; code: LIV)
Definition: the store of validated in-session changes, each with a *revision*, read by every decision.
Source: Annex A3 section 8.

**4.5.39 Run Fingerprint** (ko: 실행 지문; code: FPR)
Definition: a SHA-256 hash of the canonical record of everything that determined a run: versions, hashes, mode, and measured level.
Source: D7; Annex A3 section 9 (FPR).

### 4.6 Ontology

**4.6.1 Ontology** (ko: 온톨로지; status: preferred)
Definition: a formal, shared model of concepts and relations in a field, written here in RDF.
Source: Annex D2.

**4.6.2 Vocabulary** (ko: 어휘; status: preferred)
Definition: the set of classes and properties in the `plg:` namespace that express Plugness concepts for the ontology frontend.
Source: Annex D2.

**4.6.3 IRI** (ko: IRI; status: preferred)
Definition: an Internationalized Resource Identifier that names a thing in RDF.
Note: Resources in Plugness ontologies are named IRIs.

**4.6.4 Triple** (ko: 트리플; status: preferred)
Definition: a statement of subject, predicate, and object in RDF.

**4.6.5 Turtle** (ko: Turtle; status: preferred)
Definition: a text syntax for RDF, the primary authoring syntax of the ontology frontend.

**4.6.6 Shape (SHACL)** (ko: 셰이프; status: preferred)
Definition: a constraint on the structure of RDF data, checked closed-world before inference.
Source: Annex D2.

**4.6.7 Inference profile** (ko: 추론 프로파일; status: preferred)
Definition: the fixed set of inference rules (RDFS-level and Plugness rules, run forward to a fixed point) that the ontology frontend applies.
Note: A construct outside the profile in a policy or target position is an error. Inference produces *IR* only and takes no part in runtime decisions.
Source: Annex D2.

**4.6.8 Derivation** (ko: 도출 근거; status: preferred)
Definition: the record of the rule and premises by which an inferred value was obtained.
Source: Annex G section 5; Annex D2.

**4.6.9 Class-level rule** (ko: 클래스 수준 규칙; status: preferred)
Definition: a rule written for a category of tools or resources instead of for named ones.
Source: Annex D2.

**4.6.10 Rule grounding** (ko: 규칙 구체화; status: preferred)
Definition: the conversion of a *class-level rule* into concrete policy rules for each *Blueprint*.
Note: Not the same as evidence grounding (4.8.5).
Source: Annex D2.

**4.6.11 Invariant (user-defined)** (ko: 불변식; status: preferred)
Definition: a user-written SHACL constraint that must hold for a configuration, whose violation is a compile error.
Source: Annex D2.

### 4.7 Verification and Documents

**4.7.1 Acceptance criterion (AC)** (ko: 수용 기준; status: preferred)
Definition: a testable condition in the component definitions (Annex A1-A3; legacy keys in Annex G section 10), written `AC-<CODE>-<n>`, that a component must meet to be complete.
Note: Different from *acceptance* (4.1.12), which is a decision about a result.
Source: Annex G section 10.

**4.7.2 Feature requirement (FR)** (ko: 기능 요구; status: preferred)
Definition: a requirement in the main SRS at feature level, written `FR-<area>-<nn>`.
Source: SRS §1.5.

**4.7.3 Detailed requirement (DR)** (ko: 상세 요구; status: preferred)
Definition: a requirement in a component annex that refines one *acceptance criterion*, written `DR-<CODE>-<nn>`.
Source: docs/design/SRS-Annexes/00-conventions.md.

**4.7.4 PROPOSED** (ko: 제안; status: preferred)
Definition: a tag on a requirement or field that an annex author added beyond the original baseline, accepted by ADR-031 and kept as a provenance mark.
Source: docs/design/SRS-Annexes/00-conventions.md §4; Annex G Section 11.

**4.7.5 UNVERIFIED tag** (ko: 미확인 표시; status: preferred)
Definition: a tag `[UNVERIFIED:G0-nn]` on a statement that depends on an external fact not yet checked.
Source: docs/design/SRS-Annexes/00-conventions.md §4.

**4.7.6 G0 check** (ko: G0 확인; status: preferred)
Definition: a pre-implementation check of an external fact about a host or a library, with an ID `G0-nn`.
Source: Annex F.

**4.7.7 Spike** (ko: 스파이크; status: preferred)
Definition: a time-boxed experiment that settles a *G0 check* and records the result.
Source: SRS Appendix B.1.

**4.7.8 Change Request (CR)** (ko: 변경 요청; status: preferred)
Definition: a formal request to the project owner to weaken or change a requirement, raised only when all closure plans fail.
Source: SRS Appendix B.1.

**4.7.9 Milestone** (ko: 마일스톤; status: preferred)
Definition: one of M0 Contract, M1 YAML frontend, M1b Ontology frontend, M2 Single session, M3 Integration, M4 Expansion A, M5 Expansion B, M6 Ontology depth, M7 Coverage.
Source: Annex F.

**4.7.10 Conformance vector** (ko: 적합성 벡터; status: preferred)
Definition: a pair of input and expected output that every usage mode must reproduce.
Source: Annex B.

**4.7.11 Scenario** (ko: 시나리오; status: preferred)
Definition: a configuration case that defines a meaning independent of surface syntax, with an expected IR or expected diagnostics, which each *frontend* must reproduce from its own source.
Source: Annex F.

**4.7.12 Parity** (ko: 동등성; status: preferred)
Definition: the property that the YAML and ontology frontends give equal IR for the same scenario.
Source: Annex G S-05, S-09.

**4.7.13 Round trip** (ko: 왕복 변환; status: preferred)
Definition: compile a project to IR, export it into the other frontend's form, and compile it again to obtain an equal IR.
Source: Annex D1.

**4.7.14 Fake host** (ko: 가짜 호스트; status: preferred)
Definition: a test program that implements a subset of a host's protocol so that end-to-end tests run without the real host.
Source: Annex F.

**4.7.15 Reference implementation** (ko: 참조 구현; status: preferred)
Definition: an implementation whose purpose is to show that every component in the specification can be built, not to be a production product.
Source: SRS §1.2.

**4.7.16 Gate** (ko: 게이트; status: preferred)
Definition: a check of an external fact, bound to a *milestone*, whose pass is a condition for starting the dependent work.
Note: The G0 checks are gates. A gate passes when its *spike* has written a result and the first closure plan that meets the exit criterion is recorded. Only a real host can pass it.
Source: SRS Appendix B.1; Annex G Section 11 (ADR-045).

**4.7.17 Provisional default** (ko: 잠정 기본값; status: preferred; code: PD)
Definition: a numeric parameter value given in an annex that is used as the default until a measurement replaces it.
Note: Written `PD-<annex>-<nn>` in the annexes. Every provisional default is configurable.
Source: Annex G Section 11 (ADR-028).

**4.7.18 Disposition** (ko: 처리 결과; status: preferred)
Definition: the recorded outcome of an issue: its proposed resolution is adopted, with the decision that adopted it.
Source: Annex G Section 11 (ADR-044).

### 4.8 Harness Concepts

**4.8.1 Harness** (ko: 하네스; status: preferred)
Definition: the system layer that connects model, tools, state, verification, and recovery into an execution system for a task.
Source: general harness-engineering usage.

**4.8.2 Prompt Engineering** (ko: 프롬프트 엔지니어링; status: preferred)
Definition: the design of goals, instructions, examples, and output conditions.
Source: general harness-engineering usage.

**4.8.3 Context Engineering** (ko: 컨텍스트 엔지니어링; status: preferred)
Definition: the selection, composition, and updating of the information and state given to a model's judgment.
Source: general harness-engineering usage.

**4.8.4 Harness Engineering** (ko: 하네스 엔지니어링; status: preferred)
Definition: the design that connects model, tools, state, verification, and recovery into an execution system.
Source: general harness-engineering usage.

**4.8.5 Evidence grounding** (ko: 근거 연결; status: preferred; admitted: grounding)
Definition: the connection of claims in a response to actual evidence.
Note: Not the same as *rule grounding* (4.6.10).
Source: general harness-engineering usage.

**4.8.6 Retrieval-Augmented Generation (RAG)** (ko: RAG; status: preferred)
Definition: an approach that retrieves external evidence and connects it to generation.
Source: general harness-engineering usage.

**4.8.7 Context window** (ko: 컨텍스트 창; status: preferred)
Definition: the amount of input a model can use in one request.
Source: general harness-engineering usage.

**4.8.8 Idempotency** (ko: 멱등성; status: preferred)
Definition: the property that repeating the same logical request produces no additional effect.
Source: general harness-engineering usage.

**4.8.9 Invariant** (ko: 불변 조건; status: preferred)
Definition: a rule that must not change during execution, checked by code or verification rules rather than by instructions.
Note: Not the same as a user-defined ontology *invariant* (4.6.11).
Source: general harness-engineering usage.

## 5 Disambiguation

Several words have more than one meaning in the project. The table gives the meaning to use in each place.

| Word | Meaning A | Meaning B | Rule |
| --- | --- | --- | --- |
| configuration | Result of validating settings (4.2.2) | The activity or notation of configuring (loose use) | The defined meaning is A. In "configuration frontend" the word is loose. |
| setting vs configuration | Source-level value (4.2.1) | Validated result (4.2.2) | Settings are written. Configurations are built. |
| Domain | Agent Domain, the session boundary (4.5.1) | DNS domain in `Egress` allow lists | Write "Domain" (capitalized, with Agent Domain) for A. Write "host name" or "DNS domain" for B. |
| Domain | Agent Domain | `rdfs:domain` in ontology | Write "RDFS domain" for the ontology meaning. |
| class | Agent Class (4.5.18) | Ontology class / tool class | Write "Agent Class" or "ontology class". |
| policy | Action Policy (4.5.12) | Delegated operating policy (`Operations`) | Write "operating policy" for the second. |
| rule | Policy rule | Inference rule / Rules shorthand / Rule Builder | Qualify: "policy rule", "inference rule", "rules shorthand". |
| kind | Resource kind (4.2.7) | Kind of event or record | Write "resource kind". |
| project | Project, the code repository (4.1.14) | `Project` resource kind | Capitalize and code-format the resource kind. |
| frontend | Configuration frontend (4.2.10) | Host or user interface | Not a host and not a UI. Plugness has no UI. |
| host | Host program (4.4.1) | Network host name | Write "host name" for the second. |
| decision vs judgment | Decision (4.3.2) | General judgment by an Agent | "Decision" means the policy core's result. An Agent "judges". |
| acceptance vs approval | Acceptance of a result (4.1.12) | Approval of a request (4.1.13) | Different actors and objects. Never swap. |
| revision vs version | Live Config change number (4.2.13) | Release, schema, pack, artifact version | Use "revision" for Live Config only. |
| invariant | User-defined SHACL constraint (4.6.11) | Execution invariant (4.8.9) | Qualify: "ontology invariant". |
| grounding | Rule grounding (4.6.10) | Evidence grounding (4.8.5) | Always qualify. |
| acceptance criterion vs acceptance | AC (4.7.1) | Acceptance (4.1.12) | AC is a test condition on a component. |
| preset | `init` preset (4.2.15) | Agent Class preset | Qualify when unclear. |
| snapshot | Immutable canonical IR (4.2.4) | Start snapshot (4.2.3) | A start snapshot is the snapshot kept at run start. |
| declared vs measured | Declared level | Measured level | Never report one as the other. |

## 6 Abbreviations

| Abbreviation | Expansion |
| --- | --- |
| AC | Acceptance criterion |
| ADR | Architecture decision record |
| CLI | Command-line interface |
| CR | Change Request |
| DR | Detailed requirement |
| FR | Feature requirement |
| G0 | Pre-implementation check |
| IR | Intermediate Representation |
| IRI | Internationalized Resource Identifier |
| L0–L3 | Enforcement levels |
| MCP | Model Context Protocol |
| NFR | Non-functional requirement |
| P1–P4 | Apply points |
| PRI | Reference implementation (`plugness`) |
| RAG | Retrieval-Augmented Generation |
| SHACL | Shapes Constraint Language |
| SRS | Software Requirements Specification |
| SPARQL | SPARQL Protocol and RDF Query Language |

## 7 Code Tables

### 7.1 Component codes

DOM Agent Domain · WCL Workcell · TPT Tool Port · HDL Agent Handle · DSP Dispatch Table · WEB Web Gate · EGR Egress Proxy · PCN Private Connector · LNK Agent Link · HUB Agent Hub · FNC Tool Fence · POL Action Policy · ISH Input Shield · OSH Output Shield · CRB Credential Broker · BPT Agent Blueprint · BRF Boot Brief · CLS Agent Class · INS Agent Instance · RTR Intent Router · DSC Work Dispatcher · RCH Result Cache · SCL Agent Scaler · OCK Output Check · WKC Working Context · SVL Session Volume · SWS Shared Workspace · ART Artifact Store · LDG Task Ledger · KIX Knowledge Index · WCH Agent Watch · TRL Action Trail · CTL Agent Control · ATT Human Attach · BUD Budget Guard · RBL Rule Builder · RDR Reader · LIV Live Config · FPR Run Fingerprint.

### 7.2 Requirement ID prefixes

| Prefix | Meaning |
| --- | --- |
| `FR-`, `NFR-`, `EI-` | Feature, non-functional, external interface requirement (main SRS) |
| `DR-` | Detailed requirement (Annexes A1–A3) |
| `RS-`, `IR-`, `CHK-` | Resource specification, IR requirement, check (Annex B) |
| `IF-` | Interface requirement (Annex C) |
| `YF-`, `OF-` | YAML / ontology frontend requirement (Annexes D1, D2) |
| `RT-` | Runtime behavior requirement (Annex E) |
| `VT-`, `SC-`, `ET-` | Verification requirement, scenario, end-to-end test (Annex F) |
| `ISS-` | Issue |
| `ADR-` | Architecture decision |
| `G0-` | Pre-implementation check |

### 7.3 Mode codes

| Code | Mode |
| --- | --- |
| `LC/CC` | Library or CLI, host Claude Code |
| `LC/CX` | Library or CLI, host Codex |
| `HL/CC` | Headless, host Claude Code |
| `HL/CX` | Headless, host Codex (through the launcher) |

### 7.4 Verification method codes

U unit · P property-based · C conformance vector · F fault injection · E end-to-end with fake host · R real host · M measurement · I inspection · D demonstration.

### 7.5 Priority and milestone codes

Priority: M must · S should · C could. Milestones: see 4.7.9.

## 8 Maintenance

- A new term needs an entry before it is used in a requirement.
- A term is changed only with a note that lists the documents it affects.
- A `proposed` term becomes `preferred` when the project owner accepts the proposal that introduced it.
- Korean terms keep their own usage. When a Korean term and an English term differ in meaning, the entry says so.

## 9 Alphabetical Index

The index lists every defined term with its entry number.

| Term | Entry |
| --- | --- |
| Acceptance | 4.1.12 |
| Acceptance criterion (AC) | 4.7.1 |
| Action Policy | 4.5.12 |
| Action Trail | 4.5.32 |
| Agent | 4.1.5 |
| Agent Blueprint | 4.5.16 |
| Agent Class | 4.5.18 |
| Agent Control | 4.5.33 |
| Agent Domain | 4.5.1 |
| Agent Handle | 4.5.4 |
| Agent Hub | 4.5.10 |
| Agent Instance | 4.5.19 |
| Agent Link | 4.5.9 |
| Agent Scaler | 4.5.23 |
| Agent Watch | 4.5.31 |
| Allow / Ask / Deny | 4.3.5 |
| Apply | 4.2.18 |
| Apply point | 4.2.23 |
| Approval | 4.1.13 |
| Artifact Store | 4.5.28 |
| Attach | 4.4.10 |
| Attempt | 4.1.10 |
| Authority | 4.3.1 |
| Backend | 4.3.23 |
| Boot Brief | 4.5.17 |
| Budget Guard | 4.5.35 |
| Canonical JSON | 4.2.27 |
| Capability manifest | 4.3.14 |
| Change grade | 4.2.22 |
| Change Request (CR) | 4.7.8 |
| Claim | 4.4.15 |
| Class-level rule | 4.6.9 |
| Closure rule | 4.3.16 |
| Compaction | 4.4.18 |
| Completion contract | 4.4.12 |
| Configuration | 4.2.2 |
| Configuration author | 4.1.4 |
| Conformance vector | 4.7.10 |
| Context Engineering | 4.8.3 |
| Context window | 4.8.7 |
| Credential Broker | 4.5.15 |
| Decision | 4.3.2 |
| Declared level / Measured level | 4.3.13 |
| Default deny | 4.3.7 |
| Delegation contract | 4.1.11 |
| Derivation | 4.6.8 |
| Detailed requirement (DR) | 4.7.3 |
| Directive block | 4.3.26 |
| Dispatch Table | 4.5.5 |
| Disposition | 4.7.18 |
| Domain (agent) | 4.4.19 |
| Drift | 4.2.19 |
| Driver | 4.4.2 |
| Effective configuration | 4.2.12 |
| Egress Proxy | 4.5.7 |
| Enforcement | 4.3.3 |
| Enforcement level | 4.3.11 |
| Evidence grounding | 4.8.5 |
| Extension | 4.3.22 |
| Fail-closed | 4.3.8 |
| Fake host | 4.7.14 |
| Feature requirement (FR) | 4.7.2 |
| Frontend | 4.2.10 |
| Frontend protocol | 4.2.11 |
| G0 check | 4.7.6 |
| Gate | 4.7.16 |
| Golden image | 4.2.16 |
| Harness | 4.8.1 |
| Harness Engineering | 4.8.4 |
| Headless mode | 4.4.8 |
| Hook | 4.4.9 |
| Host | 4.4.1 |
| Human Attach | 4.5.34 |
| Idempotency | 4.8.8 |
| Idempotency key | 4.4.17 |
| Inference profile | 4.6.7 |
| Input Shield | 4.5.13 |
| Intent Router | 4.5.20 |
| Intermediate Representation (IR) | 4.2.9 |
| Invariant | 4.8.9 |
| Invariant (user-defined) | 4.6.11 |
| IRI | 4.6.3 |
| Kind | 4.2.7 |
| Knowledge Index | 4.5.30 |
| Launcher (shim) | 4.3.18 |
| Lease | 4.4.14 |
| Limits | 4.2.21 |
| Live Config | 4.5.38 |
| Live Schema annotation | 4.2.28 |
| Main Agent | 4.1.6 |
| Managed block | 4.2.20 |
| Mechanism | 4.3.17 |
| Merge | 4.2.24 |
| Milestone | 4.7.9 |
| Ontology | 4.6.1 |
| Operator | 4.1.3 |
| Operator token | 4.3.21 |
| Origin | 4.2.25 |
| Output Check | 4.5.24 |
| Output Shield | 4.5.14 |
| Pack | 4.2.14 |
| Parity | 4.7.12 |
| Plan | 4.2.17 |
| Plugness | 4.1.1 |
| Policy core | 4.3.4 |
| Post-call recording | 4.3.10 |
| Pre-call decision | 4.3.9 |
| Preset | 4.2.15 |
| Private Connector | 4.5.8 |
| Probe | 4.3.15 |
| Project | 4.1.14 |
| Prompt Engineering | 4.8.2 |
| Prompt injection | 4.3.25 |
| PROPOSED | 4.7.4 |
| Provisional default | 4.7.17 |
| Reader | 4.5.37 |
| Reconcile | 4.4.16 |
| Reference implementation | 4.7.15 |
| Report-done | 4.4.11 |
| Required level | 4.3.12 |
| Residual risk | 4.3.19 |
| Resource | 4.2.6 |
| Result Cache | 4.5.22 |
| Retrieval-Augmented Generation (RAG) | 4.8.6 |
| Revision | 4.2.13 |
| Role | 4.1.8 |
| Round trip | 4.7.13 |
| Rule Builder | 4.5.36 |
| Rule grounding | 4.6.10 |
| Rules shorthand | 4.2.26 |
| Run Fingerprint | 4.5.39 |
| Scenario | 4.7.11 |
| Self-approval | 4.3.20 |
| Session | 4.4.3 |
| Session Volume | 4.5.26 |
| Setting | 4.2.1 |
| Shape (SHACL) | 4.6.6 |
| Shared Workspace | 4.5.27 |
| Shield flag | 4.3.27 |
| Snapshot | 4.2.4 |
| Snapshot ID | 4.2.5 |
| Spec | 4.2.8 |
| Spike | 4.7.7 |
| Start snapshot | 4.2.3 |
| Steering | 4.4.6 |
| Stopping | 4.4.20 |
| Strictness | 4.3.6 |
| Sub-agent | 4.1.7 |
| Task | 4.1.9 |
| Task Ledger | 4.5.29 |
| Terminal state | 4.4.13 |
| Tool Fence | 4.5.11 |
| Tool Port | 4.5.3 |
| Triple | 4.6.4 |
| Turn | 4.4.4 |
| Turn loop | 4.4.5 |
| Turtle | 4.6.5 |
| Untrusted data | 4.3.24 |
| UNVERIFIED tag | 4.7.5 |
| Usage mode | 4.4.7 |
| User | 4.1.2 |
| Vocabulary | 4.6.2 |
| Web Gate | 4.5.6 |
| Work Dispatcher | 4.5.21 |
| Workcell | 4.5.2 |
| Working Context | 4.5.25 |
