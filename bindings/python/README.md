# Plugness Python Binding (`plugness`)

> Languages: **English** | [한국어](README.ko.md) | [简体中文](README.zh-CN.md)

Thin asynchronous (and synchronous wrapper) IPC client (`Python >= 3.11`) for the `plugness` core. All policy decisions, schema validation, snapshots, and audit recording run in the Rust core.

## Usage

```python
import asyncio
import plugness

async def main():
    client = await plugness.open("./my-project", domain="default")
    try:
        validation = await client.validate()
        plan = await client.plan({"host": "codex"})
        print(validation, plan)
    finally:
        await client.close()

asyncio.run(main())
```

A synchronous entry point is also available via `plugness.open_sync(root, ...)`.

## Packaging & Docs

- Build entry point: [`pyproject.toml`](plugness/pyproject.toml) (`setuptools>=77`)
- Full documentation: [Plugness Documentation (EN)](../../docs/en/README.md)
