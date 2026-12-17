# Plugness Python 绑定 (`plugness`)

> 语言: [English](README.md) | [한국어](README.ko.md) | **简体中文**

面向 `plugness` 核心的异步（附同步封装）IPC 客户端（`Python >= 3.11`）。策略裁决、Schema 校验、快照与审计记录均由与 CLI 相同的 Rust 核心执行。

## 安装

```sh
# 核心 + YAML 与 Ontology 前端
uv add plugness
# 或: pip install plugness

# 仅核心（Direct JSON IR）
uv add plugness-core
```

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

同步脚本可使用 `plugness.open_sync("./my-project", domain="default")`。

### 环境变量

- `PLUGNESS_CHECK_EXECUTABLES`：`check-executables.lock` 的绝对路径。如果项目使用 Output Check 的 `commands`，请在打开客户端前设置该变量；未设置时检查会被拒绝。

## 打包与文档

- 构建入口：[`plugness/pyproject.toml`](plugness/pyproject.toml) (`setuptools>=77`)
- 完整文档：[Plugness 文档（简体中文）](../../docs/zh-CN/README.md)
