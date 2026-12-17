# Direct JSON IR Example

This example shows how to run `plugness-core` directly against a compiled JSON IR file without installing either the YAML or Ontology frontend.

## Prerequisites

Install `plugness-core` (for example `uv add plugness-core` or `npm i plugness-core`). Before running a live host session, replace the placeholder model `m` in `config.json` with a model available in your account.

## Commands

Run from this directory (prefix with `uv run` or `npx` for project-local installs):

```sh
plugness validate --ir config.json
plugness plan --host codex --ir config.json
plugness apply --host codex --ir config.json --dry-run
plugness run worker --host codex --brief brief.json --ir config.json
```

## Notes

- **Project root**: Direct IR uses the current directory as the project root unless `--root` is passed, and the JSON file must reside inside that root.
- **Plan and apply**: Even a valid IR returns a pending plan (exit code `4`) until the target host has been measured. Modifying `config.json` invalidates any previously prepared plan.
- **Live execution**: `plugness run` requires a compatible host CLI, valid credentials, a configured model, and verified host controls, and may incur model API calls.
- **Restrictions**: `--ir` cannot be combined with frontend `--set` overrides, `--reproduce`, or `--golden`.
