# Plugness Python Binding (`plugness`)

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

Asynchronous (with a synchronous wrapper) IPC client (`Python >= 3.11`) for the `plugness` core. Policy evaluation, schema validation, snapshots, and audit recording all run in the same Rust core as the CLI.

## Installation

```sh
# Core + YAML & Ontology frontends
uv add plugness
# or: pip install plugness

# Core only (Direct JSON IR)
uv add plugness-core
```

## Quick Example

```python
import asyncio
import plugness

async def main():
    client = await plugness.open("./my-project", domain="default")
    try:
        validation = await client.validate()
        print(validation)
    finally:
        await client.close()

asyncio.run(main())
```

For synchronous scripts, use `plugness.open_sync("./my-project", domain="default")`.

### Environment Variables

- `PLUGNESS_CHECK_EXECUTABLES`: Absolute path to `check-executables.lock`. Set this before opening a client (or running the CLI) if your project uses Output Check `commands`; otherwise those checks are rejected.

## Packaging & Documentation

- Build entry point: [`plugness/pyproject.toml`](plugness/pyproject.toml) (`setuptools>=77`)
- Full documentation: [Plugness Documentation](../../docs/en/README.md)
