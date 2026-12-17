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

Every case study follows the same five-part arc. **1. Characters and Situation** introduces the protagonist and the immediate problem they are trying to solve. **2. Without Plugness** examines the friction of workarounds if alternatives exist, or the concrete incidents that happen if none do. **3. Best Practice** presents the working configuration files, commands, and representative outputs. **4. Walkthrough** breaks that configuration into purpose-driven pieces to explain what each part does and why it is necessary. Finally, **5. Boundaries of This Case** draws a clear line around what Plugness does not do for you.

## Feature Placement Principles

Each case centers on **one core question**. Features are split into **lead roles** (5–8 per case, examined in depth in the Walkthrough) and **supporting roles** (mentioned in a single line with a link back to their lead case). Because every feature has **exactly one lead case**, reading all six cases gives you one thorough explanation of every capability.

Every incident introduced in Section 2 maps to at least one configuration piece in Section 3; features with no corresponding incident are left out. Likewise, if the answer to "Could you tell this team it is fine to turn this feature off?" is "Yes," that feature is omitted, because each case is meant to be a practical best practice.

## Lead Case by Feature

Below is where each feature plays its lead role, grouped by area, with supporting appearances in parentheses.

In **Spaces & Relations**, the lead cases are Agent Domain (**F**), Workcell (**A**, supporting E), Tool Port (**A**), Agent Handle (**D**, supporting E), Dispatch Table (**A**), Web Gate (**C**), Egress Proxy (**C**, supporting F), Private Connector (**B**), Agent Link (**F**), and Agent Hub (**F**, supporting D). **Boundaries & Permissions** covers Tool Fence (**A**, supporting E), Action Policy (**B**, supporting E, F), Input Shield (**C**, supporting B), Output Shield (**B**, supporting A), and Credential Broker (**B**, supporting F).

In **Execution**, you will find Agent Blueprint (**A**), Boot Brief (**A**, supporting E), Agent Class (**C**, supporting E), Agent Instance (**A**), Intent Router (**D**), Work Dispatcher (**D**), Result Cache (**C**), Agent Scaler (**D**), and Output Check (**A**, supporting C, E). **Information** spans Working Context (**E**), Session Volume (**E**), Shared Workspace (**C**), Artifact Store (**A**, supporting F), Task Ledger (**D**, supporting B, E), and Knowledge Index (**C**). **Observation & Intervention** comprises Agent Watch (**D**), Action Trail (**F**, supporting B, E), Agent Control (**E**), Human Attach (**B**, supporting E), and Budget Guard (**D**, supporting C, E).

Under **Configuration & Principles**, the cases explain YAML Rule Builder & Conflict Diagnostics (**A**), Reader (**A**, supporting F), Enforcement Level Measurement & `doctor` (**C**, supporting A), Config Merge Order (D8) & `Project.limits` (**F**), Extension Code (D9) (**F**, supporting B), Backend Replacement (D10) & Library Entry Point (**D**), Live Config Tiers & Reflection Points (**E**), Run Fingerprint (**F**, supporting A), and Default Deny (D2) (**B**). Finally, **Ecosystem Concepts** covers Role, Task, Instance, Attempt (**A**), Submission vs. Acceptance (**A**), Separation of Data and Instructions (**C**, supporting B), Unacknowledged External Writes (**B**), Parallelization & Single Writer (**C**), Failure Cause Classification (**D**), Stop Requests & Late Results (**E**), Main Restart & Ownership (**E**), and SDK Selection (**A**, supporting E).

## Commitments on Configuration and Output

- Configuration files follow the `plugness/v1alpha1` schema (`spec/ir/*.schema.json`). No fields outside the schema are used. A Blueprint's `tools` list includes only host built-in tools and `<connector>.<tool>`. `plugness_*` tools are attached automatically by Plugness according to role.
- Commands use the names from the current CLI (`plugness --help`) and Node bindings (`plugness` package). `live set` uses its actual format (`live set "<Kind>/<name>:spec.<key-path>" <JSON-value>`). To choose who handles a task yourself, name the Blueprint in `tasks.delegate`. To let Plugness choose, use `tasks.submit`. `read` responses and `{variable}` substitutions in Connector paths/`argv` are abbreviated for readability.
- **Outputs are illustrative examples.** Agents are non-deterministic, so wording and ordering vary even with the same configuration. Examples show what kind of output to expect. JSON snippets are trimmed to key fields. What does not change are the verdicts (allow, deny, approval request) and state transitions.
- Initial configuration blocks were validated with `validate` from the 2026-12-11 CLI build (`dist/m7-windows-x64-validated`). Referenced targets omitted from the docs (some Policies, Checks, etc.) were filled in with temporary files. Subsequent updates to CS-A/C were re-validated the same way. Digests in the text may be examples from before configuration edits. The Command Connector write tool in CS-E still has a `PLG-6014` warning (see CS-E for details).
- Each case states its verification status at the top. `Verified run` means it was confirmed with a real model, and `Mock-model run` means it was confirmed with a test model server that gives fixed responses. On 2026-12-16, the flows of all six cases were run on Codex and Claude Code with the mock model. The scope confirmed with a real model is the single-implementer flow in CS-A ([run record](../../development/case-studies/codex-native-managed-run.md)).
- Releases up to `plugness-core` 0.1.5 do not include team execution, automatic dispatch in `serve`, `run --resume`, or running on Claude Code. These documents are based on the version after that.

## Relationship to Existing Materials

[CS01–CS08](../../development/case-studies/feature-coverage.md) is the verification matrix holding per-feature test plans and results. [HC01–HC04](../../development/case-studies/README.md) is a composition guide for stacking a harness by feature group. This collection does not replace either of them. Read this collection first when you need a user-facing narrative, and check the verification matrix for concrete evidence.
