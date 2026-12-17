# 发布与验证流程

> 语言: [English](../en/release.md) | [한국어](../ko/release.md) | **简体中文**

本文档概述 Plugness 的可复现构建、验证与发布资产打包流程。

## 1. 本地与 CI 检查

在仓库根目录运行统一检查入口：

```sh
python assemble.py
node tools/check.mjs
```

`tools/check.mjs` 会校验生成契约（错误码目录、参数、操作词汇）、许可证声明、一致性语料，以及整个 Cargo workspace 的构建与测试（`MSRV 1.85`，edition 2024）。

## 2. 构建可运行 Bundle

完整的可运行 bundle 包含 `plugness` 核心、`plugness-frontend-yaml`、`plugness-frontend-onto`、哈希锁定的 `frontends.lock` 与版本化宿主 manifest：

```powershell
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/plugness-bundle
```

生产 bundle 禁用故障注入，可通过 `plugness doctor --json` 核查 `failpoints` 状态。

## 3. 源码归档

**确定性源码归档**：生成包含 `SOURCE-INVENTORY.json` 的可复现 PAX tar 归档，自动排除 `target/`、缓存与原始运行日志。

```sh
python tools/release/source-distribution.py --out dist/plugness-source.tar
```

## 4. 发布门禁与打包边界

- **打包入口**
  - Rust workspace：[Cargo.toml](../../Cargo.toml)
  - Node.js 绑定：[bindings/node/package.json](../../bindings/node/package.json)
  - Python 绑定：[bindings/python/plugness/pyproject.toml](../../bindings/python/plugness/pyproject.toml)
- **发布判定标准**
  - 本地单元测试与合成宿主通过与真实宿主 G0 实测、实模型评测（`eval/`）、长时 Fuzz 与性能门禁分开追踪。
  - 未执行门禁应标记为 `not_run`，绝不视作零失败。

## 下一步

- 三个仓库发布 PyPI、npm 包与独立 Windows ZIP 的流程：[独立发布流程](../../BUILD-PACKAGES.md)
- 生产环境部署、实测与恢复：[运维、交接与恢复指南](operations.md)
- 系统流水线与 Crates 分布：[Plugness 架构说明](architecture.md)
