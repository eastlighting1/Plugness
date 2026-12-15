# 1. 快速开始

> 语言: [English](../../en/ecosystem/01-getting-started.md) | [한국어](../../user/ecosystem/01-getting-started.md) | **简体中文**

本章介绍如何创建项目、校验配置并启动第一个 Agent，同时涵盖后续章节都会用到的基础概念（文件布局、配置合并、快照、Reader）。

## 1.1 准备工作

| 准备项 | 用途 |
|---|---|
| `plugness` 可执行文件 | 所有命令的统一入口 |
| `plugness-frontend-yaml`、`plugness-frontend-onto` | 解析 YAML 与 ontology 配置的 frontend |
| `frontends.lock` | 锁定 frontend 二进制文件的 SHA-256 哈希 |
| host manifest | 目标宿主（Claude Code、Codex）的能力契约 |
| 宿主 CLI | 实际运行 Agent 的 `claude` 或 `codex` |

上述四项 Plugness 文件来自同一个 bundle，构建方法见 [YAML 指南](../yaml.md#准备工作)。

如需以库形式调用，可使用 Node 包 `plugness`。CLI 与库共用同一内核，因此判定结果完全一致。

## 1.2 项目文件布局

```text
my-project/
├── plugness.yaml              # Project：项目全局配置（必需，仅一个）
├── .plugness/
│   ├── blueprints/            # Blueprint：Agent 角色定义
│   ├── briefs/                # Brief：任务模板
│   ├── policies/              # Policy：工具调用判定规则
│   ├── shields/               # Shield：输入与输出检查
│   ├── checks/                # Check：完成条件检查
│   ├── connectors/            # Connector：内部服务连接
│   ├── egress/                # Egress：外部网络白名单
│   ├── knowledge/             # Knowledge：检索索引数据源
│   ├── caches/                # Cache：结果复用规则
│   ├── budgets/               # Budget：费用上限与单价表
│   ├── routes/                # Routes：请求分类与 Agent 间消息路由
│   ├── operations/            # Operations：任务分配与扩缩容参数
│   ├── watch/                 # Watch：告警与指标导出
│   ├── live/                  # Live Config 存储目录（由 Plugness 写入，不入 git）
│   └── state/                 # 快照、会话、Workcell（由 Plugness 写入）
└── plugness_ext/              # Extension 代码（可选）
```

加载器只读取上述 **13 个按类型划分的目录**中的 `.yaml` 文件。若在这些目录内再建子目录，会直接报错（PLG-1007）。文件名可自由命名，资源的正式名称由文件内的 `metadata.name` 决定。

以下情况需要在 `plugness.yaml` 的 `spec.include` 中显式声明待加载的文件：

- Extension 声明文件（`kind: Extension`），因为它没有专属类型目录。
- 放在类型目录之外的配置（例如按团队划分的目录）。`include` 可填文件路径或目录路径；填目录时会读取该目录直接下层的全部 `.yaml` 文件。

```yaml
spec:
  include:
    - .plugness/extensions/refund-limit.yaml   # 单个文件
    - teams/payments/agents                    # 单个目录（直接下层的全部 .yaml）
```

> **注意。** 放在类型目录之外（如 `.plugness/routes.yaml`、`.plugness/misc/`）的文件，如果未通过 `include` 引入，将**不会被读取**。若有其他资源引用了其中的名称，会触发 PLG-4001（引用目标不存在）；但像 Routes、Watch 这类不被其他资源引用的配置，就会悄无声息地被忽略。调整文件位置后，请务必用 `plugness read list` 确认资源已实际加载。

所有资源都采用统一的文件头结构：

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint            # 资源类型
metadata: {name: reviewer} # 资源名称（同类型内唯一）
spec: {...}                # 各类型专属主体
```

## 1.3 创建第一个项目

### 使用 preset 起步

```powershell
plugness --root my-project init --preset readonly
```

内置七种 preset：`starter`、`readonly`、`code-worker`、`reviewer`、`net-closed`、`shield-basic`、`multi-agent`。各自含义见 [Presets](../presets.md)。生成的文件只是起点，请打开阅读并按需修改。

### 手动编写

最小可运行配置只需一个 Project 和一个 Blueprint。

```yaml
# plugness.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: hello}
spec:
  domains:
    - id: main
  classes:
    standard: {model: claude-sonnet-5-5, max_turns: 10}
```

```yaml
# .plugness/blueprints/reader.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reader}
spec:
  purpose: 读取代码仓库并总结其结构。
  instructions: Read the repository and summarize its structure. Do not modify files.
  domains: [main]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  policy: [read-only]
  shield: [basic]
```

```yaml
# .plugness/policies/read-only.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: read-only}
spec:
  rules:
    - {id: read, tool: Read, decide: allow}
```

```yaml
# .plugness/shields/basic.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: basic}
spec: {}
```

这份配置中有几点需要注意：

- `Project.spec.domains` 与 `classes` 为必填项。每个 Agent 都必须归属至少一个 Domain，且只能通过 Class 指定模型。
- 如果 Blueprint 省略了 `shield`，默认值为 `[shield-basic]`。该名称仅在使用 `shield-basic` pack 时才存在。若不使用该 pack，必须自行创建 Shield 并显式声明，否则会报 PLG-4001。
- `tools` 中填写宿主内置工具名称，不同宿主的可用列表不同（Claude Code：`Read`、`Write`、`Edit`、`MultiEdit`、`Grep`、`Glob`、`Bash`、`WebFetch`、`NotebookEdit`；Codex：`Read`、`apply_patch`、`PowerShell`、`cmd`）。`validate` 按所有宿主的并集校验，`plan` 与 `apply` 则按选定宿主的列表再次校验。如需同时兼容两种宿主，只应使用公共工具（如 `Read`）或 Connector 工具。
- 未出现在 Policy 规则中的工具调用一律拒绝（默认拒绝）。即使工具列在 `tools` 中，没有对应的允许规则也无法调用。

## 1.4 从校验到运行

```text
validate ─→ plan ─→ doctor --probe ─→ apply ─→ run
配置校验     要求级别   宿主实测           宿主配置    启动会话
```

| 阶段 | 命令 | 检查内容 | 不检查的内容 |
|---|---|---|---|
| 校验 | `plugness validate` | Schema、引用、冲突、上限校验；通过则输出快照 ID | 宿主是否真正执行了控制 |
| 规划 | `plugness plan --host codex` | Blueprint 要求的执行级别（Required）与宿主契约能达到的级别（Achievable） | 实测结果 |
| 实测 | `plugness doctor --host codex --probe --require L3` | 当前宿主版本与配置下拦截是否真正生效 | 其他宿主或版本 |
| 应用 | `plugness apply --host codex` | 生成并托管宿主配置文件 | — |
| 运行 | `plugness run reader --brief tasks/summary.yaml --host codex` | 启动会话 | — |

`validate` 的输出有两种情况：

```text
Snapshot sha256:c5b8c31ef0abaf2f7207745fd456a61f6a92fc170a0dab8590201e3ca7cc46d9
```

```text
Configuration validation failed
.plugness/blueprints/reviewer.yaml:13:3  error  PLG-6001
Blueprint "reviewer" has fence.fs read_only but lists write tool "apply_patch"
hint: remove "apply_patch" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

错误信息会同时给出文件、行号、列号、错误码、原因与修复提示。可通过 `plugness explain PLG-6001` 查看该错误码的详细原因与解决办法；常见错误码汇总在 [附录](09-appendix.md#常见错误码)。

> **警告不会阻止快照生成。** 即使存在警告（如 PLG-6014 写入工具缺少状态查询、PLG-6021 扩展代码未锁定哈希），快照依然会生成。但警告通常意味着运行期隐患，建议逐一修复。

> **无诊断信息的失败。** 在当前构建版本中，如果 Extension 的 `code_sha256` 与实际代码不匹配，只会输出 `Configuration validation failed` 而不打印诊断列表。遇到无错误明细的失败时，应优先检查扩展哈希（见 [4.6](04-connect-outside.md#46-extension)）。

> **声明不等于执行。** `validate` 通过并不代表宿主就会实际阻止写入。真正的拦截能力由 `doctor --probe` 实测确认；如果实测级别低于 Blueprint 要求，会话将拒绝启动（见 [第 3 章](03-boundaries.md#31-执行级别-l0l3)）。

## 1.5 配置合并

单个 Agent 最终生效的配置来自多层叠加，合并顺序固定：

```text
Plugness 默认值 → pack (use:) → plugness.yaml → Blueprint → 运行参数 (--set)
```

- 后层的值覆盖前层的值。
- 但若某项值超过了 `Project.spec.limits`（组织/项目级上限），系统不会静默截断，而是直接报**配置错误**（PLG-5101）。
- 凡设有上限的字段，若在 Blueprint 中省略，同样会报错（PLG-5102），以防止利用“不写即取默认值”绕过上限。
- 不会读取用户全局配置（`~/.claude`、`~/.codex`）。同一份代码仓库，无论由谁执行，得到的配置都完全一致。
- 无法自动消解的冲突（例如对同一目标同时要求只读与必写）不会按文件顺序覆盖，而是直接报错（PLG-5003、PLG-6001）。

可通过 `provenance` 追查任意配置值的来源：

```powershell
plugness read provenance --key "Blueprint/reader:spec.fence.fs"
```

```text
{
  "status": "ok",
  "result": {"entries": [{"kind": "Blueprint", "name": "reader", "key_path": "spec.fence.fs",
    "origin": {"layer": "blueprint", "source": ".plugness/blueprints/reader.yaml", "line": 10, "column": 11}}]},
  "runtime_application": "not_checked",
  "snapshot_id": "sha256:b363ae61…"
}
```

键名格式为 `<Kind>/<名称>:spec.<键路径>`，与 Live Config 保持一致。返回中的 `runtime_application: not_checked` 表示“这是声明值，尚未核验宿主是否实际应用”。

## 1.6 快照

通过 `validate` 校验的配置会固化为一份**不可变快照**。快照 ID 根据源文件、被引用文件、Schema 版本以及解析器版本的内容共同计算哈希得到。

- 会话启动时会绑定到唯一一份快照。运行期间修改 YAML 文件不会影响已在运行的会话。
- 如果在 `apply` 之后修改了 YAML 但未重新 `apply`，新会话会因 PLG-9003（配置在快照生成后发生变更）而被拒绝启动。
- 允许在会话期间调整的配置项，只能通过 Live Config 修改（见 [第 7 章](07-intervene-live.md)）。

## 1.7 Reader：查询配置的通道

**Reader** 是从已校验快照中结构化查询配置的只读接口。人通过 CLI 调用，Agent 则通过系统自动提供的 `plugness_read` 工具调用。相比直接 grep YAML 文件，使用 Reader 的原因在于：

- 文本搜索无法判断某个值归属哪个角色或条件，也看不到合并后的最终生效值。
- Reader 与 Plugness 实际运行时使用**同一套解析器**，查询结果与运行配置不会脱节。
- 查询配置时不会执行任何工具，也不会拉取远程数据。

| 操作 | 回答的问题 | 示例 |
|---|---|---|
| `role` | 这个角色是什么，关联了哪些资源？ | `plugness read role --role reviewer` |
| `effective_config` | 合并完成后的最终配置是什么？ | `plugness read effective_config --role reviewer` |
| `provenance` | 这个值来自哪个文件、哪一层？ | `plugness read provenance --key "Blueprint/reviewer:spec.tools"` |
| `run_config` | 某次运行绑定的快照、Fingerprint 与已生效的 Live revision 是什么？ | `plugness read run_config --snapshot sha256:…` |
| `diagnostics` | 当前配置存在哪些错误与警告？ | `plugness read diagnostics` |
| `list` | 实际加载了哪些资源？ | `plugness read list --kind Blueprint` |

所有响应采用统一信封结构：`status`、`cause`、`result`、`complete`（列表是否截断）、`cursor`（下一页游标）、`snapshot_id`、`runtime_application`。

Reader 无法回答时会明确区分原因：`absent`（不存在，PLG-9053）、`config_error`（配置错误，PLG-9054）、`access_denied`（无权限，PLG-9055）、`reader_failure`（内部故障，PLG-9056）。绝不会将失败伪装成空结果，避免把空列表误认为“无限制”。

> **注意。** Reader 展示的是声明配置。“YAML 里写了 `read_only`”与“宿主实际拦截了写入”是两回事。真实生效状态需结合 `doctor` 实测结果与运行记录（`run_config`、Action Trail）确认。

## 1.8 本章命令速查

```text
plugness init --preset NAME             生成项目初始文件
plugness validate                       校验配置并输出快照 ID
plugness plan --host claude|codex       检查要求级别与宿主可达级别
plugness doctor --host H --probe --require L3   实测宿主拦截能力
plugness apply --host claude|codex      应用宿主配置
plugness run BLUEPRINT --brief FILE --host H    启动会话
plugness read OPERATION [--role R] [--snapshot ID]   查询配置
plugness explain PLG-nnnn               查看错误码说明
```
