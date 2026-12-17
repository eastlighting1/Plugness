# Plugness Case Studies

> Languages: **English** | [한국어](../../user/case-studies/README.md) | [简体中文](../../zh-CN/case-studies/README.md)

This collection explains Plugness from the perspective of **someone adopting and operating it**. Each case starts from a real day in one person's work, not from a feature list. The people delegating work (support agents, team leads, auditors) appear as characters inside each scenario.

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

Every case study follows the same five-part arc.

1. **Characters and Situation:** Introduces the protagonist and the immediate problem they are trying to solve.
2. **Without Plugness:** Examines the concrete incidents that happen when relying on manual scripts or workarounds.
3. **Best Practice:** Presents the working configuration files, commands, and representative outputs.
4. **How This Configuration Prevents the Incidents:** Summarizes the core mechanisms in numbered takeaways tied directly to each incident.
5. **Boundaries of This Case:** Draws a clear line around what Plugness does not do for you.

## Feature Placement Principles

Each case centers on **one core question**. Features are split into **primary features** (5–8 per case, examined in depth) and **related features** (mentioned briefly with a link to their primary case). Because every feature has **exactly one primary case**, reading all six cases gives you one thorough explanation of every capability.

Every incident in Section 2 maps to at least one configuration piece in Section 3; features with no corresponding incident are left out.

## Primary Case by Feature

Below is where each feature is covered in depth, grouped by area, with related cases in parentheses.

- **Spaces & Relations**
  - Agent Domain (**F**), Agent Link (**F**), Agent Hub (**F**, related D)
  - Workcell (**A**, related E), Tool Port (**A**), Dispatch Table (**A**)
  - Private Connector (**B**), Agent Handle (**D**, related E)
  - Web Gate (**C**), Egress Proxy (**C**, related F)
- **Boundaries & Permissions**
  - Tool Fence (**A**, related E), Action Policy (**B**, related E, F)
  - Input Shield (**C**, related B), Output Shield (**B**, related A)
  - Credential Broker (**B**, related F)
- **Execution**
  - Agent Blueprint (**A**), Boot Brief (**A**, related E), Agent Instance (**A**), Output Check (**A**, related C, E)
  - Agent Class (**C**, related E), Result Cache (**C**)
  - Intent Router (**D**), Work Dispatcher (**D**), Agent Scaler (**D**)
- **Information**
  - Artifact Store (**A**, related F), Shared Workspace (**C**), Knowledge Index (**C**)
  - Task Ledger (**D**, related B, E), Working Context (**E**), Session Volume (**E**)
- **Observation & Intervention**
  - Human Attach (**B**, related E), Agent Watch (**D**), Budget Guard (**D**, related C, E)
  - Agent Control (**E**), Action Trail (**F**, related B, E)
- **Configuration & Principles**
  - YAML Rule Builder & Conflict Diagnostics (**A**), Reader (**A**, related F)
  - Default Deny (**B**), Enforcement Level Measurement & `doctor` (**C**, related A)
  - Backend Replacement & Library Entry Point (**D**), Live Config Tiers & Reflection Points (**E**)
  - Config Merge Order & `Project.limits` (**F**), Extension Code (**F**, related B), Run Fingerprint (**F**, related A)
- **Ecosystem Concepts**
  - Role, Task, Instance, Attempt (**A**), Submission vs. Acceptance (**A**), SDK Selection (**A**, related E)
  - Unacknowledged External Writes (**B**), Separation of Data and Instructions (**C**, related B), Parallelization & Single Writer (**C**)
  - Failure Cause Classification (**D**), Stop Requests & Late Results (**E**), Main Restart & Ownership (**E**)

## Commitments on Configuration and Output

- Configuration files follow the `plugness/v1alpha1` schema (`spec/ir/*.schema.json`). A Blueprint's `tools` list includes only host built-in tools and `<connector>.<tool>`; `plugness_*` tools are attached automatically by Plugness according to role.
- Commands use the names from the current CLI (`plugness --help`) and Node bindings (`plugness` package). Use `tasks.delegate` to choose the Blueprint explicitly, or `tasks.submit` to let Plugness route the task.
- **Outputs are illustrative examples.** Agents are non-deterministic, so wording and ordering vary. What does not change are the verdicts (allow, deny, ask) and state transitions.
- Initial configuration blocks were validated with `validate` from the 2026-12-11 CLI build. The Command Connector write tool in CS-E still produces a `PLG-6014` warning (see CS-E for details).
- Each case states its verification status at the top. On 2026-12-16, all six flows were run on Codex and Claude Code with a mock model, and the single-implementer flow in CS-A was also verified with a real model ([run record](../../development/case-studies/codex-native-managed-run.md)).
- Releases up to `plugness-core` 0.1.5 do not include team execution, automatic dispatch in `serve`, `run --resume`, or Claude Code execution. These documents target the release after that.

## Relationship to Existing Materials

[CS01–CS08](../../development/case-studies/feature-coverage.md) is the verification matrix holding per-feature test plans and results. [HC01–HC04](../../development/case-studies/README.md) is a composition guide for stacking a harness by feature group. This collection does not replace either of them. Read this collection first when you need a user-facing narrative, and check the verification matrix for concrete evidence.
