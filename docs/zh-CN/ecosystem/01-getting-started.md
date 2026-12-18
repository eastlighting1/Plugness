# 1. 快速开始

> 语言: [English](../../en/ecosystem/01-getting-started.md) | [한국어](../../user/ecosystem/01-getting-started.md) | **简体中文**

本章带你完整走通从创建新项目、校验配置到运行第一个 Agent 的全流程，同时掌握后续章节反复用到的文件布局、配置合并、快照与 Reader 概念。

## 1.1 准备工作

运行 Plugness 需要 **Plugness CLI** 以及实际驱动 Agent 的**宿主 CLI**（`claude` 或 `codex`）。

在安装了 Python 3.11+ 或 Node.js 20+ 的 Windows x64 环境中，一条命令即可同时安装核心引擎与 YAML、本体（Ontology）前端：

```sh
# Python (uv)
uv add plugness

# Node.js (npm)
npm i plugness
```

若以项目本地方式安装，请将下文所有命令中的 `plugness` 替换为 `uv run plugness` 或 `npx plugness`。如需从代码中直接调用，可使用同一包提供的 Node.js 或 Python API；两者与 CLI 共用同一个 Rust 内核，判定结果完全一致。

在 Windows 上，凡是以 `'["a"]'` 这类 JSON 作为参数的命令，请使用 PowerShell 7.3 及以上；Windows PowerShell 5.1 会去掉内部引号。

## 1.2 项目文件布局

Plugness 项目由根目录的 `plugness.yaml` 以及 `.plugness/` 下的各类资源目录组成。

```text
my-project/
├── plugness.yaml              # 项目全局配置（必需，仅一个）
├── .plugness/
│   ├── blueprints/            # Blueprint：Agent 角色定义
│   ├── briefs/                # Brief：任务输入模板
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
│   ├── live/                  # Live Config 存储目录（自动生成，不入 Git）
│   └── state/                 # 快照、会话、Workcell（自动生成，不入 Git）
└── plugness_ext/              # Extension 代码（可选）
```

初次看到这个目录结构可能会觉得文件夹较多，其实只需记住四条规则：

- **无需手动建齐所有目录。** 运行 `plugness init` 会自动生成所选预设所需的目录；从零搭建时也只需创建实际用到的资源目录。
- **目录名固定，文件名自由。** 加载器只读取上述 13 个按类型划分目录直接下层的 `.yaml` 文件；目录名不可修改，在其内部再建子目录会报 `PLG-1007` 错误。文件名则可自由命名，资源的正式名称由文件内的 `metadata.name` 决定。
- **区分纳入 Git 与排除的目录。** `plugness.yaml` 与 `.plugness/` 下 13 个配置目录纳入 Git 版本管理；`.plugness/live/` 与 `.plugness/state/` 由 Plugness 运行时自动维护，请加入 `.gitignore` 且勿手动修改。
- **类型目录之外的文件需显式引入。** 没有专属目录的 Extension 声明文件，或按团队另行归类的目录，必须在 `plugness.yaml` 的 `spec.include` 中列出路径才会被读取。

```yaml
spec:
  include:
    - .plugness/extensions/refund-limit.yaml   # 引入单个文件
    - teams/payments/agents                    # 引入该目录直接下层的全部 .yaml
```

> **注意。** 放在类型目录之外的文件若未列入 `spec.include` 将不会被读取。被其他资源引用时会触发 `PLG-4001` 错误，但未被显式引用的 Routes 或 Watch 会无声忽略。移动文件位置后，请用 `plugness read list` 确认实际加载的资源。

所有资源文件共用相同的四个顶层字段：

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint            # 资源类型
metadata: {name: reviewer} # 资源名称（同类型内唯一）
spec: {...}                # 各类型专属主体
```

## 1.3 创建第一个项目

### 使用 preset 起步

最快的方式是基于内置预设生成项目骨架：

```sh
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
```

可根据目标从七种预设中选择：

- 只读与审查场景
  - `starter`：最轻量的默认只读配置
  - `readonly`：显式配置写入拦截 Policy 的只读配置
  - `reviewer`：包含结构化审查 Brief 与完成检查（Check）的审查者配置
- 修改、隔离与协作场景
  - `code-worker`：在 Workcell 内修改代码的工作者配置
  - `net-closed`：完全阻断外部网络的隔离配置
  - `shield-basic`：开启输入输出敏感信息检查（Shield）的基础配置
  - `multi-agent`：包含多角色与任务委派的团队配置

生成的文件只是起点，请打开阅读并按项目需要调整（如为 Codex 切换 Shell 工具等细节见 [Presets](../presets.md)）。

### 手动编写

不使用预设时，最小可运行配置只需四个文件：Project、Blueprint、Policy 与 Shield。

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

这份最小配置包含四条关键规则：

- **Domain 与 Class 为必填项。** 每个 Agent 必须归属至少一个 Domain，模型只能通过 `classes` 中定义的 Class 选用。
- **不使用 pack 时须显式声明 Shield。** Blueprint 省略 `shield` 时默认引用 `shield-basic`，该名称仅在引入 `shield-basic` pack 时存在；不使用 pack 时请像上面一样创建并指定空 Shield 以避免 `PLG-4001` 错误。
- **缺少允许规则无法调用工具。** 即使工具列在 `tools` 中，若未命中 Policy 的 `decide: allow` 规则，调用仍会被默认拒绝。
- **按宿主兼容性选择工具名。** `Read`、`Write`、`Edit`、`apply_patch`、`Grep`、`Glob`、`WebFetch` 及 Connector 工具在 Claude Code 与 Codex 上均可使用；Shell 工具则因宿主而异（Claude Code 为 `Bash`，Codex 为 `PowerShell` 与 `cmd`）。

## 1.4 从校验到运行

写完配置后，需按顺序经过五个阶段才能启动实际 Agent 会话。

```mermaid
flowchart LR
    V["1. validate (配置校验)"] --> P["2. plan (宿主规划)"]
    P --> D["3. doctor --probe (宿主实测)"]
    D --> A["4. apply (应用配置)"]
    A --> R["5. run (启动会话)"]
```

### 1. 校验配置（`validate`）

```sh
plugness validate
```

检查 Schema、资源引用、策略冲突与组织上限，通过后输出不可变快照 ID。此步骤仅检验配置一致性，不证明宿主能实际执行拦截。

通过时输出快照 ID，失败时给出精确文件位置、错误码与修复提示：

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

可用 `plugness explain PLG-6001` 直接查询错误原因，完整错误码段见 [错误码说明](../errors.md)。存在警告（如 `PLG-6014`、`PLG-6021`）时仍会生成快照，但建议尽早修复以免留下运维隐患。

### 2. 查看宿主规划（`plan`）

```sh
plugness plan --host codex
```

对比每个 Blueprint 要求的执行级别与选定宿主的能力契约，并预览下一阶段 `apply` 将写入的文件清单（尚未对宿主做实测）。

```text
reviewer
  fence   required L3    achievable L3 (container)  ok
  egress  required L1    achievable L3 (container)  ok
  policy  required none  achievable L2 (decided by Plugness)  ok

Files that apply writes:
  create     .plugness/generated/bin/codex.exe
  create     .plugness/generated/bin/codex.launcher.json
  create     .plugness/generated/codex/config.toml
  create     AGENTS.md
Result: OK. Measure this host with: plugness doctor --host codex --probe
```

若有 Blueprint 达不到要求级别，`plan` 以退出码 4 与 `PLG-7001` 错误终止。

### 3. 实测宿主（`doctor --probe`）

```sh
plugness doctor --host codex --probe --require L3
```

实测当前已安装的宿主版本与配置下拦截是否真正生效。测量结果与可执行文件、host manifest 及配置指纹绑定，不可跨宿主或跨版本复用；实测级别低于要求时会话拒绝启动。

### 4. 应用宿主配置（`apply`）

```sh
plugness apply --host codex
```

列出待变更文件并在确认后写入。加 `--dry-run` 可仅预览，加 `--yes` 可免确认；在非交互环境中不带 `--yes` 运行不会写入文件并以退出码 2 退出。后续手动改动可用 `plugness drift --host codex` 检测。

### 5. 启动会话（`run`）

```sh
plugness run reader --brief tasks/summary.yaml --host codex
```

基于已校验快照与 Brief 输入启动 Agent 会话。任务结束后是否最终采纳产出，由 Output Check 与验收流程决定。

### 选择宿主

省略 `--host` 时，Plugness 根据 Blueprint 所用 Class 的模型厂商自动选择宿主：Claude 模型选 Claude Code，GPT 模型选 Codex；委派子任务与 `serve` 守护进程遵循同一规则。

npm 包会将可执行文件存放在用户缓存目录（Windows 为 `%LOCALAPPDATA%\plugness\runtime`，其他系统为 `~/.cache/plugness/runtime`）。`apply` 生成的配置指向该目录，使用期间请勿删除；如误删请重新执行 `apply`。

### 在 Codex 上运行

使用 Codex 前需先执行 `codex login` 登录 ChatGPT 账户，不支持 API 密钥登录。

在 Codex 会话中，所有工具均由 Plugness 判定并直接执行。文件工具使用项目相对路径，调用 `apply_patch` 时须把上一次 `Read` 返回的哈希作为 `expected_sha256` 传入以防并发覆盖。Shell 工具为 `PowerShell` 与 `cmd`，在 Codex 的操作系统沙箱内运行。

当 Blueprint 对 `fence` 或 `egress` 要求高于 L1 时，Codex 会在 Linux 容器中运行。请构建包含 Codex CLI 的镜像并通过 `PLUGNESS_CODEX_IMAGE` 指定；镜像条件与下方 [用容器实现 L3 隔离](#用容器实现-l3-隔离) 相同，仅需将 `PATH` 中的 `claude` 换为 `codex`。如需经由本机网关访问，可将 `PLUGNESS_CODEX_UPSTREAM` 设为回环地址（如 `http://127.0.0.1:8080`）。

### 在 Claude Code 上运行

支持 Claude Code 2.1.186 及以上版本。Plugness 不会读取本地已保存的 Claude 登录状态，运行前请通过以下任一环境变量提供凭据：

- API 密钥：`ANTHROPIC_API_KEY`
- 订阅令牌（`claude setup-token`）：`CLAUDE_CODE_OAUTH_TOKEN`
- 内部网关：`ANTHROPIC_AUTH_TOKEN` 与 `ANTHROPIC_BASE_URL`（仅允许 HTTPS 或回环地址）

每次启动会话前，Plugness 都会先让已安装的 Claude 连接本地测试端点完成预检。该预检不消耗 API 费用，会对 Blueprint 中的所有工具尝试受禁调用，只有全部被无副作用地拒绝后才开启会话，且不会加载用户或项目的本地 Claude 配置。

在 Claude Code 上运行的关键行为如下：

- **工具与模型**：`apply_patch` 与 Connector 工具由 Plugness 内核直接提供，因此只需切换 Class 模型即可让同一份 Blueprint 兼容 Codex 与 Claude。Claude Code 2.1.186 不含 `MultiEdit`，列出该工具的 Blueprint 无法启动。
- **审批与动态切换**：命中 `ask` 的调用不论工具类型都会等待 `plugness approve`。`change-class` 切换模型或 `effort` 后从下一轮生效。
- **Bash 与 WebFetch**：`Bash` 仅允许在容器内运行，无容器时报 `PLG-9017` 拒绝；`WebFetch` 由 Plugness 按 Egress 白名单直接执行。
- **执行级别与机密**：无容器时 `fence` 与 `egress` 为 L1，容器内为 L3，`policy` 均为 L2。Blueprint 声明的 `secrets` 若在环境变量中缺失，启动前即以 `secret_missing` 终止；npm 包中使用 Output Check `commands` 须将 `PLUGNESS_CHECK_EXECUTABLES` 设为 `check-executables.lock` 的绝对路径。

#### 用容器实现 L3 隔离

当 Blueprint 对 `fence` 或 `egress` 要求高于 L1、开启外部网络，或在容器内隔离运行 `Bash` 时，需要 Docker 与 Linux 镜像。

```dockerfile
FROM node:22-slim
RUN npm install --global @anthropic-ai/claude-code@2.1.186
```

```powershell
docker build -t plugness-claude .
$env:PLUGNESS_CLAUDE_IMAGE = docker image inspect --format '{{.Id}}' plugness-claude
plugness run scout-a --brief task.yaml --host claude
```

镜像内的 Claude Code 版本必须与宿主机 `claude --version` 一致，`PATH` 中需包含 `node`、`sh` 与 `claude`（以及 `Bash` 所需的 `git`、`python` 等工具）。`PLUGNESS_CLAUDE_IMAGE` 仅接受 `sha256:<64位>` 精确摘要，Plugness 不会自动拉取远程镜像。

容器默认无网络且根文件系统只读，内部仅可见挂载在 `/work` 的 Workcell 与会话状态目录；真实的 Claude 凭据与 Connector 机密不会进入容器。

启动前会在容器内实测受禁写入与外连，运行 `plugness doctor --host claude --probe` 可查看各 Blueprint 的实测级别：

```text
host claude 2.1.186 (supported version)
  main
    egress  measured L3 (container)   required L1     ok
    fence   measured L3 (container)   required none   ok
    policy  measured L2 (decided by Plugness)   required none   ok
  config  sha256:69df0fac3f3dbaae7601e83a641253f565c8bc44b5faf7827365714ea80cc4a7
frontends ok
trail last_write_succeeded
```

容器运维需留意三项限制。第一，以 `;`、`&&`、`||`、`|` 串联的命令会逐条判定，但包含重定向（`>`）、变量（`$`）或通配符（`*`）的命令无法解析会被拒绝，复杂逻辑请写入 Workcell 脚本文件执行。第二，Windows Docker Desktop 无法共享超过 11 层的目录挂载，请保持项目路径层级简洁。第三，Git worktree 模式的 Workcell 仓库元数据位于容器外，容器内无法直接运行 `git` 命令。

## 1.5 配置合并

单个 Agent 最终生效的配置按固定五层顺序合并，并最终接受组织上限（`Project.spec.limits`）校验。

```mermaid
flowchart LR
    D["Plugness 默认值"] --> PK["pack (use:)"]
    PK --> PJ["plugness.yaml"]
    PJ --> BP["Blueprint"]
    BP --> AR["运行参数 (--set)"]
    AR --> LM{"Project.spec.limits 校验"}
    LM -->|"在上限内"| OK["固化快照"]
    LM -->|"超出或省略"| ERR["PLG-5101 / PLG-5102"]
```

后层覆盖前层，但超过 `Project.spec.limits` 上限的值不会被静默截断，而是报 `PLG-5101` 错误拒绝。凡设有上限的字段在 Blueprint 中省略同样报 `PLG-5102` 错误，防止借默认值绕过上限。

系统从不读取用户全局配置（`~/.claude`、`~/.codex`），保证同一仓库在任何成员电脑上得到一致配置。只读与必写等不可调和的冲突不会按文件顺序覆盖，而是以 `PLG-5003` 或 `PLG-6001` 错误中断。

需要追查某个配置值的来源文件与层级时，使用 `provenance`：

```sh
plugness read provenance --key "Blueprint/reader:spec.fence.fs"
```

```json
{
  "status": "ok",
  "result": {"entries": [{"kind": "Blueprint", "name": "reader", "key_path": "spec.fence.fs",
    "origin": {"layer": "blueprint", "source": ".plugness/blueprints/reader.yaml", "line": 10, "column": 11}}]},
  "runtime_application": "not_checked",
  "snapshot_id": "sha256:b363ae61…"
}
```

## 1.6 快照

通过 `validate` 的配置会固化为不可变快照。快照 ID 由源文件、引用文件、Schema 版本与解析器版本共同计算 SHA-256 得到。

每个会话在启动时绑定一份快照，运行中编辑 YAML 不会影响进行中的会话；但如果在 `apply` 后修改了 YAML 却未重新 `apply`，新会话会因 `PLG-9003` 错误被拒绝启动。运行期间的动态调整请使用 [第 7 章 运行时干预](07-intervene-live.md) 的 Live Config。

## 1.7 Reader：查询配置的通道

Reader 是基于已校验快照结构化查询最终配置的只读功能。人通过 `plugness read` 调用，Agent 通过自动挂载的 `plugness_read` 工具调用。

直接 grep YAML 难以得知合并后的最终值与来源，而 Reader 使用与运行时完全一致的解析器作答，查询结果与实际运行不会脱节。六种常用查询命令如下：

```sh
# 1. 查看角色定义及其关联资源
plugness read role --role reviewer

# 2. 查看合并后的最终生效配置
plugness read effective_config --role reviewer

# 3. 追查特定配置项的来源文件与行号
plugness read provenance --key "Blueprint/reviewer:spec.tools"

# 4. 查看特定快照绑定的运行配置与生效的 Live revision
plugness read run_config --snapshot sha256:...

# 5. 查看当前配置的错误与警告列表
plugness read diagnostics

# 6. 确认实际加载的资源列表
plugness read list --kind Blueprint
```

所有 Reader 响应均使用统一 JSON 格式返回。目标不存在、无权限或内部故障时不会返回空列表，而是明确返回 `PLG-9053` 至 `PLG-9056` 错误码，避免将空列表误判为“无限制”。

> **注意。** Reader 展示的是“声明配置”，不代表宿主已实际执行拦截。真实执行状态请通过 `doctor --probe` 与 Action Trail 确认。

## 1.8 本章命令速查

```sh
plugness init --frontend yaml --preset NAME      # 生成项目初始文件
plugness validate                                # 校验配置并输出快照 ID
plugness plan --host claude|codex                # 检查要求级别与宿主可达级别
plugness doctor --host H --probe --require L3    # 实测宿主拦截能力
plugness apply --host claude|codex               # 应用宿主配置 (--dry-run, --yes)
plugness drift --host claude|codex               # 查找应用后被手动修改的文件
plugness run BLUEPRINT --brief FILE [--host H]   # 启动会话
plugness run --resume SESSION                    # 继续中断的会话
plugness approve --list                          # 查看等待人工审批的调用
plugness read OPERATION [--role R]               # 按快照查询配置
plugness explain PLG-nnnn                        # 查询错误码说明
```

---

**下一章：** [第 2 章 定义 Agent](02-define-agents.md) 详细介绍 Blueprint、Brief、Class、Workcell、Tool Port 与 Agent Handle。
