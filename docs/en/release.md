# Release & Verification Process

> Languages: **English** | [한국어](../ko/release.md) | [简体中文](../zh-CN/release.md)

This document summarizes the reproducible build, verification, and release-artifact workflow for Plugness.

## 1. Local & CI Checks

Run the full repository verification entry point from the repository root:

```sh
python assemble.py
node tools/check.mjs
python tools/spec/trace-check --check
```

`tools/check.mjs` checks generated contracts (baseline, error catalog, parameters, operation vocabulary, coverage), license notices, conformance corpora, and Cargo builds and tests across the workspace (`MSRV 1.85`, edition 2024).

## 2. Building a Verified Bundle

A runnable bundle packages the `plugness` core, `plugness-frontend-yaml`, `plugness-frontend-onto`, a hash-pinned `frontends.lock`, and the versioned host manifest:

```powershell
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/plugness-bundle
```

Production bundles disable fault injection (`plugness doctor --json` verifies `failpoints` status).

## 3. Source Archive & Evidence Bundle

**Deterministic source archive**: Produces a reproducible PAX tar archive with `SOURCE-INVENTORY.json`, excluding `target/`, caches, and raw run logs.

```sh
python tools/release/source-distribution.py --out dist/plugness-source.tar
```

**Verification evidence release asset**: Raw run outputs, logs, and measurements under `tracking/` are excluded from git and packaged separately as a deterministic release asset.

```sh
python tools/release/evidence-bundle.py build --version <VERSION> --out dist/plugness-evidence-<VERSION>.tar.gz --summary docs/history/verification/<VERSION>.md
python tools/release/evidence-bundle.py verify dist/plugness-evidence-<VERSION>.tar.gz --summary docs/history/verification/<VERSION>.md
```

Local usernames are redacted before hashing, and `EVIDENCE-INVENTORY.json` pins SHA-256 checksums for every file.

## 4. Release Gates & Packaging Boundaries

- **Package boundaries**: Rust workspace ([Cargo.toml](../../Cargo.toml)), Node.js ([bindings/node/package.json](../../bindings/node/package.json)), and Python ([bindings/python/plugness/pyproject.toml](../../bindings/python/plugness/pyproject.toml)).
- **Release judgment**: Local unit and synthetic-host passes are distinct from live host G0 probes, live model evaluations (`eval/`), long-running fuzz campaigns, and performance gates. Unexecuted gates remain `not_run` in the acceptance ledger (`tracking/M7-ACCEPTANCE.md`).
- See [Independent releases](../../BUILD-PACKAGES.md) for how the three repositories publish PyPI and npm packages and build the standalone Windows ZIP.
