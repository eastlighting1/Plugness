# Plugness Node.js 绑定 (`plugness`)

> 语言: [English](README.md) | [한국어](README.ko.md) | **简体中文**

面向 `plugness` 核心的 ESM + TypeScript 客户端（`Node.js >= 20`）。所有调用均通过 IPC 转发至同一个 Rust 核心，确保策略裁决、配置校验、快照与审计日志与 CLI 完全一致。

## 安装

```sh
# 核心 + YAML 与 Ontology 前端
npm i plugness

# 仅核心（Direct JSON IR）
npm i plugness-core
```

## 使用示例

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

### 环境变量

- `PLUGNESS_CHECK_EXECUTABLES`：`check-executables.lock` 的绝对路径。如果项目使用 Output Check 的 `commands`，请在调用 `Plugness.open` 或启动 CLI 之前设置该变量；未设置时检查会被拒绝。

## API 概览

`Plugness.open(root, options)` 返回的 `Plugness` 实例提供以下接口：

- **顶层方法**：`validate`、`plan`、`apply`、`drift`、`run`、`resume`、`doctor`、`explain`、`diff`、`freeze`、`goldenVerify`、`convert`、`events`、`close`
- **子模块 API**：`reader`、`ir`、`live`、`control`、`approvals`、`ledger`、`tasks`、`hub`、`knowledge`、`watch`、`trail`、`cache`、`hook`、`extensions`、`backends`、`conformance`

TypeScript 类型定义见 [`index.d.ts`](index.d.ts)，完整操作说明请参阅 [Plugness 文档](../../docs/zh-CN/README.md)。
