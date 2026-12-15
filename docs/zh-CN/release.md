# 发布与验证流程

> 语言: [English](../en/release.md) | [한국어](../ko/release.md) | **简体中文**

本文档概述 Plugness 的可复现构建、验证与发布资产打包流程。

## 1. 本地与 CI 检查

在仓库根目录运行统一检查入口：

```sh
python assemble.py
node tools/check.mjs
python tools/spec/trace-check --check
```

`tools/check.mjs` 会校验生成契约（baseline、错误码目录、参数、操作词汇、覆盖率）、许可证声明、一致性语料，以及整个 Cargo workspace 的构建与测试（`MSRV 1.85`，edition 2024）。

## 2. 构建可运行 Bundle

完整的可运行 bundle 包含 `plugness` 核心、`plugness-frontend-yaml`、`plugness-frontend-onto`、哈希锁定的 `frontends.lock` 与版本化宿主 manifest：

```powershell
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/plugness-bundle
```

生产 bundle 禁用故障注入（可通过 `plugness doctor --json` 核查）。

## 3. 源码归档与验证证据资产

- **确定性源码归档**：
  ```sh
  python tools/release/source-distribution.py --out dist/plugness-source.tar
  ```
  生成包含 `SOURCE-INVENTORY.json` 的可复现 PAX tar 归档（自动排除 `target/`、缓存与原始运行日志）。
- **验证证据发布资产**：
  `tracking/` 下的原始运行输出、日志与测量数据不提交至 git，而是单独打包为确定性发布资产：
  ```sh
  python tools/release/evidence-bundle.py build --version <VERSION> --out dist/plugness-evidence-<VERSION>.tar.gz --summary docs/history/verification/<VERSION>.md
  python tools/release/evidence-bundle.py verify dist/plugness-evidence-<VERSION>.tar.gz --summary docs/history/verification/<VERSION>.md
  ```
  本地用户名在计算哈希前会脱敏为 `user`，`EVIDENCE-INVENTORY.json` 锁定每个文件的 SHA-256。

## 4. 发布门禁与打包边界

- **打包入口**：Rust workspace（[Cargo.toml](../../Cargo.toml)）、Node.js（[bindings/node/package.json](../../bindings/node/package.json)）、Python（[bindings/python/plugness/pyproject.toml](../../bindings/python/plugness/pyproject.toml)）。
- **发布判定**：本地单元测试与合成宿主通过不代表真实宿主 G0 实测、实模型评测（`eval/`）、长时 Fuzz 与性能门禁通过；未执行门禁在验收台账（`tracking/M7-ACCEPTANCE.md`）中保持 `not_run`。
- 请参阅[独立发布流程](../../BUILD-PACKAGES.md)，了解三个仓库如何发布 PyPI、npm 包和 Windows ZIP。
