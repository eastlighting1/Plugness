# Plugness Node.js Binding (`plugness`)

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

ESM + TypeScript client (`Node.js >= 20`) for the `plugness` core. Every call runs through the same Rust core over IPC, so policy decisions, configuration validation, snapshots, and audit trails match the CLI.

## Installation

```sh
# Core + YAML & Ontology frontends
npm i plugness

# Core only (Direct JSON IR)
npm i plugness-core
```

## Quick Example

```js
import { Plugness } from 'plugness';

const client = await Plugness.open('./my-project', {
  domain: 'default',
});

try {
  const validation = await client.validate();
  console.log({ validation });
} finally {
  await client.close();
}
```

### Environment Variables

- `PLUGNESS_CHECK_EXECUTABLES`: Absolute path to `check-executables.lock`. Set this before calling `Plugness.open` (or running the CLI) if your project uses Output Check `commands`; otherwise those checks are rejected.

## API Overview

`Plugness.open(root, options)` returns a `Plugness` instance exposing:

- **Top-level methods**: `validate`, `plan`, `apply`, `drift`, `run`, `resume`, `doctor`, `explain`, `diff`, `freeze`, `goldenVerify`, `convert`, `events`, `close`
- **Sub-APIs**: `reader`, `ir`, `live`, `control`, `approvals`, `ledger`, `tasks`, `hub`, `knowledge`, `watch`, `trail`, `cache`, `hook`, `extensions`, `backends`, `conformance`

TypeScript declarations live in [`index.d.ts`](index.d.ts). For full operational semantics, see the [Plugness documentation](../../docs/en/README.md).
