# 1. Getting Started

> Languages: **English** | [한국어](../../user/ecosystem/01-getting-started.md) | [简体中文](../../zh-CN/ecosystem/01-getting-started.md)

This chapter walks through the complete workflow from creating a new project and validating its configuration to running your first Agent. Along the way, you will learn the shared concepts used in later chapters: file layout, configuration merging, snapshots, and Reader.

## 1.1 Prerequisites

Running Plugness requires the **Plugness CLI** and a **host CLI** (`claude` or `codex`) to execute the actual Agent.

On Windows x64 with Python 3.11+ or Node.js 20+, one command installs the core together with both the YAML and ontology frontends:

```sh
# Python (uv)
uv add plugness

# Node.js (npm)
npm i plugness
```

If you installed locally in a project, substitute `uv run plugness` or `npx plugness` for `plugness` in the commands below. To call Plugness from code instead of the CLI, use the Node.js or Python API from the same package; both evaluate through the exact same Rust core, so policy decisions are identical.

On Windows, use PowerShell 7.3 or later for commands with a JSON argument such as `'["a"]'`; Windows PowerShell 5.1 strips the inner quotes.

## 1.2 Project File Layout

A Plugness project consists of `plugness.yaml` at the root and resource directories under `.plugness/`.

```text
my-project/
├── plugness.yaml              # Project-wide configuration (required, only one)
├── .plugness/
│   ├── blueprints/            # Blueprint: Agent role definitions
│   ├── briefs/                # Brief: task input templates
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
│   ├── live/                  # Live Config store (auto-generated, git-ignored)
│   └── state/                 # Snapshots, sessions, Workcells (auto-generated, git-ignored)
└── plugness_ext/              # Extension code (optional)
```

Although the layout looks large at first glance, only four rules matter:

- **You do not need to create every directory.** Running `plugness init` creates the folders needed for your chosen preset. When building from scratch, create only the kind directories you actually use.
- **Directory names are fixed; file names are free.** The loader reads only `.yaml` files directly inside the 13 kind directories above. Renaming a kind directory is not supported, and adding subdirectories inside a kind directory raises `PLG-1007`. File names can be anything; each resource's name comes from `metadata.name` inside the file.
- **Version-controlled vs. runtime folders are separate.** Commit `plugness.yaml` and the 13 configuration folders under `.plugness/` to Git. Add `.plugness/live/` and `.plugness/state/` to `.gitignore` and never edit them by hand.
- **Files outside kind directories must be explicitly included.** Extension declarations (which have no kind directory) or team-organized folders must be listed in `spec.include` of `plugness.yaml`.

```yaml
spec:
  include:
    - .plugness/extensions/refund-limit.yaml   # single file
    - teams/payments/agents                    # all .yaml files directly inside the folder
```

> **Caution.** Files outside the kind directories are ignored unless listed in `spec.include`. Referencing a missing resource raises `PLG-4001`, but unreferenced resources like Routes or Watch are silently skipped. After moving files, verify what was loaded with `plugness read list`.

Every resource file shares the same four top-level fields:

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint            # resource kind
metadata: {name: reviewer} # resource name (unique within the same kind)
spec: {...}                # kind-specific body
```

## 1.3 Creating Your First Project

### Starting from a Preset

The fastest way to begin is generating a skeleton from a built-in preset:

```sh
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
```

Choose from seven presets based on your goal:

- Reading and review
  - `starter`: Lightest default read-only setup
  - `readonly`: Read-only setup with explicit write-blocking Policy
  - `reviewer`: Reviewer setup with structured review Brief and Output Check
- Editing, isolation, and collaboration
  - `code-worker`: Worker setup for modifying code inside a Workcell
  - `net-closed`: Isolated setup with all external network access blocked
  - `shield-basic`: Base setup with input/output sensitive-data Shield enabled
  - `multi-agent`: Team setup with multiple roles and task delegation

Generated files are a starting point; open and tailor them to your project. (See [Presets](../presets.md) for details such as switching shell tools for Codex.)

### Writing from Scratch

The smallest runnable configuration without a preset requires four files: Project, Blueprint, Policy, and Shield.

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

Four rules govern this minimal setup:

- **Domain and Class are required.** Every Agent must belong to at least one Domain, and models are selected only through Classes defined in `classes`.
- **Declare a Shield explicitly when not using packs.** Omitting `shield` defaults to `shield-basic`, which exists only when the `shield-basic` pack is imported. Without packs, define and reference even an empty Shield to avoid `PLG-4001`.
- **Listing a tool without an allow rule is never enough.** Any call not matched by a `decide: allow` Policy rule is denied by default.
- **Choose tool names with host compatibility in mind.** `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `WebFetch`, and Connector tools work on both Claude Code and Codex. Shell tools differ: `Bash` on Claude Code, and `PowerShell` or `cmd` on Codex.

## 1.4 From Validation to Execution

Moving from written configuration to a running Agent follows five ordered stages.

```mermaid
flowchart LR
    V["1. validate (Config Check)"] --> P["2. plan (Host Plan)"]
    P --> D["3. doctor --probe (Host Probe)"]
    D --> A["4. apply (Write Host Config)"]
    A --> R["5. run (Start Session)"]
```

### 1. Validate Configuration (`validate`)

```sh
plugness validate
```

Checks schema, resource references, policy conflicts, and organizational limits, outputting an immutable snapshot ID on success. It verifies configuration consistency only and does not prove that the host can enforce the controls.

On success it prints a snapshot ID; on failure it prints the exact file location, error code, and hint:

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

Look up any error code with `plugness explain PLG-6001`, or browse all code ranges in [Error Codes](../errors.md). Warnings (such as `PLG-6014` or `PLG-6021`) do not block snapshot creation, but resolve them to avoid operational gaps.

### 2. Review the Host Plan (`plan`)

```sh
plugness plan --host codex
```

Compares each Blueprint's required enforcement level against what the chosen host can achieve and previews the files `apply` will write. This is a contract check, not a live measurement.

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

If any Blueprint cannot meet its required level, `plan` exits with code 4 and `PLG-7001`.

### 3. Probe the Host (`doctor --probe`)

```sh
plugness doctor --host codex --probe --require L3
```

Tests whether blocking actually occurs on the installed host version and configuration. Measurement results are pinned to the current executable, host manifest, and configuration fingerprint and cannot be reused across hosts or versions. If the measured level is below a Blueprint's requirement, the session refuses to start.

### 4. Apply Host Configuration (`apply`)

```sh
plugness apply --host codex
```

Displays files that will change and writes them after confirmation. Use `--dry-run` to preview or `--yes` to skip confirmation; in non-interactive environments without `--yes`, `apply` writes nothing and exits with code 2. Detect later manual edits with `plugness drift --host codex`.

### 5. Start a Session (`run`)

```sh
plugness run reader --brief tasks/summary.yaml --host codex
```

Starts an Agent session pinned to the validated snapshot and Brief input. Whether the final output is accepted is decided afterward through Output Check and acceptance.

### Choosing a Host

If you omit `--host`, Plugness picks the host automatically from the model provider in the Blueprint's Class: Claude Code for Claude models and Codex for GPT models. Delegated subtasks and `serve` follow the same rule.

The npm package stores its executables in a per-user cache folder (`%LOCALAPPDATA%\plugness\runtime` on Windows, `~/.cache/plugness/runtime` elsewhere). Configuration written by `apply` points to this path, so do not delete it while in use; if deleted, run `apply` again.

### Running on Codex

Before using Codex, log in to your ChatGPT account with `codex login`. API key login is not supported.

In a Codex session, Plugness decides and executes every tool directly. File tools take project-relative paths, and `apply_patch` requires the `sha256` returned by the preceding `Read` as `expected_sha256` to prevent stale overwrites. Shell tools use `PowerShell` and `cmd` inside Codex's OS sandbox.

If a Blueprint requires `fence` or `egress` above L1, Codex runs in a Linux container. Build an image containing the Codex CLI and set `PLUGNESS_CODEX_IMAGE`; requirements match [L3 isolation in a container](#l3-isolation-in-a-container) except `codex` replaces `claude` on `PATH`. To route through a local gateway, set `PLUGNESS_CODEX_UPSTREAM` to a loopback address (such as `http://127.0.0.1:8080`).

### Running on Claude Code

Claude Code 2.1.186 or later is supported. Plugness does not read stored Claude logins, so set one of the following environment variables before running:

- API key: `ANTHROPIC_API_KEY`
- Subscription token (`claude setup-token`): `CLAUDE_CODE_OAUTH_TOKEN`
- Internal gateway: `ANTHROPIC_AUTH_TOKEN` and `ANTHROPIC_BASE_URL` (HTTPS or loopback only)

Before each session starts, Plugness runs a local scripted preflight check against the installed Claude without consuming API credits. It attempts forbidden calls for every tool in the Blueprint and opens the session only if all are refused without effect. User and project Claude settings are not loaded.

Key behaviors on Claude Code:

- **Tools and models**: Core provides `apply_patch` and Connector tools directly, so changing the Class model lets you reuse the same Blueprint across Codex and Claude. `MultiEdit` is absent in Claude Code 2.1.186, so Blueprints listing it will not start.
- **Approvals and live changes**: Calls receiving `ask` wait for `plugness approve` regardless of tool kind. `change-class` applies the new model or effort from the next turn.
- **Bash and WebFetch**: `Bash` is allowed only inside a container; without one, it is refused with `PLG-9017`. `WebFetch` is executed by Plugness according to the Egress allowlist.
- **Enforcement levels and secrets**: Without a container, `fence` and `egress` are L1; in a container, they are L3 (`policy` is L2 in both). Missing `secrets` exit before startup with `secret_missing`, and using Output Check `commands` with npm requires setting `PLUGNESS_CHECK_EXECUTABLES` to the absolute path of `check-executables.lock`.

#### L3 isolation in a container

Docker and a Linux image are required when a Blueprint requires `fence` or `egress` above L1, enables external networking, or runs `Bash` in isolation.

```dockerfile
FROM node:22-slim
RUN npm install --global @anthropic-ai/claude-code@2.1.186
```

```powershell
docker build -t plugness-claude .
$env:PLUGNESS_CLAUDE_IMAGE = docker image inspect --format '{{.Id}}' plugness-claude
plugness run scout-a --brief task.yaml --host claude
```

The Claude Code version inside the image must match `claude --version` on the host, with `node`, `sh`, and `claude` on `PATH` (plus any tools `Bash` needs such as `git` or `python`). `PLUGNESS_CLAUDE_IMAGE` accepts only a `sha256:<64 hex digits>` digest, and Plugness never pulls remote images.

The container starts with no network and a read-only root filesystem. It sees only the Workcell mounted at `/work` and a session state directory; real Claude credentials and Connector secrets never enter the container.

Before startup, Plugness verifies that forbidden writes and network connections inside the container are blocked. Run `plugness doctor --host claude --probe` to inspect measured levels per Blueprint:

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

Keep three container limits in mind. First, commands chained with `;`, `&&`, `||`, or `|` are evaluated individually, but redirections (`>`), variables (`$`), and wildcards (`*`) cannot be parsed and are refused; put complex logic in a Workcell script file instead. Second, Windows Docker Desktop cannot share mounts deeper than 11 path levels, so keep project paths shallow. Third, `git` commands inside the container do not work on Git worktree Workcells because repository metadata lives outside the container.

## 1.5 Configuration Merging

The final configuration applied to an Agent is merged across five layers in a fixed order and then checked against the organizational ceiling (`Project.spec.limits`).

```mermaid
flowchart LR
    D["Plugness Defaults"] --> PK["Pack (use:)"]
    PK --> PJ["plugness.yaml"]
    PJ --> BP["Blueprint"]
    BP --> AR["Run Args (--set)"]
    AR --> LM{"Project.spec.limits Check"}
    LM -->|"Within Ceiling"| OK["Pin Snapshot"]
    LM -->|"Exceeded / Omitted"| ERR["PLG-5101 / PLG-5102"]
```

Later layers override earlier ones, but values exceeding `Project.spec.limits` are rejected with `PLG-5101` rather than silently clamped. Omitting a field that has a ceiling in `limits` also raises `PLG-5102`, preventing defaults from bypassing limits.

User-global settings (`~/.claude`, `~/.codex`) are never read, so every developer running from the same repository gets identical configuration. Unresolvable conflicts (such as read-only and write-required on the same target) fail with `PLG-5003` or `PLG-6001` instead of silently overriding by file order.

Trace where any value came from using `provenance`:

```sh
plugness read provenance --key "Blueprint/reader:spec.fence.fs"
```

```json
{
  "status": "ok",
  "result": {"entries": [{"kind": "Blueprint", "name": "reader", "key_path": "spec.fence.fs",
    "origin": {"layer": "blueprint", "source": ".plugness/blueprints/reader.yaml", "line": 10, "column": 11}}]},
  "runtime_application": "not_checked",
  "snapshot_id": "sha256:b363ae61…"
}
```

## 1.6 Snapshots

A configuration that passes `validate` is pinned as an immutable snapshot. The snapshot ID is a SHA-256 hash computed from all source files, referenced files, schema version, and interpreter version.

Each session is bound to one snapshot at startup, so editing YAML files during a run never affects active sessions. Conversely, editing YAML after `apply` without running `apply` again causes new sessions to fail with `PLG-9003`. To adjust settings for a running session, use Live Config in [Chapter 7. Intervening Live](07-intervene-live.md).

## 1.7 Reader: Querying Configuration

Reader is a read-only interface for structurally querying final configuration from a validated snapshot. Humans run `plugness read` from the CLI, and Agents call the automatically attached `plugness_read` tool.

Grepping raw YAML files cannot show merged values or provenance, whereas Reader evaluates through the same interpreter used at runtime so query results never drift from execution. The six most common queries are:

```sh
# 1. Inspect a role and its linked resources
plugness read role --role reviewer

# 2. View the final merged configuration
plugness read effective_config --role reviewer

# 3. Trace the source file and line of a specific setting
plugness read provenance --key "Blueprint/reviewer:spec.tools"

# 4. Inspect the snapshot configuration and applied Live revision for a run
plugness read run_config --snapshot sha256:...

# 5. List current configuration errors and warnings
plugness read diagnostics

# 6. Verify which resources were actually loaded
plugness read list --kind Blueprint
```

All Reader responses share a common JSON envelope. Missing targets, denied access, or internal errors return explicit codes from `PLG-9053` to `PLG-9056` instead of an empty list, preventing an empty response from being mistaken for "no restrictions."

> **Caution.** Reader displays declared configuration, not proof of host enforcement. Verify actual enforcement through `doctor --probe` and Action Trail records.

## 1.8 Command Summary for This Chapter

```sh
plugness init --frontend yaml --preset NAME      # Generate initial project files
plugness validate                                # Validate config and print snapshot ID
plugness plan --host claude|codex                # Check required vs. achievable levels
plugness doctor --host H --probe --require L3    # Probe host enforcement
plugness apply --host claude|codex               # Apply host config (--dry-run, --yes)
plugness drift --host claude|codex               # Find manual edits after apply
plugness run BLUEPRINT --brief FILE [--host H]   # Start a session
plugness run --resume SESSION                    # Resume an interrupted session
plugness approve --list                          # List calls waiting for approval
plugness read OPERATION [--role R]               # Query snapshot configuration
plugness explain PLG-nnnn                        # Explain an error code
```

---

**Next Chapter:** [Chapter 2. Defining Agents](02-define-agents.md) covers Blueprint, Brief, Class, Workcell, Tool Port, and Agent Handle in detail.
