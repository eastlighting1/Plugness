# Plugness Node.js Binding (`plugness`)

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

ESM + TypeScript binding (`Node.js >= 20`) for the `plugness` core. Calls the same Rust core over IPC so policy decisions, validation, snapshots, and audit trails match the CLI identically.

## Usage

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

With `plugness-core` 0.1.5 and the `readonly` preset, `validate` can succeed while `plan` reports `PLG-6013`. The `limits/operator-deny-bash` rule checks `argv`, which Bash does not provide. Do not rely on this rule to block Bash. Later versions fix this.

`PLUGNESS_CHECK_EXECUTABLES`: absolute path of a `check-executables.lock`. Set it before `Plugness.open` or the CLI starts to use Output Check `commands`. Without it, such a check is refused.

## Available Namespaces

`Plugness.open(root, options)` returns a `Plugness` instance exposing:
- Top-level methods: `validate`, `plan`, `apply`, `drift`, `run`, `resume`, `doctor`, `explain`, `diff`, `freeze`, `goldenVerify`, `convert`, `events`, `close`
- Sub-APIs: `reader`, `ir`, `live`, `control`, `approvals`, `ledger`, `tasks`, `hub`, `knowledge`, `watch`, `trail`, `cache`, `hook`, `extensions`, `backends`, `conformance`

Type definitions are exported from [`index.d.ts`](index.d.ts). See the [Plugness documentation](../../docs/en/README.md) for full operation semantics.
