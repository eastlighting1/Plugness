# 错误码参考 (`PLG-nnnn`)

> 语言: [English](../en/errors.md) | [한국어](../ko/errors.md) | **简体中文**

所有面向用户的诊断信息均使用定义在 [`spec/errors/error-catalog.json`](../../spec/errors/error-catalog.json) 中的稳定 `PLG-nnnn` 错误码（9 个阶段，共 221 个）。可在 CLI 中直接查询任意错误码：

```powershell
plugness explain PLG-3104
```

## 按阶段划分的错误码区间

| 区间 | 数量 | 归属 | 阶段与常见原因 |
| --- | ---: | --- | --- |
| `PLG-1xxx` | 14 | 前端 | **发现与加载**：缺少入口文件（`PLG-1001`）、路径越界跳出项目根目录（`PLG-1002`）、类型目录含子目录（`PLG-1007`）、符号链接/边界违规 |
| `PLG-2xxx` | 12 | 前端 | **表面语法**：重复键（`PLG-2001`）、禁用 YAML 锚点/别名/合并/标签（`PLG-2002`）、Turtle 语法错误、解析器大小/嵌套/预算超限 |
| `PLG-3xxx` | 34 | 核心与前端 | **Schema 与形状校验**：不支持的 `irVersion`（`PLG-3001`）、未知键、类型/枚举/范围错误、SHACL 形状违规 |
| `PLG-4xxx` | 7 | 前端与核心 | **引用解析**：引用的资源不存在（`PLG-4001`）、重复资源定义（`PLG-4002`）、未解析的导入或 Pack |
| `PLG-5xxx` | 16 | 前端与核心 | **合并、上限与推导**：不兼容的分层合并类型（`PLG-5001`）、对非列表使用 `$append`/`$prepend`（`PLG-5002`）、违反 `Project.limits`、推理冲突 |
| `PLG-6xxx` | 30 | 核心 | **语义校验**：`fence.fs: read_only` 与写入工具冲突（`PLG-6001`）、通配符工具名（`PLG-6002`）、委派/链接环路、缺少幂等/状态声明 |
| `PLG-7xxx` | 12 | 核心 | **宿主能力与实测**：要求级别超出宿主可达级别（`PLG-7001`）、实测级别低于要求级别（`PLG-7002`）、不支持的宿主版本 |
| `PLG-8xxx` | 21 | 核心 | **规范化、锁定与 FEP**：无法规范化的值（`PLG-8001`）、前端输出超限（`PLG-8002`）、`frontends.lock` 哈希不匹配、Golden Image 漂移 |
| `PLG-9xxx` | 75 | 核心 | **运行时强制与运维**：Hook 默认拒绝（`PLG-9001`）、快照缺失/损坏（`PLG-9002`）、Shield 拦截、预算耗尽、审批超时、Trail 完整性失败、IPC 错误 |

## 排查流程

1. **编译期（`PLG-1xxx`–`PLG-6xxx`）**：按诊断给出的文件与行号修正后重新运行 `plugness validate`；使用 `plugness explain --compile` 查看 `rules:` 简写或本体落地展开结果。
2. **宿主准入（`PLG-7xxx`）**：运行 `plugness plan --host <host>` 与 `plugness doctor --probe --host <host>` 区分声明与实测能力，切勿降低 `requires` 绕过失败项。
3. **运行期（`PLG-9xxx`）**：依次检查 `plugness ledger show TASK`、`plugness trail query --domain DOMAIN --task TASK` 与 `plugness explain --rule RULE --session SESSION`，详见 [运维、交接与恢复指南](operations.md)。
