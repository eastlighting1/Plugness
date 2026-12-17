# 10-Minute Hands-On Plugness Walkthrough

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

This walkthrough needs only an **empty directory** and **`uv add plugness`**—no API keys or Docker required. Across seven short steps, you will experience five core Plugness capabilities firsthand:

- Fail-closed static validation catching dangerous misconfigurations before any model call (`PLG-6001`)
- Layering your own `.env` deny policy on top of a bundled pack with `$prepend`
- Querying merged configuration and exact provenance through `Reader` instead of grepping YAML
- Freezing an immutable Golden Image, detecting config drift, and inspecting field-level `diff`
- Lossless YAML → Ontology (Turtle) conversion producing the exact same SHA-256 snapshot ID

```mermaid
flowchart LR
    S1["1. Init & Validate"] --> S2["2. Trigger PLG-6001"]
    S2 --> S3["3. Add .env Policy"]
    S3 --> S4["4. Reader Provenance"]
    S4 --> S5["5. Freeze & Diff"]
    S5 --> S6["6. Convert to Ontology"]
    S6 --> S7["7. Plan & Python API"]
```

## Prerequisites: Install Plugness in an Empty Folder

Create an empty directory and install `plugness` with `uv` (Windows x64, Python 3.11+):

```sh
mkdir plugness-lab
cd plugness-lab
uv init --no-readme
uv add plugness
uv run plugness --version
```

Once a version number (such as `0.1.6`) prints, you are ready.

## Step 1: Initialize and Validate Your First Project

Initialize `my-agent` with the `readonly` preset, lock bundled pack hashes, and validate:

```sh
mkdir my-agent
uv run plugness --root my-agent init --frontend yaml --preset readonly
uv run plugness --root my-agent pack lock
uv run plugness --root my-agent validate
```

Plugness creates `plugness.yaml` and `.plugness/blueprints/explorer.yaml`, and prints an immutable snapshot ID:

```text
Snapshot sha256:79cc3a761630329831459ba4fbbf4a967db8e0f2c8c3de2c0df56b481577ffdd
```

## Step 2: Introduce a Dangerous Change and Watch `PLG-6001` Stop It

The `readonly` preset sets `fence.fs: read_only`. Edit `my-agent/.plugness/blueprints/explorer.yaml` to add the `Write` tool:

```yaml
  tools: [Read, Write]
```

Run `validate` again:

```sh
uv run plugness --root my-agent validate
```

Before a single model call can happen, Plugness rejects the contradiction with exact file coordinates and a repair hint:

```text
Configuration validation failed
.plugness/blueprints/explorer.yaml:6:3  error  PLG-6001
Blueprint "explorer" has fence.fs read_only but lists write tool "Write"
hint: remove "Write" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

Inspect the full explanation with `uv run plugness --root my-agent explain PLG-6001`, then revert `tools` back to `tools: [Read]`.

## Step 3: Add a Custom Policy to Block `.env` Reads

Create `my-agent/.plugness/policies/block-env.yaml`:

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata:
  name: block-env
spec:
  rules:
    - id: deny-dotenv
      tool: Read
      match: {path: {glob: ["**/.env*"]}}
      decide: deny
      reason: Secrets files must never be read by the agent.
```

Attach it to `my-agent/.plugness/blueprints/explorer.yaml` using `$prepend` so it runs before the pack's `readonly-policy` (an earlier `deny` cannot be undone by a later `allow`):

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: explorer
spec:
  tools: [Read]
  instructions: |
    Explore the project and report findings without changing files.
  policy:
    $prepend: [block-env]
```

Re-run validation to produce a new snapshot ID:

```sh
uv run plugness --root my-agent validate
```

## Step 4: Query Effective Config and Provenance with `Reader`

Ask the policy core directly for the merged configuration and where `fence.fs` came from:

```sh
uv run plugness --root my-agent read effective_config --role explorer
uv run plugness --root my-agent read provenance --key "Blueprint/explorer:spec.fence.fs"
```

`effective_config` shows `policy: ["block-env", "readonly-policy"]`, and `provenance` traces `spec.fence.fs` directly back to `plugness:pack/readonly@1`.

## Step 5: Freeze a Golden Image, Detect Drift, and Run `diff`

Freeze the verified configuration into an immutable Golden Image and verify it:

```sh
uv run plugness --root my-agent freeze
uv run plugness --root my-agent golden verify <GOLDEN_ID_1>
```

Now edit `explorer.yaml` to change `tools: [Read]` to `tools: [Read, Grep]`, and re-run verification:

```sh
# Exits with code 10 and PLG-8201 (source drift detected)
uv run plugness --root my-agent golden verify <GOLDEN_ID_1>

# Freeze the updated state and inspect the exact field-level diff
uv run plugness --root my-agent freeze
uv run plugness --root my-agent diff <GOLDEN_ID_1> <GOLDEN_ID_2>
```

```text
  changed  Blueprint/explorer spec.tools
           + "Grep"
The configuration is different.
```

## Step 6: Convert YAML to Ontology (Turtle) with Identical Snapshot IDs

Convert the YAML project into RDF/Turtle ontology files and validate both directories:

```sh
uv run plugness --root my-agent convert --to onto --out onto-copy
uv run plugness --root my-agent validate
uv run plugness --root my-agent/onto-copy validate
```

Both commands print the **exact same `Snapshot sha256:...`**—proving that both frontends compile equivalent semantics to the exact same canonical IR.

## Step 7: Preview Host Plan and Call Plugness from Python

Preview what Plugness will check and generate for Codex (or Claude Code):

```sh
uv run plugness --root my-agent plan --host codex
```

You can also query the same Rust core from Python using [`check.py`](check.py):

```sh
uv run python check.py ./my-agent
```

```text
Snapshot ID : sha256:...
Fence fs    : read_only
Tools       : ['Read', 'Grep']
Policies    : ['block-env', 'readonly-policy']
```

## Next Steps

- Connect a live `claude` or `codex` host in [Chapter 1: Getting Started](../../docs/en/ecosystem/01-getting-started.md).
- Explore a full multi-agent bugfix team in [CS-A: First Agent Team](../../docs/en/case-studies/cs-a-first-agent-team.md).
