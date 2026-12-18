# YAML Authoring Guide

> Languages: **English** | [한국어](../ko/yaml.md) | [简体中文](../zh-CN/yaml.md)

`plugness-iac` parses project-local Strict YAML files, resolves pack and layer merges, and compiles them into the canonical IR executed by the Plugness core. This guide walks through authoring Levels 0 through 3.

```mermaid
flowchart LR
  Y["YAML Files (plugness.yaml, .plugness/)"] --> P["Strict Parser"]
  P --> M["Pack & Layer Merge"]
  M --> R["rules Shorthand Expansion"]
  R --> IR["Canonical IR"]
```

Authoring levels 0–3 describe configuration complexity and are separate from security enforcement levels L0–L3. The runnable source compiled directly by automated tests lives in [docs/user/yaml.md](../user/yaml.md).

## Before You Start

Install the core and YAML frontend (or install `plugness` if you also plan to convert between YAML and Ontology):

```sh
# Python (uv)
uv add "plugness-core[iac]"
# With both frontends: uv add plugness

# Node.js (npm)
npm i plugness-core plugness-iac
# With both frontends: npm i plugness
```

For project-local installs, prefix the commands below with `uv run` or `npx`. Contributors building from source can follow [Release & Verification](release.md).

## Level 0: Start with a Preset or Two Files

The fastest way to begin is initializing a new directory from one of the seven built-in presets. The commands below generate `plugness.yaml`, a default Blueprint, and the pack lock file.

```sh
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate
plugness fmt --yes
plugness fmt --check
```

You can also start manually with two files. First, create `plugness.yaml` at the project root:

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

Next, declare an Agent role in `.plugness/blueprints/worker.yaml`:

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

`validate` verifies schema and core contracts only. Check host installation and enforcement measurement separately with `plan` and `doctor --probe`. The core owns `.plugness/packs.lock`, while frontends return file plans without writing directly.

## Level 1: Override Only What You Need

Instead of copying pack defaults, specify only the fields you want to override in `Blueprint.spec`. Project values overlay pack values, and plain arrays replace earlier layers.

- **Extending lists**: Supported list fields accept `$append` and `$prepend` to add items before or after inherited values.
- **Rule order**: Policy rules evaluate in declared order, so an earlier `deny` cannot be undone by a later rule.
- **Local instruction files**: Use `instructions: file://instructions.md` to embed a project-local file into IR without environment interpolation or network requests. If you need literal text starting with `file://`, wrap it in a literal block scalar (`|-`).

Use the commands below for editor autocompletion and diagnostic lookups:

```sh
# Export self-contained JSON Schemas (no remote $ref) to .plugness/schema/
plugness schema export

# Inspect any error code with its repair hint
plugness explain PLG-3104
```

## Level 2: Policies, Operating Resources & `rules:` Shorthand

Place Policy, Shield, Check, Budget, Egress, Routes, Operations, and Watch resources under `.plugness/<kind>/` and reference them by `metadata.name`. Every resource file requires `apiVersion`, `kind`, `metadata.name`, and `spec`.

Below is `.plugness/policies/no-curl.yaml`, which blocks `curl` invocations through `Bash`:

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: no-curl}
spec:
  rules:
    - id: block-curl
      tool: Bash
      match: {argv: [curl, "**"]}
      decide: deny
      reason: Network access is not part of this task.
```

YAML `rules:` shorthand expands deterministically into standard IR resources. Inspect the expanded result with `plugness explain --compile`. Keep in mind that explicit Policy `match` and `rules:` shorthand `when` use distinct syntaxes.

## Level 3: Format, Freeze, Verify & Convert

Once your configuration stabilizes, use formatting, golden images, and format conversion to keep projects reproducible:

```sh
# Normalize key order and indentation while preserving comments
plugness fmt --check
plugness fmt --yes

# Freeze into a content-addressed Golden Image and check for drift
plugness freeze
plugness golden verify <golden-id>
plugness diff <golden-id-a> <golden-id-b>

# Convert the YAML project to an Ontology project
plugness convert --to onto --out converted-onto
```

- **Formatting & migration**: `fmt --yes` writes reviewed changes through the core with backup. Use `plugness migrate --to plugness/v1alpha1` when upgrading schema versions.
- **Golden Image verification**: `freeze` bundles resolved IR, pack contents, lock records, and host-manifest version. `golden verify` exits with `0` on match and `10` on source drift.
- **Round-trip conversion**: `convert --to onto` emits concrete ontology files through canonical IR and recompiles them with the Ontology frontend before reporting `roundtrip_verified`.

Always review the host plan and probe enforcement before applying changes:

```sh
plugness plan --host codex
plugness doctor --probe --host codex
plugness apply --host codex --yes
```

## Strict YAML Constraints

To guarantee deterministic parsing and bounded memory usage, `plugness-iac` enforces strict limits:

- **Size and resource bounds**: 1 MiB per YAML file, 16 MiB across the project, at most 1,024 files, and 2,048 IR resources.
- **Rejected constructs**: Anchors (`&`), aliases (`*`), merge keys (`<<`), arbitrary tags, and duplicate keys are always rejected.
- **Default Domain**: Omitting `Project.spec.default_domain` derives the single declared Domain automatically. To leave the project with no default Domain, set `default_domain: null` explicitly.

## Next Steps

- Seven starter presets and Codex setup: [Presets & Examples](presets.md)
- Detailed syntax and merge rules: [Syntax & Merge](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/en/syntax-and-merge.md)
- Full `plugness-iac` documentation: [Plugness-IaC README](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md)
