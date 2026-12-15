# Plugness Case Studies

> Languages: **English** | [한국어](../../user/case-studies/README.md) | [简体中文](../../zh-CN/case-studies/README.md)

This collection explains Plugness from the perspective of **someone adopting and operating Plugness**. Each case starts from a real day in one person's work—not from a feature list. The people delegating work (support agents, team leads, auditors) appear as characters inside each scenario.

For design background, see [Agent Ecosystem Design](../../reference/agent-ecosystem.md). For per-feature configuration and behavior, see the [Agent Ecosystem User Guide](../ecosystem/README.md).

## Reading Order and Structure

| Case | Protagonist | Core Question |
|---|---|---|
| [CS-A Delegating Bug Fixes to an Agent Team for the First Time](cs-a-first-agent-team.md) | Park Seoyeon, Backend Lead at a 5-person commerce startup | What must be locked down before trusting an Agent team for the first time? |
| [CS-B Customer Support Automation Handling Customer Data](cs-b-customer-data.md) | Kim Doyun, CS Platform Developer at a living-goods commerce company | Can you entrust an Agent with customer data and actions involving money? |
| [CS-C Weekly Reports Combining the Web and Internal Knowledge](cs-c-web-research.md) | Choi Haeun, AI Engineer on the Strategy Planning team | How do you let Agents read the open internet while preventing contamination and runaway cost? |
| [CS-D A Resident Developer Support Service Handling Hundreds of Requests a Day](cs-d-resident-service.md) | Lee Junho, SRE on the Developer Platform team at a SaaS company | How do you operate an Agent service that nobody watches continuously? |
| [CS-E Intervening During a Three-Day Migration](cs-e-live-intervention.md) | Han Jimin, Tech Lead on the Payments Platform team | Can you change a running Agent's direction and permissions without stopping it? |
| [CS-F A Shared Multi-Team Agent Platform and Audit](cs-f-shared-platform-audit.md) | Oh Hyunwoo, Platform Governance Engineer at a fintech company | How do you hold multiple teams' Agents to one baseline and prove what happened later? |

A is the smallest starting point. B and C expand the boundaries (data and external inputs). D and E cover operations (resident services and live intervention). F scales to the organizational level. You do not need to read them in order, though later cases mention earlier features in a single line with a link back.

## Structure of Each Case

| Section | Contents |
|---|---|
| 1. Characters and Situation | Who the protagonist is and what they are trying to do right now |
| 2. Without Plugness | Difficulties when using alternatives if they exist, or incidents that happen if none exist |
| 3. Best Practice | Actual configuration files and commands, plus representative outputs |
| 4. Walkthrough | Breaking the configuration into purpose-driven pieces to explain what each does and why it is needed |
| 5. Boundaries of This Case | What Plugness does not do for you |

## Feature Placement Principles

- Each case has **one core question**.
- Features are divided into **lead roles** (covered in depth in the Walkthrough) and **supporting roles** (mentioned in one line with a link to their lead case). Each case has 5–8 lead features.
- Every feature has **exactly one lead case**. Reading all six cases gives you one in-depth explanation of every feature.
- Every incident in Section 2 maps to at least one configuration piece in Section 3. Features with no corresponding incident are left out of that case.
- If the answer to "Could you tell this team it's fine to turn this feature off?" is "Yes," it is omitted—because these are best practices.

## Lead Case by Feature

| Area | Feature → Lead Case (Supporting Appearances in Parentheses) |
|---|---|
| Spaces & Relations | Agent Domain **F** · Workcell **A** (E) · Tool Port **A** · Agent Handle **D** (E) · Dispatch Table **A** · Web Gate **C** · Egress Proxy **C** (F) · Private Connector **B** · Agent Link **F** · Agent Hub **F** (D) |
| Boundaries & Permissions | Tool Fence **A** (E) · Action Policy **B** (E, F) · Input Shield **C** (B) · Output Shield **B** (A) · Credential Broker **B** (F) |
| Execution | Agent Blueprint **A** · Boot Brief **A** (E) · Agent Class **C** (E) · Agent Instance **A** · Intent Router **D** · Work Dispatcher **D** · Result Cache **C** · Agent Scaler **D** · Output Check **A** (C, E) |
| Information | Working Context **E** · Session Volume **E** · Shared Workspace **C** · Artifact Store **A** (F) · Task Ledger **D** (B, E) · Knowledge Index **C** |
| Observation & Intervention | Agent Watch **D** · Action Trail **F** (B, E) · Agent Control **E** · Human Attach **B** (E) · Budget Guard **D** (C, E) |
| Configuration & Principles | YAML Rule Builder & Conflict Diagnostics **A** · Reader **A** (F) · Enforcement Level Measurement & `doctor` **C** (A) · Config Merge Order (D8) & `Project.limits` **F** · Extension Code (D9) **F** (B) · Backend Replacement (D10) & Library Entry Point **D** · Live Config Tiers & Reflection Points **E** · Run Fingerprint **F** (A) · Default Deny (D2) **B** |
| Ecosystem Concepts | Role, Task, Instance, Attempt **A** · Submission vs. Acceptance **A** · Separation of Data and Instructions **C** (B) · Unacknowledged External Writes **B** · Parallelization & Single Writer **C** · Failure Cause Classification **D** · Stop Requests & Late Results **E** · Main Restart & Ownership **E** · SDK Selection **A** (E) |

## Commitments on Configuration and Output

- Configuration files follow the `plugness/v1alpha1` schema (`spec/ir/*.schema.json`). No fields outside the schema are used. A Blueprint's `tools` list includes only host built-in tools and `<connector>.<tool>`. `plugness_*` tools are attached automatically by Plugness according to role.
- Commands use the names from the current CLI (`plugness --help`) and Node bindings (`plugness` package). `live set` uses its actual format (`live set "<Kind>/<name>:spec.<key-path>" <JSON-value>`). Public task creation specifies the Blueprint via `tasks.delegate`; auto-routing `tasks.submit` is not supported. `read` responses and `{variable}` substitutions in Connector paths/`argv` are abbreviated for readability.
- **Outputs are illustrative examples.** Agents are non-deterministic, so wording and ordering vary even with the same configuration. Examples show what kind of output to expect. JSON snippets are trimmed to key fields. What does not change are the verdicts (allow, deny, approval request) and state transitions.
- Initial configuration blocks were validated with `validate` from the 2026-12-11 CLI build (`dist/m7-windows-x64-validated`). Referenced targets omitted from the docs (some Policies, Checks, etc.) were filled in with temporary files. Subsequent updates to CS-A/C were re-validated the same way. Digests in the text may be examples from before configuration edits. Exception: the Command Connector write tool in CS-E still emits a `PLG-6014` warning due to a gap in the current build (see CS-E for details).
- Each case states its verification status at the top, split into `Verified run` / `Design`. As of 2026-12-11, the only scope confirmed with an actual managed run is the single-implementer flow in CS-A ([run record](../../development/case-studies/codex-native-managed-run.md)). All other descriptions reflect the design baseline.
- Follow-up implementation audits identified wiring gaps in public `serve`/resume, parallel collision on a fixed Handle, and missing task-type enforcement. These documents state the current execution boundaries explicitly, and task-type enforcement was added in subsequent source updates. Previously distributed binaries do not automatically include those changes.

## Relationship to Existing Materials

In the 2026-12-11 live-model re-verification, the single-Codex fix flow was re-run, and Main's typed delegation was verified through child `queued` task creation after fixing a Dispatch/Link confusion discovered during live invocation. Automatic child execution, team review, and acceptance remain in the design scope.

[CS01–CS08](../../development/case-studies/feature-coverage.md) is the verification matrix holding per-feature test plans and results. [HC01–HC04](../../development/case-studies/README.md) is a composition guide for stacking a harness by feature group. This collection does not replace either of them. Read this collection first when you need a user-facing narrative, and check the verification matrix for concrete evidence.
