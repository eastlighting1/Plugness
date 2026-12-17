# 错误码参考 (`PLG-nnnn`)

> 语言: [English](../en/errors.md) | [한국어](../ko/errors.md) | **简体中文**

所有面向用户的诊断信息均使用定义在 [`spec/errors/error-catalog.json`](../../spec/errors/error-catalog.json) 中的稳定 `PLG-nnnn` 错误码（9 个阶段，共 221 个）。首数字直接对应流水线中的拦截阶段，您也可以在 CLI 中随时查询任意错误码：

```sh
plugness explain PLG-3104
```

```mermaid
flowchart LR
  A["发现与解析 (PLG-1xxx–2xxx)"] --> B["Schema、引用与合并 (PLG-3xxx–5xxx)"]
  B --> C["语义与宿主准入 (PLG-6xxx–7xxx)"]
  C --> D["规范化与锁定 (PLG-8xxx)"]
  D --> E["运行时与运维 (PLG-9xxx)"]
```

## 编译期诊断 (`PLG-1xxx`–`PLG-6xxx`)

编译阶段依次执行文件发现、表面语法、Schema、引用解析、分层合并与跨资源语义校验：

- **发现与表面语法（前端）**
  - `PLG-1xxx`（14 个）：缺少入口文件（`PLG-1001`）、路径越界跳出项目根目录（`PLG-1002`）、类型目录含子目录（`PLG-1007`）以及符号链接和边界违规。
  - `PLG-2xxx`（12 个）：重复键（`PLG-2001`）、禁用的 YAML 锚点/别名/合并/标签（`PLG-2002`）、Turtle 语法错误，以及解析器大小、嵌套深度或预算超限。
- **结构、引用与分层合并（前端与核心）**
  - `PLG-3xxx`（34 个）：不支持的 `irVersion`（`PLG-3001`）、未知键、类型/枚举/范围错误以及 SHACL 形状违规。
  - `PLG-4xxx`（7 个）：引用的资源不存在（`PLG-4001`）、重复资源定义（`PLG-4002`）或未解析的导入与 Pack。
  - `PLG-5xxx`（16 个）：不兼容的分层合并类型（`PLG-5001`）、对非列表使用 `$append`/`$prepend`（`PLG-5002`）、违反 `Project.limits` 以及本体推理冲突。
- **跨资源语义不变量（核心）**
  - `PLG-6xxx`（30 个）：`fence.fs: read_only` 与写入工具冲突（`PLG-6001`）、通配符工具名（`PLG-6002`）、委派或链接环路，以及写操作工具缺少幂等或状态声明。

## 宿主准入、规范化与锁定 (`PLG-7xxx`–`PLG-8xxx`)

在配置交付宿主执行前，核心会校验宿主能力与前端完整性：

- `PLG-7xxx`（12 个，核心）：宿主能力与实测失败，包括要求级别超出宿主可达级别（`PLG-7001`）、实测级别低于要求级别（`PLG-7002`）或宿主版本不受支持。
- `PLG-8xxx`（21 个，核心）：规范化、前端锁定与前端执行协议（FEP）完整性，用于拦截无法规范化的值（`PLG-8001`）、前端输出超限（`PLG-8002`）、`frontends.lock` 哈希不匹配以及 Golden Image 漂移。

## 运行时强制与运维 (`PLG-9xxx`)

规模最大的 `PLG-9xxx`（75 个，核心）覆盖运行期执行与运维故障：

- Hook 默认拒绝（`PLG-9001`）与快照缺失或损坏（`PLG-9002`）
- Input/Output Shield 拦截、预算耗尽与审批超时
- Action Trail 完整性失败、守护进程 IPC 与后端适配器错误

## 排查流程

1. **编译期（`PLG-1xxx`–`PLG-6xxx`）**：按诊断给出的文件与行号修正后重新运行 `plugness validate`；使用 `plugness explain --compile` 查看 `rules:` 简写或本体落地展开结果。
2. **宿主准入（`PLG-7xxx`）**：运行 `plugness plan --host <host>` 与 `plugness doctor --probe --host <host>` 区分声明与实测能力，切勿降低 `requires` 绕过失败项。
3. **运行期（`PLG-9xxx`）**：依次检查任务账本、审计轨迹与规则说明：

```sh
plugness ledger show TASK
plugness trail query --domain DOMAIN --task TASK
plugness explain --rule RULE --session SESSION
```

## 下一步

- 完整故障排查与恢复步骤：[运维、交接与恢复指南](operations.md)
- 完整命令与选项查阅：[CLI 与 Schema 参考](../reference/cli-and-schema.md)
