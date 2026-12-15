# YAML Authoring Guide

> Languages: **English** | [한국어](../ko/yaml.md) | [简体中文](../zh-CN/yaml.md)

This guide covers authoring Plugness configurations with the YAML frontend (`plugness-iac`) and the `plugness` CLI. Authoring levels 0–3 describe configuration complexity and are separate from security enforcement levels `L0`–`L3`.

For frontend-specific details, see [`plugness-iac/README.md`](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) and [Packs & Presets](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/en/packs-and-presets.md).

## Prerequisites

Install the `plugness` core executable, `plugness-frontend-yaml`, `plugness-frontend-onto`, a hash-verified `frontends.lock`, and the host manifest from the same bundle.

To build a local development bundle from the repository root:

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

## Level 0 — Start with Two Files or a Preset

Create `plugness.yaml`:

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

Create `.plugness/blueprints/worker.yaml`:

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

Or bootstrap a new directory from one of the seven presets (`starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`):

```powershell
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate
plugness fmt --check
```

`validate` verifies schema and core contracts; host installation and enforcement measurement are checked separately via `plan` and `doctor --probe`. The core owns `.plugness/packs.lock`; frontends return file plans rather than writing directly.

## Level 1 — Override Only What You Need

Specify fields on `Blueprint.spec` such as `class: standard`, `tools: [Read]`, and `fence: {fs: read_only, shell: "off"}`. Project values overlay pack values. Plain arrays replace earlier layers; supported list fields also accept `$append` and `$prepend`. Policy rule order is significant—an earlier `deny` is not undone by a later rule.

- Use `instructions: file://instructions.md` to embed a project-local file into IR (no environment interpolation or network fetch). To write literal text starting with `file://`, use a literal block scalar (`|-`).
- Export editor JSON Schemas to `.plugness/schema/` with `plugness schema export` (no remote `$ref`).
- Unknown fields fail with source position, error code, and repair hint. Look up any code with `plugness explain PLG-3104`.

## Level 2 — Policies, Operating Resources & `rules:` Shorthand

Place `Policy`, `Shield`, `Check`, `Budget`, `Egress`, `Routes`, `Operations`, and `Watch` resources in their respective `.plugness/<kind>/` directories and reference them by `metadata.name`. Every resource requires `apiVersion`, `kind`, `metadata.name`, and `spec`.

Example `.plugness/policies/no-curl.yaml`:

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

YAML `rules:` shorthand expands deterministically into ordinary IR resources (`Policy`, `Check`, `Brief`, `Shield`, `Watch`, and Blueprint fields). Inspect expanded output with `plugness explain --compile`. Note that explicit Policy `match` and `rules:` shorthand `when` use distinct syntaxes.

## Level 3 — Format, Freeze, Verify & Convert

```powershell
plugness fmt --check
plugness fmt --yes
plugness migrate --to plugness/v1alpha1
plugness freeze
plugness golden verify <golden-id>
plugness diff <golden-id-a> <golden-id-b>
plugness convert --to onto --out converted-onto
```

- `fmt` preserves comments while normalizing key order, quoting, and indentation; `fmt --yes` publishes reviewed changes through the core with backup.
- `freeze` creates a content-addressed golden image embedding resolved IR, used pack contents, lock records, and host-manifest version. `golden verify` returns `0` for equal resources and `10` for source drift.
- `convert --to onto` writes expanded concrete resources through the IR and recompiles with the Ontology frontend before reporting `roundtrip_verified`.
- Before applying to a host, review `plugness plan --host codex` (or `claude`), probe enforcement with `doctor --probe`, and apply explicitly with `apply --yes`.

## Strict YAML Constraints

- File size limit: 1 MiB per YAML file; 16 MiB total project input; max 1,024 files and 2,048 IR resources.
- Prohibited YAML constructs: anchors (`&`), aliases (`*`), merge keys (`<<`), arbitrary tags, and duplicate keys.
- Omitting `Project.spec.default_domain` derives the single declared Domain by default. To explicitly omit a default Domain, set `default_domain: null` (authoring-only marker stripped before IR emission).
