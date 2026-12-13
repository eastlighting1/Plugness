# Direct JSON IR

Install `plugness-core` and run these commands in this directory. The sample uses a placeholder model named `m`. Choose an available model before running a host.

```sh
plugness validate --ir config.json
plugness plan --host codex --ir config.json
plugness apply --host codex --ir config.json --dry-run
plugness run worker --host codex --brief brief.json --ir config.json
```

With uv, prefix each command with `uv run`. The current directory is the default project root for direct IR. Use `--root` to select another root. The JSON file must be inside that root. Core normalizes the frontend identity and computes the input digest. Neither frontend executable is required.

A valid IR can still produce a pending plan (exit 4) when host measurements are missing. CLI apply inspects the plan and reports `written: false`. Writing managed files requires a measured plan and confirmation through the trusted runtime. A changed IR file invalidates the prepared plan.

Run requires a compatible host CLI, credentials, a configured model and verified host controls. The brief supplies values to the IR template. A real run can issue model requests. Direct IR cannot be combined with frontend overrides, reproduction or a golden image.
