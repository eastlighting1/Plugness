# Plugness Python 绑定 (`plugness`)

> 语言: [English](README.md) | [한국어](README.ko.md) | **简体中文**

面向 `plugness` 核心的轻量级异步（附同步封装）IPC 客户端（`Python >= 3.11`）。所有策略裁决、Schema 校验、快照与审计记录均在 Rust 核心中执行。

## 使用示例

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

使用 `plugness-core` 0.1.5 的 `readonly` 预设时，即使 `validate` 成功，`plan` 仍可能报告 `PLG-6013`。`limits/operator-deny-bash` 规则检查 Bash 未提供的 `argv`，因此无法通过该规则阻止 Bash 执行。后续版本已修复此问题。

同步入口可通过 `plugness.open_sync(root, ...)` 调用。

## 打包与文档

- 构建入口：[`pyproject.toml`](plugness/pyproject.toml) (`setuptools>=77`)
- 完整文档：[Plugness 文档（简体中文）](../../docs/zh-CN/README.md)
