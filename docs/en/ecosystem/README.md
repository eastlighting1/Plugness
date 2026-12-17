# Plugness Agent Ecosystem Feature Guide

> Languages: **English** | [한국어](../../user/ecosystem/README.md) | [简体中文](../../zh-CN/ecosystem/README.md)

This guide is for **people who configure and operate** Agent execution environments with Plugness. It explains what each feature is, when to use it, how to configure it, and how it behaves at runtime.

- For the rationale and background behind the design, see [Agent Ecosystem Design](../../reference/agent-ecosystem.md).
- To see how features fit together in real-world scenarios, read the [Case Studies](../case-studies/README.md).
- For the exhaustive, generated list of all CLI commands and schema fields, see the [Generated Reference](../../reference/cli-and-schema.md).
- For YAML authoring syntax, see the [YAML Guide](../yaml.md).

## Chapters

A Plugness environment is built progressively: create a project and define Agents, enforce boundaries, attach outside connections, and then scale out with delegation, multi-Agent operations, live intervention, and auditing.

```mermaid
flowchart LR
    C1["1. Getting Started (Project & First Run)"] --> C2["2. Defining Agents (Blueprint & Workcell)"]
    C2 --> C3["3. Setting Boundaries (L0–L3 & Policy)"]
    C3 --> C4["4. Connecting Outside (Web & Internal)"]
    C4 --> C5["5. Delegating & Collecting (Ledger & Checks)"]
    C5 --> C6["6. Running Many Agents (Routing & Collab)"]
    C6 --> C7["7. Intervening Live (Live Config & Control)"]
    C7 --> C8["8. Audit & Recover (Action Trail & Resume)"]
```

| Chapter | Question Covered | Key Features |
|---|---|---|
| [1. Getting Started](01-getting-started.md) | How do I create a project and get to my first run? | File layout, presets, validate/plan/doctor/run, config merging, snapshots, Reader |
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

In a Plugness environment, there is **one Main Agent per task**. The user gives the Main Agent a goal and constraints; the Main Agent splits the work, delegates it to Sub-agents, reviews and accepts their results, and owns the final outcome. Each Sub-agent chooses its own approach within its assigned scope.

Plugness does not replace either of them. It is **a harness that enforces boundaries and records for Agents at work**. Decisions about splitting work belong to the Main Agent, while decisions about drawing boundaries belong to the person writing the configuration.

### Four Distinctions

Most Plugness features rest on four core distinctions:

- **Role vs. Task**: A Blueprint defines what kind of Agent this is so the role can be reused, while a Boot Brief pins what the Agent is doing this time so each run has explicit task conditions.
- **Declaration vs. Enforcement**: Restrictions written in a configuration file are not automatically blocked by the host. Plugness measures actual enforcement capability as levels L0–L3 rather than trusting declarations on paper.
- **Decision vs. Acceptance**: The policy core decides whether each tool call is allowed, but passing format and permission checks does not prove the output meets the goal. The Main Agent judges and accepts the result separately.
- **Request vs. Confirmation**: Requesting termination, a live config change, or an external write is distinct from confirming that it happened. Results can still arrive after a cancel request, and a timed-out write may still have taken effect remotely.

### Units of Execution

Plugness tracks runtime state and configuration versions through five units:

- Runtime tracking units
  - **Task**: The goal to accomplish this time, identified by `task_id` and inspected with `plugness ledger show TASK`.
  - **Attempt**: Created each time an execution performs that task, with retries recorded under `attempts` in the Ledger.
  - **Session (Agent Instance)**: One actual Agent execution carrying out an attempt, tracked via the Action Trail `session` field and Handle mappings.
- Configuration versioning units
  - **Snapshot**: An immutable copy of configuration that passed `validate`, reported by `validate` and recorded in the Run Fingerprint.
  - **Revision**: Incremented on each live configuration change during a session, queried with `plugness live history`.

### Three Core Principles

1. **The model proposes; Plugness decides.** The policy core evaluates every single tool call as allow, deny, or ask. Prohibition sentences written in a prompt are not controls.
2. **Deny by default.** Any request without a matching rule, any checker error, and any extension timeout is treated as a denial.
3. **Record before executing.** Every decision and action is written first to the append-only Action Trail. If recording fails, execution does not proceed.

## Conventions in This Guide

- **Live mutability**: Indicates whether a configuration item can be changed during a session, written as a tier (`immutable`, `tighten-only`, `approval`, `free`) and a reflection point (`P1` next decision, `P2` next turn, `P3` next cycle, `P4` next session). See [Chapter 7](07-intervene-live.md#72-change-tiers) for full rules.
- **Defaults and verification**: Field defaults and mutability tiers come from `spec/ir/*.schema.json`. Example configurations were verified with `validate` on the 2026-12-11 CLI build; example outputs illustrate format only because Agents are non-deterministic.
- **Host compatibility**: Features work with the same configuration on Codex and Claude Code, with host-specific differences noted in the relevant sections. OS-level isolation (L3) and shell network access require a container image.

---

**Next Chapter:** [Chapter 1. Getting Started](01-getting-started.md) walks through creating a project, validating configuration, and running your first Agent.
