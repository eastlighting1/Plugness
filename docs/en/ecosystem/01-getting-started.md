# 1. Getting Started

> Languages: **English** | [한국어](../../user/ecosystem/01-getting-started.md) | [简体中文](../../zh-CN/ecosystem/01-getting-started.md)

This chapter covers the workflow from creating a project and validating configuration to running your first Agent. It also introduces shared concepts used throughout later chapters: file layout, configuration merging, snapshots, and Reader.

## 1.1 Prerequisites

Running Plugness requires four files from the same release bundle plus a host CLI to execute the actual Agent. The bundle supplies the `plugness` executable (entry point for all commands), `plugness-frontend-yaml` and `plugness-frontend-onto` (frontends that parse YAML and ontology configurations), `frontends.lock` (SHA-256 pinning for the frontend binaries), and the host manifest (the capability contract for Claude Code or Codex). Alongside those four files, install the host CLI (`claude` or `codex`) that launches the Agent session. See the [YAML Guide](../yaml.md#prerequisites) for how to build a bundle.

To use Plugness as a library instead of a CLI, use the Node package `plugness` or the Python package `plugness` (`bindings/python`). The CLI and libraries share the same core, so their policy decisions are identical.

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

Extension declaration files (`kind: Extension`) have no dedicated kind directory, and teams sometimes organize configs outside the standard kind directories. In both cases, list the files or folders explicitly in `spec.include` of `plugness.yaml`. Given a directory path, `include` reads every `.yaml` file directly inside that directory.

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

```sh
plugness --root my-project init --preset readonly
```

There are seven presets: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, and `multi-agent`. See [Presets](../presets.md) for what each one includes. Generated files are only a starting point; open, read, and edit them.

### Writing from Scratch

The smallest runnable configuration is one Project and one Blueprint paired with a minimal Policy and Shield.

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

Four rules govern this minimal setup. First, `Project.spec.domains` and `classes` are required: every Agent must belong to at least one Domain, and models are selected only through Classes. Second, omitting `shield` from a Blueprint defaults to `[shield-basic]`, which exists only when you import the `shield-basic` pack. Without that pack, create a Shield and reference it explicitly to avoid `PLG-4001`.

Third, `tools` takes host built-in tool names, which differ by host (Claude Code provides `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, `NotebookEdit`; Codex provides `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `PowerShell`, `cmd`, `WebFetch`). `validate` checks against the union of all hosts, while `plan` and `apply` re-check against the selected host's list. To run on both hosts, stick to the common tools (`Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `WebFetch`) and Connector tools. Even tools with the same name take different input fields: the file path is `file_path` on Claude and `path` on Codex, while `apply_patch` uses `path` on both. Finally, any tool call not matched by a Policy rule is denied by default, so listing a tool in `tools` is never enough without an allow rule.

## 1.4 From Validation to Execution

Moving from written YAML to a running session follows five stages: validate, plan, probe, apply, and run.

```mermaid
flowchart LR
    V["validate (Config Check)"] --> P["plan (Required vs Achievable)"]
    P --> D["doctor --probe (Host Probe)"]
    D --> A["apply (Write Host Config)"]
    A --> R["run (Start Session)"]
```

| Stage | Command | What It Checks | What It Does Not Check |
|---|---|---|---|
| Validate | `plugness validate` | Schema, references, conflicts, limit violations; outputs snapshot ID on success | Whether the host actually enforces controls |
| Plan | `plugness plan --host codex` | Enforcement level required by Blueprints (Required) vs. achievable per host contract (Achievable) | Measured results |
| Probe | `plugness doctor --host codex --probe --require L3` | Whether blocking actually occurs on this host version and config | Other hosts or versions |
| Apply | `plugness apply --host codex` | Shows files that will change, asks for confirmation, then writes (`--dry-run` previews, `--yes` skips prompt) | Later manual edits |
| Run | `plugness run reader --brief tasks/summary.yaml --host codex` | Starts a session pinned to the applied snapshot | Post-run acceptance |

`plan` compares the required level with the achievable level for each Blueprint and shows the files that `apply` will write.

```text
reviewer
  fence   required L3    achievable L3 (container)  ok
  egress  required L1    achievable L3 (container)  ok
  policy  required none  achievable L2 (decided by Plugness)  ok

Files that apply writes:
  create     .plugness/generated/bin/codex.exe
  create     .plugness/generated/bin/codex.launcher.json
  create     .plugness/generated/codex/config.toml
  create     AGENTS.md
Result: OK. Measure this host with: plugness doctor --host codex --probe
```

If a Blueprint cannot reach its required level, `plan` ends with exit code 4 and `PLG-7001`. Running `apply` again writes only the files that changed, and `plugness drift --host codex` finds files edited by hand afterward. If you run `apply` without `--yes` outside a terminal, it writes nothing and ends with exit code 2.

The output of `validate` is either a snapshot ID or a structured diagnostic report:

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

> **Files that are not read.** A YAML file is read only if it is in a kind directory (such as `.plugness/blueprints/`) or listed in `spec.include`. Files placed anywhere else are ignored without a warning.

> **Declaration is not enforcement.** Passing `validate` does not mean the host actually blocks writes. Actual blocking is measured by `doctor --probe`. If the measured level is below a Blueprint's required level, the session will not start ([Chapter 3](03-boundaries.md#31-enforcement-levels-l0l3)).

### Choosing a Host

If you omit `--host`, the host follows from the company of the model that the Blueprint's Class points to: Claude Code for a Claude model, Codex for a GPT model. Delegated work and sessions started by `serve` use the same rule. If you pass `--host`, child Agents that use a model from the same company also run on that host.

The npm package keeps its executables in a per-user cache folder (`%LOCALAPPDATA%\plugness\runtime` on Windows, `~/.cache/plugness/runtime` elsewhere). The configuration that `apply` writes points to these files, so do not delete them while they are in use. If you deleted them, run `apply` again.

### Running on Codex

`plugness run BLUEPRINT --brief FILE --host codex` starts the installed Codex CLI. First log in to your ChatGPT account with `codex login`; API key login is not supported. Plugness decides every tool call outside Codex and runs the tool itself.

File tools take paths relative to the project. For `apply_patch`, supply the `sha256` that `Read` just returned in `expected_sha256`; if the file has changed in the meantime, the call is refused. The shell tools are `PowerShell` and `cmd`, running inside Codex's OS sandbox (note that Windows PowerShell 5.1 has no `&&`).

If a Blueprint requires a level above L1 for `fence` or `egress`, Codex runs in a Linux container. Build an image containing the Codex CLI and set it in `PLUGNESS_CODEX_IMAGE`; the image requirements match the [Claude image](#l3-isolation-in-a-container), except that `codex` must be on `PATH` instead of `claude`. To route through a gateway on the same machine, set `PLUGNESS_CODEX_UPSTREAM` to a loopback address (such as `http://127.0.0.1:8080`). Non-loopback addresses are rejected so the account token never leaves the machine.

### Running on Claude Code

`plugness run BLUEPRINT --brief FILE --host claude` starts Claude Code 2.1.186 or later. Because Plugness does not read the stored Claude login, set one credential in the environment first: `ANTHROPIC_API_KEY` for an API key, `CLAUDE_CODE_OAUTH_TOKEN` for a subscription token from `claude setup-token`, or the pair `ANTHROPIC_AUTH_TOKEN` and `ANTHROPIC_BASE_URL` (HTTPS or loopback only) for a gateway.

Before each run, Plugness starts the installed Claude once against a local scripted endpoint without using a model or account. It attempts forbidden calls for every tool in the Blueprint, and the session starts only if every single one is refused without effect. User, project, and local Claude settings are not loaded.

Runtime behavior on Claude Code follows these rules:

- A Class `model` can be `haiku`, `sonnet`, `opus`, or a full model ID; aliases are pinned to the ID reported by the installed Claude. If Claude reports that a model has no effort setting (such as Haiku 4.5), `effort` is not sent and `doctor --probe` reports `effort_supported: false`.
- Every tool call goes through Policy and Fence. Core provides and executes `apply_patch` and Connector tools (`<connector>.<tool>`) directly, so one Blueprint works across Codex and Claude as long as the Class `model` is a Claude model. `MultiEdit` is not available in Claude Code 2.1.186, so Blueprints listing it do not start.
- Any call receiving an `ask` decision waits for `plugness approve` regardless of tool kind, keeping the task in `waiting(approval)` until approved or timed out. `change-class` applies the new model and effort from the next turn, and Plugness sends the next input only after confirming the values Claude reports.
- `Bash` works only inside a container ([below](#l3-isolation-in-a-container)); without one, every `Bash` call is refused with `PLG-9017`. `WebFetch` is executed by Plugness rather than Claude and connects only to hosts allowed by Egress.
- Missing environment values listed in a Blueprint's `secrets` end the run with `secret_missing` before startup. To use Output Check `commands` with the npm package, set `PLUGNESS_CHECK_EXECUTABLES` to the absolute path of a `check-executables.lock` pinning the executables (prepare Python on Windows with `tools/dev/prepare-check-python.py` from the repository).
- Without a container, `fence` and `egress` are L1; in a container, they are L3. `policy` is L2 in both cases because Plugness makes the decision. Any Blueprint requiring a higher level does not start.

#### L3 isolation in a container

Plugness runs Claude in a Linux container when a Blueprint requires `fence` or `egress` above L1 or sets `fence.net` to anything other than `off`. A Blueprint with `Bash` also uses the container when an image is set. You need Docker (Docker Desktop on Windows) and a Linux image containing Claude Code.

```dockerfile
FROM node:22-slim
RUN npm install --global @anthropic-ai/claude-code@2.1.186
```

```powershell
docker build -t plugness-claude .
$env:PLUGNESS_CLAUDE_IMAGE = docker image inspect --format '{{.Id}}' plugness-claude
plugness run scout-a --brief task.yaml --host claude
```

The Claude Code version inside the image must match `claude --version` on your machine, and Claude Code must remain installed on the host as well. The image must be Linux-based with `node`, `sh`, and `claude` on `PATH` and no `VOLUME` declarations, plus any tools `Bash` needs such as `git` or `python`. `PLUGNESS_CLAUDE_IMAGE` accepts only an exact digest (`sha256:<64 hex digits>` or `name@sha256:<64 hex digits>`), and Plugness never pulls images. If `docker` is outside the default location, set `PLUGNESS_DOCKER_EXECUTABLE`; the Docker engine must run on the same machine.

The container has no network and a read-only root file system. It sees only the Workcell at `/work` and a session state directory. With `fs: paths`, the rest of the Workcell is read-only and each listed directory must already exist. Model requests leave through Plugness; the container receives a placeholder instead of your Claude credential, and Connector secrets never enter it.

Before each run, Plugness tries forbidden writes and connections inside the container and starts the session only if all of them fail. `doctor --host claude --probe` shows the measured level for each Blueprint:

```text
host claude 2.1.186 (supported version)
  main
    egress  measured L3 (container)   required L1     ok
    fence   measured L3 (container)   required none   ok
    policy  measured L2 (decided by Plugness)   required none   ok
  config  sha256:69df0fac3f3dbaae7601e83a641253f565c8bc44b5faf7827365714ea80cc4a7
frontends ok
trail last_write_succeeded
```

If a required level is not reached, the exit code is non-zero. `--json` reports the same values under `native_inventory.blueprints[].measured_levels`. The container is removed when the session ends, and if Plugness itself is killed, the container stops on its own.

Keep four operational limits in mind. Commands joined with `;`, `&&`, `||`, or `|` are evaluated one by one ([3.3](03-boundaries.md#shell-commands)), but commands containing redirections (`>`), variables (`$`), or wildcards (`*`) cannot be parsed and are refused even when `Bash` is allowed; place such logic in a Workcell script file and run the script instead. On Windows, the project folder can be at most 11 levels below the drive (such as `C:\1\2\…\11`) because Docker Desktop cannot share deeper paths (`fence.paths` entries add their own depth, and exceeding the limit ends with `container_mount_unreadable`). If the Workcell is a Git worktree, `git` commands inside the container do not work because the repository metadata lives outside it. Container isolation has been tested with Docker Desktop on Windows only.

## 1.5 Configuration Merging

The configuration applied to an Agent comes from five layers merged in a fixed order, followed by a ceiling check against `Project.spec.limits`.

```mermaid
flowchart LR
    D["Plugness Defaults"] --> PK["pack (use:)"]
    PK --> PJ["plugness.yaml"]
    PJ --> BP["Blueprint"]
    BP --> AR["Run Args (--set)"]
    AR --> LM{"Project.spec.limits Check"}
    LM -->|"Within Ceiling"| OK["Pin Snapshot"]
    LM -->|"Exceeded or Omitted"| ERR["PLG-5101 / PLG-5102"]
```

Later layers override earlier layers, but a value exceeding `Project.spec.limits` (company/project ceiling) is never silently clamped; it triggers a **configuration error** (`PLG-5101`). Omitting a field that has a ceiling in `limits` is also an error (`PLG-5102`), preventing "omit to fall back to default" from bypassing limits. User-global settings (`~/.claude`, `~/.codex`) are never read, so anyone running from the same repository gets the exact same configuration. Unresolvable conflicts (such as read-only and write-required on the same target) are reported as errors (`PLG-5003`, `PLG-6001`) rather than resolved by file order.

Use `provenance` to trace where any value came from:

```sh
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

Each session is pinned to one snapshot at startup, so editing YAML files while it runs never affects that session. If you edit YAML after `apply` without running `apply` again, new sessions are rejected with `PLG-9003` (configuration changed after snapshot). Items that can change during a session are modified only through Live Config ([Chapter 7](07-intervene-live.md)).

## 1.7 Reader: Querying Configuration

**Reader** is a read-only interface for structurally querying configuration from a validated snapshot. Humans invoke it via the CLI, while Agents call the `plugness_read` tool provided automatically. Unlike grepping raw YAML files, Reader knows which role or condition owns each value and evaluates using the **same interpreter** Plugness uses at runtime, so query results never drift from runtime behavior. Reading configuration never executes tools or fetches remote data.

Reader exposes six operations. Use `role` (`plugness read role --role reviewer`) to inspect a role and its linked resources, `effective_config` (`plugness read effective_config --role reviewer`) to see the final merged configuration, and `provenance` (`plugness read provenance --key "Blueprint/reviewer:spec.tools"`) to trace which file and layer supplied a value. To inspect the snapshot, Fingerprint, and applied Live revision pinned to a specific run, use `run_config` (`plugness read run_config --snapshot sha256:…`); to list current errors and warnings, use `diagnostics` (`plugness read diagnostics`); and to confirm which resources were loaded, use `list` (`plugness read list --kind Blueprint`).

Every response uses the same envelope: `status`, `cause`, `result`, `complete` (whether a list was truncated), `cursor` (next page), `snapshot_id`, and `runtime_application`. When Reader cannot answer, it distinguishes the cause as `absent` (`PLG-9053`), `config_error` (`PLG-9054`), `access_denied` (`PLG-9055`), or `reader_failure` (`PLG-9056`). Failures are never turned into empty results, so an empty list is never mistaken for "no restrictions."

> **Caution.** Reader shows declared configuration. "YAML says `read_only`" is not the same as "the host actually blocked writes." Verify actual enforcement through `doctor` measurement results and runtime records (`run_config`, Action Trail).

## 1.8 Command Summary for This Chapter

```text
plugness init --preset NAME             Generate initial project files
plugness validate                       Validate config and print snapshot ID
plugness plan --host claude|codex       Check required vs. achievable enforcement levels
plugness doctor --host H --probe --require L3   Probe host enforcement
plugness apply --host claude|codex      Apply host configuration (--dry-run, --yes)
plugness drift --host claude|codex      Find files changed after apply
plugness run BLUEPRINT --brief FILE [--host H]  Start a session
plugness run --resume SESSION           Continue an interrupted session
plugness approve --list                 Show calls waiting for human approval
plugness read OPERATION [--role R] [--snapshot ID]   Query configuration
plugness explain PLG-nnnn               Explain an error code
```
