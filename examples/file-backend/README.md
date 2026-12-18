# File-Based Backend Adapter Example

`main.mjs` is a reference Plugness external backend adapter implemented in Node.js that persists state as JSON files. A single executable serves every Plugness backend interface; the `handshake.interface` field determines which interface it operates as.

## Prerequisites

- Node.js 20 or later
- `plugness` CLI

## Verification

Register this adapter in your project configuration under `Extension` (`kind: Extension`, `type: backend`) and run the built-in contract test:

```sh
plugness backend test <extension-name> --interface LedgerStore
```

`--interface` takes the interface name as `main.mjs` lists it (`LedgerStore`, `QueueStore`, `SecretStore`, and so on). You can omit it once the extension is attached under `Project.spec.backends`.

## Adapting for Production

To connect Plugness to your own storage or secret/metrics system, replace the file-backed `transaction`, `load`, and `write` helpers in [`main.mjs`](main.mjs) with calls to your target service while preserving the JSON-RPC protocol and refusal semantics.
