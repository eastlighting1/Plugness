# Release & Verification Process

> Languages: **English** | [한국어](../ko/release.md) | [简体中文](../zh-CN/release.md)

This guide summarizes the reproducible build, verification, and release-artifact packaging workflow for Plugness.

## 1. Local & CI Checks

Run the full repository verification entry point from the repository root:

```sh
python assemble.py
node tools/check.mjs
```

`tools/check.mjs` verifies generated contracts (error catalog, parameters, operation vocabulary), license notices, conformance corpora, and Cargo builds and tests across the workspace (`MSRV 1.85`, edition 2024).

## 2. Building a Verified Bundle

A runnable bundle packages the `plugness` core, `plugness-frontend-yaml`, `plugness-frontend-onto`, a hash-pinned `frontends.lock`, and the versioned host manifest:

```powershell
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/plugness-bundle
```

Production bundles disable fault injection; confirm `failpoints` status with `plugness doctor --json`.

## 3. Source Archive

**Deterministic source archive**: Produces a reproducible PAX tar archive with `SOURCE-INVENTORY.json`, excluding `target/`, caches, and raw run logs.

```sh
python tools/release/source-distribution.py --out dist/plugness-source.tar
```

## 4. Release Gates & Packaging Boundaries

- **Package boundaries**
  - Rust workspace: [Cargo.toml](../../Cargo.toml)
  - Node.js binding: [bindings/node/package.json](../../bindings/node/package.json)
  - Python binding: [bindings/python/plugness/pyproject.toml](../../bindings/python/plugness/pyproject.toml)
- **Release judgment**
  - Local unit and synthetic-host passes are tracked separately from live host G0 probes, live model evaluations (`eval/`), long-running fuzzing, and performance gates.
  - Report unexecuted gates as `not_run`; never count them as zero failures.

## Next Steps

- PyPI, npm, and standalone Windows ZIP publishing across all three repositories: [Independent Releases](../../BUILD-PACKAGES.md)
- Production deployment, probing, and recovery: [Operations, Handover & Recovery Guide](operations.md)
- System pipeline and workspace crates: [Plugness Architecture](architecture.md)
