# Plugness Agent Ecosystem Feature Guide

> Languages: **English** | [한국어](../../user/ecosystem/README.md) | [简体中文](../../zh-CN/ecosystem/README.md)

This guide is for **people who configure and operate** Agent execution environments with Plugness. It explains what each feature is, when to use it, how to configure it, and how it behaves at runtime.

- For the rationale and background behind the design, see [Agent Ecosystem Design](../../reference/agent-ecosystem.md).
- To see how features fit together in real-world scenarios, read the [Case Studies](../case-studies/README.md).
- For the exhaustive, generated list of all CLI commands and schema fields, see the [Generated Reference](../../reference/cli-and-schema.md).
- For YAML authoring syntax (`use`, `rules:` shorthand, `$append`), see the [YAML Guide](../yaml.md).

## Chapters

| Chapter | Question Covered | Key Features |
|---|---|---|
| [1. Getting Started](01-getting-started.md) | How do I create a project and get to my first run? | File layout, presets, `validate` · `plan` · `doctor` · `run`, config merging, snapshots, Reader |
| [2. Defining Agents](02-define-agents.md) | Which Agents do I create, and with what workspace and tools? | Project, Agent Domain, Agent Blueprint, Boot Brief, Agent Class, Agent Instance, Workcell, Tool Port, Agent Handle |
| [3. Setting Boundaries](03-boundaries.md) | How do I restrict what an Agent can do and see? | Enforcement levels L0–L3, Tool Fence, Action Policy, Input Shield, Output Shield, Credential Broker, `Project.limits` |
| [4. Connecting to the Outside](04-connect-outside.md) | How do I connect the web, internal systems, company knowledge, and project code? | Web Gate, Egress Proxy, Private Connector, Knowledge Index, Result Cache, Extension |
| [5. Delegating and Collecting Results](05-delegate-and-collect.md) | How does a Main Agent split work, check results, and accept them? | Dispatch Table, Task Ledger, Output Check, Acceptance, Artifact Store, Working Context, Session Volume, Shared Workspace |
| [6. Operating Multiple Agents](06-run-many-agents.md) | What do I use when requests pile up and Agents talk to each other? | Intent Router, Work Dispatcher, Agent Scaler, Agent Link, Agent Hub, Budget Guard, Agent Watch, Backend |
| [7. Intervening Live](07-intervene-live.md) | How do I change direction and permissions without stopping execution? | Live Config, change tiers, reflection points, Agent Control, Human Attach |
| [8. Recording, Auditing, and Recovering](08-audit-and-recover.md) | How do I prove what happened and resume from an interruption? | Action Trail, Run Fingerprint, querying runtime config, failure investigation order, resume |
| [Appendix](09-appendix.md) | Reference tables at a glance | Complete change-tier table, common error codes, Agent tool list, file layout |

## Concepts to Know First

### Main Agent and Sub-agents

In a Plugness environment, there is **one Main Agent per task**. The user gives the Main Agent a goal and constraints. The Main Agent splits the work and delegates it to Sub-agents (Agents assigned specific roles), reviews and accepts their results, and takes responsibility for the final outcome. Each Sub-agent chooses its own approach within its assigned scope.

Plugness does not replace either of them. Plugness is **a harness that enforces the boundaries and records for Agents at work**. Decisions about how to split work belong to the Main Agent; decisions about where to draw boundaries belong to the person writing the configuration.

### Four Distinctions

Most Plugness features operate on the distinctions below. Missing these distinctions makes it easy to misunderstand what a feature does.

| Distinction | First | Second | Why They Are Separate |
|---|---|---|---|
| Role / Task | Blueprint: what kind of Agent this is | Boot Brief: what it is doing this time | Roles are reused while task conditions are pinned fresh each time |
| Declaration / Enforcement | Restrictions written in config | Restrictions actually blocked by the host | Writing a restriction does not mean it is blocked; enforcement levels are measured |
| Decision / Acceptance | Policy core decides whether a request is allowed | Main Agent accepts the result | Passing format and permission checks does not prove the result is right; that is judged separately |
| Request / Confirmation | Requesting termination, change, or a write | Confirming that it actually happened | Results can still arrive after a cancel request, and a write with no response may still have occurred |

### Units of Execution

| Unit | Meaning | Where to See It |
|---|---|---|
| Task | A unit of work to accomplish this time, identified by `task_id` | `plugness ledger show TASK` |
| Attempt | A single execution performing the same task; a new one is created on each retry | `attempts` in the Ledger |
| Session (Agent Instance) | One actual Agent execution carrying out an attempt | `session` in Trail, Handle mapping |
| Snapshot | An immutable copy of configuration that passed validation | `validate` output, Run Fingerprint |
| revision | Version of a live configuration change (Live Config) | `plugness live history` |

### Three Core Principles

1. **The model proposes; Plugness decides.** The policy core evaluates every single tool call as allow, deny, or ask (approval request). Prohibition sentences written in a prompt are not controls.
2. **Deny by default.** Any request without a matching rule, any checker error, and any extension timeout is treated as a denial.
3. **Record before executing.** Every decision and action is written first to the append-only audit log (Action Trail). If recording fails, execution does not proceed.

## Conventions in This Guide

- **Live mutability** indicates whether a configuration item can be changed during a session. It is written as a tier (`immutable`, `tighten-only`, `approval`, `free`) and a reflection point (`P1` next decision, `P2` next turn, `P3` next cycle, `P4` next session). See [Chapter 7](07-intervene-live.md#72-change-tiers) for details.
- Default values and mutability tiers in field tables are taken from `spec/ir/*.schema.json`.
- Example configurations were verified with `validate` on the 2026-12-11 CLI build. **Example outputs** illustrate format only; because Agents are non-deterministic, exact wording and ordering vary from run to run.
- Current implementation status: Core features such as configuration validation, policy evaluation, Trail, and Ledger have been verified locally. Managed execution on a real host has been verified up to the Codex single-implementer flow ([run record](../../development/case-studies/codex-native-managed-run.md)). Automatic worker dispatch in public `serve`, the Router submission API, and public resume of interrupted sessions are not yet wired up. The relevant chapters distinguish between the current public API and internal integration contracts. Do not attempt to activate them by lowering authentication or requirement levels.
