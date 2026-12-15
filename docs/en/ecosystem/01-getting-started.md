# 1. Getting Started

> Languages: **English** | [한국어](../../user/ecosystem/01-getting-started.md) | [简体中文](../../zh-CN/ecosystem/01-getting-started.md)

This chapter covers the workflow from creating a project and validating configuration to running your first Agent. It also introduces shared concepts used throughout later chapters: file layout, configuration merging, snapshots, and Reader.

## 1.1 Prerequisites

| Prerequisite | Purpose |
|---|---|
| `plugness` executable | Entry point for all commands |
| `plugness-frontend-yaml`, `plugness-frontend-onto` | Frontends for reading YAML and ontology configurations |
| `frontends.lock` | SHA-256 pinning for frontend binaries |
| host manifest | Contract for the host to run (Claude Code, Codex) |
| Host CLI | `claude` or `codex` to run the actual Agent |

The four Plugness files come from the same bundle. See the [YAML Guide](../yaml.md) for how to build a bundle.

To use Plugness as a library, use the Node package `plugness`. The CLI and library share the same core, so their policy decisions are identical.

## 1.2 Project File Layout

```text
my-project/
├── plugness.yaml              # Project: project-wide configuration (required, only one)
├── .plugness/
│   ├── blueprints/            # Blueprint: Agent roles
│   ├── briefs/                # Brief: task templates
│   ├── policies/              # Policy: tool call decision rules
│   ├── shields/               # Shield: input/output inspection
│   ├── checks/                # Check: completion criteria
│   ├── connectors/            # Connector: internal service connections
│   ├── egress/                # Egress: external network allowlists
│   ├── knowledge/             # Knowledge: search index sources
│   ├── caches/                # Cache: result reuse rules
│   ├── budgets/               # Budget: cost limits and pricing tables
│   ├── routes/                # Routes: request classification and inter-Agent message paths
│   ├── operations/            # Operations: dispatch and scaling parameters
│   ├── watch/                 # Watch: alarms and metric exports
│   ├── live/                  # Live Config store (written by Plugness; git-ignored)
│   └── state/                 # Snapshots, sessions, Workcells (written by Plugness)
└── plugness_ext/              # Extension code (optional)
```

The loader reads only `.yaml` files from the **13 kind directories** above. Creating subdirectories inside a kind directory is an error (`PLG-1007`). File names are free-form; a resource's name is `metadata.name` inside the file.

In the following cases, list the files to load explicitly in `spec.include` of `plugness.yaml`:

- Extension declaration files (`kind: Extension`). There is no kind directory for them.
- Configurations placed outside the kind directories, such as per-team folders. `include` accepts file paths or directory paths. Given a directory path, it reads `.yaml` files directly inside that directory.

```yaml
spec:
  include:
    - .plugness/extensions/refund-limit.yaml   # single file
    - teams/payments/agents                    # single directory (all .yaml directly inside)
```

> **Caution.** Files placed outside the kind directories (e.g., `.plugness/routes.yaml`, `.plugness/misc/`) are **not loaded** unless listed in `include`. If another resource references that name, you get `PLG-4001` (missing reference), but unreferenced resources like Routes or Watch are silently skipped. Whenever you move files, verify what was actually loaded with `plugness read list`.

Every resource shares the same header:

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint            # resource kind
metadata: {name: reviewer} # resource name (unique within the same kind)
spec: {...}                # kind-specific body
```

## 1.3 Creating Your First Project

### Starting from a Preset

```powershell
plugness --root my-project init --preset readonly
```

There are seven presets: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, and `multi-agent`. See [Presets](../presets.md) for what each one includes. Generated files are only a starting point—open, read, and edit them.

### Writing from Scratch

The smallest runnable configuration is one Project and one Blueprint.

```yaml
# plugness.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: hello}
spec:
  domains:
    - id: main
  classes:
    standard: {model: claude-sonnet-5-5, max_turns: 10}
```

```yaml
# .plugness/blueprints/reader.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reader}
spec:
  purpose: Read the repository and summarize its structure.
  instructions: Read the repository and summarize its structure. Do not modify files.
  domains: [main]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  policy: [read-only]
  shield: [basic]
```

```yaml
# .plugness/policies/read-only.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: read-only}
spec:
  rules:
    - {id: read, tool: Read, decide: allow}
```

```yaml
# .plugness/shields/basic.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: basic}
spec: {}
```

Key points to know about this configuration:

- `Project.spec.domains` and `classes` are required. Every Agent must belong to at least one Domain, and models are selected only through Classes.
- If `shield` is omitted from a Blueprint, it defaults to `[shield-basic]`. That name exists only when using the `shield-basic` pack. If you do not use the pack, create a Shield and reference it explicitly; otherwise you get `PLG-4001`.
- `tools` takes host built-in tool names. Each host has its own list (Claude Code: `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, `NotebookEdit` / Codex: `Read`, `apply_patch`, `PowerShell`, `cmd`). `validate` checks against the union of all hosts, while `plan` and `apply` re-check against the selected host's list. To run on both hosts, use only common tools (`Read`) or Connector tools.
- Any tool call not matched by a Policy rule is denied (default deny). Even a tool listed in `tools` cannot be used without an allow rule.

## 1.4 From Validation to Execution

```text
validate ─→ plan ─→ doctor --probe ─→ apply ─→ run
config      required    host             host      start
check       level       measurement      setup     session
```

| Stage | Command | What It Checks | What It Does Not Check |
|---|---|---|---|
| Validate | `plugness validate` | Schema, references, conflicts, limit violations; outputs snapshot ID on success | Whether the host actually enforces controls |
| Plan | `plugness plan --host codex` | Enforcement level required by Blueprints (Required) vs. achievable per host contract (Achievable) | Measured results |
| Probe | `plugness doctor --host codex --probe --require L3` | Whether blocking actually occurs on this host version and config | Other hosts or versions |
| Apply | `plugness apply --host codex` | Generates and manages host configuration files | — |
| Run | `plugness run reader --brief tasks/summary.yaml --host codex` | Starts a session | — |

The output of `validate` is one of two forms:

```text
Snapshot sha256:c5b8c31ef0abaf2f7207745fd456a61f6a92fc170a0dab8590201e3ca7cc46d9
```

```text
Configuration validation failed
.plugness/blueprints/reviewer.yaml:13:3  error  PLG-6001
Blueprint "reviewer" has fence.fs read_only but lists write tool "apply_patch"
hint: remove "apply_patch" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

Errors show the file, line, column, code, cause, and hint. Run `plugness explain PLG-6001` to see the cause and fix for an error code. Common codes are listed in the [Appendix](09-appendix.md#common-error-codes).

> **Warnings do not block snapshot creation.** Even with warnings (such as `PLG-6014` missing status lookup on a write tool, or `PLG-6021` unpinned extension code), a snapshot is still produced. However, most warnings indicate gaps that lead to operational incidents, so fix them.

> **Failure without diagnostics.** In the current build, if an Extension's `code_sha256` does not match the actual code, `validate` prints only `Configuration validation failed` with no diagnostic list. If validation fails with no error list, check extension hashes first ([4.6](04-connect-outside.md#46-extension)).

> **Declaration is not enforcement.** Passing `validate` does not mean the host actually blocks writes. Actual blocking is measured by `doctor --probe`. If the measured level is below a Blueprint's required level, the session will not start ([Chapter 3](03-boundaries.md#31-enforcement-levels-l0l3)).

## 1.5 Configuration Merging

The configuration applied to an Agent comes from multiple layers in a fixed merge order:

```text
Plugness defaults → pack (use:) → plugness.yaml → Blueprint → run arguments (--set)
```

- Later layers override earlier layers.
- However, a value that exceeds `Project.spec.limits` (company/project ceiling) is not silently clamped—it is a **configuration error** (`PLG-5101`).
- Omitting a field that has a ceiling in `limits` is also an error (`PLG-5102`), so that "omit to get the default" cannot bypass limits.
- User-global settings (`~/.claude`, `~/.codex`) are not read. Anyone running from the same repository gets the same configuration.
- Unresolvable conflicts (such as read-only and write-required on the same target) are reported as errors rather than resolved by file order (`PLG-5003`, `PLG-6001`).

Use `provenance` to see where a value came from:

```powershell
plugness read provenance --key "Blueprint/reader:spec.fence.fs"
```

```text
{
  "status": "ok",
  "result": {"entries": [{"kind": "Blueprint", "name": "reader", "key_path": "spec.fence.fs",
    "origin": {"layer": "blueprint", "source": ".plugness/blueprints/reader.yaml", "line": 10, "column": 11}}]},
  "runtime_application": "not_checked",
  "snapshot_id": "sha256:b363ae61…"
}
```

Keys use the format `<Kind>/<name>:spec.<key path>`, the same format as Live Config. `runtime_application: not_checked` in the response means "this is the declared value; host enforcement has not been checked."

## 1.6 Snapshots

A configuration that passes `validate` becomes an **immutable snapshot**. The snapshot ID is a hash computed from the contents of source files, referenced files, schema version, and interpreter version.

- A session is pinned to one snapshot when it starts. Editing YAML files while it runs does not affect that session.
- If you edit YAML after `apply` without running `apply` again, new sessions are rejected with `PLG-9003` (configuration changed after snapshot).
- Items that can change during a session are modified only through Live Config ([Chapter 7](07-intervene-live.md)).

## 1.7 Reader: Querying Configuration

**Reader** is a read-only interface for structurally querying configuration from a validated snapshot. Humans use it via the CLI; Agents use the `plugness_read` tool provided automatically. Why use Reader instead of grepping YAML files:

- Text search cannot tell which role or condition a value belongs to, or what the final merged value is.
- Reader answers using the **same interpreter** Plugness uses at runtime, so query results never drift from runtime configuration.
- Reading configuration never executes tools or fetches remote data.

| Operation | Question | Example |
|---|---|---|
| `role` | What is this role and what is it connected to? | `plugness read role --role reviewer` |
| `effective_config` | What is the final merged configuration? | `plugness read effective_config --role reviewer` |
| `provenance` | Which file and layer did this value come from? | `plugness read provenance --key "Blueprint/reviewer:spec.tools"` |
| `run_config` | What snapshot, Fingerprint, and applied Live revision were pinned to a run? | `plugness read run_config --snapshot sha256:…` |
| `diagnostics` | What errors and warnings exist in the current config? | `plugness read diagnostics` |
| `list` | Which resources were loaded? | `plugness read list --kind Blueprint` |

Every response uses the same envelope: `status`, `cause`, `result`, `complete` (whether a list was truncated), `cursor` (next page), `snapshot_id`, and `runtime_application`.

When Reader cannot answer, it distinguishes the cause: `absent` (`PLG-9053`), `config_error` (`PLG-9054`), `access_denied` (`PLG-9055`), or `reader_failure` (`PLG-9056`). Failures are never turned into empty results, so an empty list is never mistaken for "no restrictions."

> **Caution.** Reader shows declared configuration. "YAML says `read_only`" is not the same as "the host actually blocked writes." Verify actual enforcement through `doctor` measurement results and runtime records (`run_config`, Action Trail).

## 1.8 Command Summary for This Chapter

```text
plugness init --preset NAME             Generate initial project files
plugness validate                       Validate config and print snapshot ID
plugness plan --host claude|codex       Check required vs. achievable enforcement levels
plugness doctor --host H --probe --require L3   Probe host enforcement
plugness apply --host claude|codex      Apply host configuration
plugness run BLUEPRINT --brief FILE --host H    Start a session
plugness read OPERATION [--role R] [--snapshot ID]   Query configuration
plugness explain PLG-nnnn               Explain an error code
```
