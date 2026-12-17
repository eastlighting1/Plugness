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
  console.log({ validation });
} finally {
  await client.close();
}
```

使用 `plugness-core` 0.1.5 的 `readonly` 预设时，即使 `validate` 成功，`plan` 仍可能报告 `PLG-6013`。`limits/operator-deny-bash` 规则检查 Bash 未提供的 `argv`，因此无法通过该规则阻止 Bash 执行。后续版本已修复此问题。

`PLUGNESS_CHECK_EXECUTABLES`：`check-executables.lock` 的绝对路径。要使用 Output Check 的 `commands`，请在 `Plugness.open` 或 CLI 启动前设置。未设置时，该检查会被拒绝。

## 可用命名空间

`Plugness.open(root, options)` 返回的 `Plugness` 实例包含：
- 顶层方法：`validate`、`plan`、`apply`、`drift`、`run`、`resume`、`doctor`、`explain`、`diff`、`freeze`、`goldenVerify`、`convert`、`events`、`close`
- 子模块 API：`reader`、`ir`、`live`、`control`、`approvals`、`ledger`、`tasks`、`hub`、`knowledge`、`watch`、`trail`、`cache`、`hook`、`extensions`、`backends`、`conformance`

类型定义见 [`index.d.ts`](index.d.ts)，完整操作语义请参阅 [Plugness 文档](../../docs/zh-CN/README.md)。
