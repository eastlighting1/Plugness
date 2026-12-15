# Plugness Node.js 绑定 (`plugness`)

> 语言: [English](README.md) | [한국어](README.ko.md) | **简体中文**

面向 `plugness` 核心的 ESM + TypeScript 绑定（`Node.js >= 20`）。通过 IPC 调用同一个 Rust 核心，确保策略裁决、配置校验、快照与审计日志与 CLI 完全一致。

## 使用示例

```js
import { Plugness } from 'plugness';

const client = await Plugness.open('./my-project', {
  domain: 'default',
});

try {
  const validation = await client.validate();
  const plan = await client.plan({ host: 'codex' });
  console.log({ validation, plan });
} finally {
  await client.close();
}
```

## 可用命名空间

`Plugness.open(root, options)` 返回的 `Plugness` 实例包含：
- 顶层方法：`validate`、`plan`、`apply`、`drift`、`run`、`resume`、`doctor`、`explain`、`diff`、`freeze`、`goldenVerify`、`convert`、`events`、`close`
- 子模块 API：`reader`、`ir`、`live`、`control`、`approvals`、`ledger`、`tasks`、`hub`、`knowledge`、`watch`、`trail`、`cache`、`hook`、`extensions`、`backends`、`conformance`

类型定义见 [`index.d.ts`](index.d.ts)，完整操作语义请参阅 [Plugness 文档](../../docs/zh-CN/README.md)。
