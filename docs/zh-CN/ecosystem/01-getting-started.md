# 1. 快速开始

> 语言: [English](../../en/ecosystem/01-getting-started.md) | [한국어](../../user/ecosystem/01-getting-started.md) | **简体中文**

本章介绍如何创建项目、校验配置并启动第一个 Agent，同时涵盖后续章节都会用到的基础概念（文件布局、配置合并、快照、Reader）。

## 1.1 准备工作

运行 Plugness 需要同一份发布 bundle 中的四个文件，以及实际运行 Agent 的宿主 CLI。bundle 提供所有命令的统一入口 `plugness` 可执行文件、解析 YAML 与 ontology 配置的 `plugness-frontend-yaml` 和 `plugness-frontend-onto`、锁定 frontend 二进制文件 SHA-256 哈希的 `frontends.lock`，以及描述目标宿主（Claude Code、Codex）能力契约的 host manifest。此外还需安装实际运行 Agent 的宿主 CLI（`claude` 或 `codex`）。bundle 的构建方法见 [YAML 指南](../yaml.md#准备工作)。

如需以库形式调用，可使用 Node 包 `plugness` 或 Python 包 `plugness`（`bindings/python`）。CLI 与库共用同一内核，因此判定结果完全一致。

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

加载器只读取上述 **13 个按类型划分的目录**中的 `.yaml` 文件。若在这些目录内再建子目录，会直接报错（`PLG-1007`）。文件名可自由命名，资源的正式名称由文件内的 `metadata.name` 决定。

对于没有专属类型目录的 Extension 声明文件（`kind: Extension`），以及放在类型目录之外的配置（例如按团队划分的目录），需要在 `plugness.yaml` 的 `spec.include` 中显式声明。`include` 支持填文件路径或目录路径；填目录时会读取该目录直接下层的全部 `.yaml` 文件。

```yaml
spec:
  include:
    - .plugness/extensions/refund-limit.yaml   # 单个文件
    - teams/payments/agents                    # 单个目录（直接下层的全部 .yaml）
```

> **注意。** 放在类型目录之外（如 `.plugness/routes.yaml`、`.plugness/misc/`）的文件，如果未通过 `include` 引入，将**不会被读取**。若有其他资源引用了其中的名称，会触发 `PLG-4001`（引用目标不存在）；但像 Routes、Watch 这类不被其他资源引用的配置，就会悄无声息地被忽略。调整文件位置后，请务必用 `plugness read list` 确认资源已实际加载。

所有资源都采用统一的文件头结构：

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint            # 资源类型
metadata: {name: reviewer} # 资源名称（同类型内唯一）
spec: {...}                # 各类型专属主体
```

## 1.3 创建第一个项目

### 使用 preset 起步

```sh
plugness --root my-project init --preset readonly
```

内置七种 preset：`starter`、`readonly`、`code-worker`、`reviewer`、`net-closed`、`shield-basic`、`multi-agent`，各自含义见 [Presets](../presets.md)。生成的文件只是起点，请打开阅读并按需修改。

### 手动编写

最小可运行配置只需一个 Project 和一个 Blueprint，再搭配最简 Policy 与 Shield。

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

这份最小配置包含四条基本规则。首先，`Project.spec.domains` 与 `classes` 为必填项，每个 Agent 都必须归属至少一个 Domain，且只能通过 Class 指定模型。其次，如果 Blueprint 省略了 `shield`，默认值为 `[shield-basic]`，但该名称仅在使用 `shield-basic` pack 时才存在；若不使用该 pack，必须自行创建 Shield 并显式声明，否则会报 `PLG-4001`。

第三，`tools` 中填写宿主内置工具名称，不同宿主的可用列表有所区别（Claude Code：`Read`、`Write`、`Edit`、`MultiEdit`、`Grep`、`Glob`、`Bash`、`WebFetch`、`NotebookEdit`；Codex：`Read`、`Write`、`Edit`、`apply_patch`、`Grep`、`Glob`、`PowerShell`、`cmd`、`WebFetch`）。`validate` 按所有宿主的并集校验，`plan` 与 `apply` 则按选定宿主的列表再次校验。如需同时用于两种宿主，请使用公共工具（`Read`、`Write`、`Edit`、`apply_patch`、`Grep`、`Glob`、`WebFetch`）和 Connector 工具。即使工具同名，输入字段也不同：文件路径在 Claude 中是 `file_path`，在 Codex 中是 `path`，而 `apply_patch` 在两边都是 `path`。最后，未出现在 Policy 规则中的工具调用一律默认拒绝，即使工具列在 `tools` 中，没有对应的允许规则也无法调用。

## 1.4 从校验到运行

从写完配置到启动会话需要经过校验、规划、实测、应用、运行五个阶段。

```mermaid
flowchart LR
    V["validate (配置校验)"] --> P["plan (要求与可达级别)"]
    P --> D["doctor --probe (宿主实测)"]
    D --> A["apply (应用宿主配置)"]
    A --> R["run (启动会话)"]
```

| 阶段 | 命令 | 检查内容 | 不检查的内容 |
|---|---|---|---|
| 校验 | `plugness validate` | Schema、引用、冲突、上限校验；通过则输出快照 ID | 宿主是否真正执行了控制 |
| 规划 | `plugness plan --host codex` | Blueprint 要求的执行级别（Required）与宿主契约能达到的级别（Achievable） | 实测结果 |
| 实测 | `plugness doctor --host codex --probe --require L3` | 当前宿主版本与配置下拦截是否真正生效 | 其他宿主或版本 |
| 应用 | `plugness apply --host codex` | 显示将要变更的文件，确认后写入（`--dry-run` 仅预览，`--yes` 免确认） | 后续手动修改 |
| 运行 | `plugness run reader --brief tasks/summary.yaml --host codex` | 基于已应用快照启动会话 | 事后结果验收 |

`plan` 会逐个 Blueprint 比较要求级别与可达级别，并显示 `apply` 将要写入的文件。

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

如果有 Blueprint 达不到要求级别，命令会以退出码 4 和 `PLG-7001` 结束。再次运行 `apply` 时只写入有变化的文件；写入后被手动修改的文件可用 `plugness drift --host codex` 找出。在非终端环境中不带 `--yes` 运行 `apply` 时，不会写入任何内容，并以退出码 2 结束。

`validate` 的输出分为通过（输出快照 ID）与失败（输出诊断详情）两种情况：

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

> **警告不会阻止快照生成。** 即使存在警告（如 `PLG-6014` 写入工具缺少状态查询、`PLG-6021` 扩展代码未锁定哈希），快照依然会生成。但警告通常意味着运行期隐患，建议逐一修复。

> **不会被读取的文件。** YAML 文件必须位于类型目录（`.plugness/blueprints/` 等）中，或列在 `spec.include` 中，才会被读取。放在其他位置的文件会被忽略，且不显示警告。

> **声明不等于执行。** `validate` 通过并不代表宿主就会实际阻止写入。真正的拦截能力由 `doctor --probe` 实测确认；如果实测级别低于 Blueprint 要求，会话将拒绝启动（见 [第 3 章](03-boundaries.md#31-执行级别-l0l3)）。

### 选择宿主

省略 `--host` 时，宿主由 Blueprint 的 Class 所指模型的厂商决定：Claude 模型使用 Claude Code，GPT 模型使用 Codex。委派的任务和 `serve` 启动的会话也采用同一规则。指定 `--host` 后，使用同一厂商模型的下级 Agent 也会在该宿主上运行。

npm 包会把可执行文件放在每个用户的缓存目录中（Windows 为 `%LOCALAPPDATA%\plugness\runtime`，其他系统为 `~/.cache/plugness/runtime`）。`apply` 写入的配置指向这些文件，因此使用期间不要删除；如果已经删除，请重新运行 `apply`。

### 在 Codex 上运行

`plugness run BLUEPRINT --brief FILE --host codex` 会启动已安装的 Codex CLI。请先用 `codex login` 登录 ChatGPT 账户，不支持 API 密钥登录。所有工具都在 Codex 之外由 Plugness 判定并直接执行。

文件工具接受相对于项目的路径。使用 `apply_patch` 时，把刚才 `Read` 返回的 `sha256` 填入 `expected_sha256`；如果文件在此期间发生变化，调用会被拒绝。Shell 工具为 `PowerShell` 和 `cmd`，在 Codex 的操作系统沙箱中运行（Windows PowerShell 5.1 没有 `&&`）。

如果 Blueprint 对 `fence` 或 `egress` 要求高于 L1 的级别，Codex 会在 Linux 容器中运行。请构建包含 Codex CLI 的镜像，并用 `PLUGNESS_CODEX_IMAGE` 指定；镜像条件与 [Claude 用镜像](#用容器实现-l3-隔离)相同，只是 `PATH` 中需要有 `codex` 而不是 `claude`。如需经过同一台机器上的网关，请将 `PLUGNESS_CODEX_UPSTREAM` 设为回环地址（例如 `http://127.0.0.1:8080`），为防止账户令牌外泄，不接受其他地址。

### 在 Claude Code 上运行

`plugness run BLUEPRINT --brief FILE --host claude` 会启动 Claude Code 2.1.186 或更高版本。由于 Plugness 不读取已保存的 Claude 登录信息，运行前需在环境变量中设置一项凭据：使用 API 密钥时设置 `ANTHROPIC_API_KEY`，使用 `claude setup-token` 生成的订阅令牌时设置 `CLAUDE_CODE_OAUTH_TOKEN`，经由网关访问时则同时设置 `ANTHROPIC_AUTH_TOKEN` 与 `ANTHROPIC_BASE_URL`（仅限 HTTPS 或回环地址）。

每次运行前，Plugness 会让已安装的 Claude 连接本地的脚本化端点进行一次检查。该检查不使用模型，也不使用账户，它会用 Blueprint 中的每个工具尝试被禁止的调用，只有全部被拒绝且没有产生效果时才启动会话。不会加载用户、项目或本地的 Claude 设置。

运行时的关键行为如下：

- Class 的 `model` 可以是 `haiku`、`sonnet`、`opus` 或完整的模型 ID，别名会固定为已安装的 Claude 所报告的 ID。如果 Claude 报告某个模型没有 effort 设置（例如 Haiku 4.5），则不会发送 Class 的 `effort`，`doctor --probe` 会显示 `effort_supported: false`。
- 每次工具调用都经过 Policy 和 Fence。`apply_patch` 和 Connector 工具（`<connector>.<tool>`）由 Core 提供给 Claude 并自行执行，因此只要 Class 的 `model` 是 Claude 模型，同一份 Blueprint 即可同时用于 Codex 和 Claude。Claude Code 2.1.186 没有 `MultiEdit`，列出该工具的 Blueprint 不会启动。
- 判定为 `ask` 的调用无论工具种类都会等待 `plugness approve`，等待期间任务状态为 `waiting(approval)`，超时后被拒绝。`change-class` 更改的模型和 effort 从下一轮开始生效，Plugness 确认 Claude 报告的值之后才会发送下一次输入。
- `Bash` 只能在容器中使用（见[下文](#用容器实现-l3-隔离)），没有容器时所有 `Bash` 调用都以 `PLG-9017` 被拒绝。`WebFetch` 由 Plugness 而不是 Claude 执行，只能连接 Egress 允许的主机。
- 如果 Blueprint 的 `secrets` 中列出的值不在环境变量中，运行会在启动前以 `secret_missing` 结束。在 npm 包中使用 Output Check 的 `commands` 时，请将 `PLUGNESS_CHECK_EXECUTABLES` 设为固定可执行文件的 `check-executables.lock` 的绝对路径（Windows 上的 Python 可用仓库中的 `tools/dev/prepare-check-python.py` 准备）。
- 没有容器时，`fence` 和 `egress` 为 L1，在容器中为 L3；`policy` 由 Plugness 判定，因此两种情况下都是 L2。要求更高级别的 Blueprint 不会启动。

#### 用容器实现 L3 隔离

当 Blueprint 对 `fence` 或 `egress` 要求高于 L1 的级别，或 `fence.net` 不为 `off` 时，Plugness 会在 Linux 容器中运行 Claude。包含 `Bash` 的 Blueprint 在指定了镜像时也使用容器。您需要 Docker（Windows 上为 Docker Desktop）和一个包含 Claude Code 的 Linux 镜像。

```dockerfile
FROM node:22-slim
RUN npm install --global @anthropic-ai/claude-code@2.1.186
```

```powershell
docker build -t plugness-claude .
$env:PLUGNESS_CLAUDE_IMAGE = docker image inspect --format '{{.Id}}' plugness-claude
plugness run scout-a --brief task.yaml --host claude
```

镜像中的 Claude Code 版本必须与本机 `claude --version` 输出的版本一致，且本机也必须安装 Claude Code。镜像必须是 Linux 镜像，`PATH` 中有 `node`、`sh` 和 `claude`，且没有 `VOLUME`（`Bash` 需要的 `git`、`python` 等工具也要装进镜像）。`PLUGNESS_CLAUDE_IMAGE` 只接受精确摘要 `sha256:<64 位十六进制>` 或 `名称@sha256:<64 位十六进制>`，Plugness 不会下载镜像。如果 `docker` 可执行文件不在默认位置，请用 `PLUGNESS_DOCKER_EXECUTABLE` 指定，且 Docker 引擎必须在同一台机器上。

容器没有网络，根文件系统为只读，只能看到挂载在 `/work` 的 Workcell 和本会话的状态目录。使用 `fs: paths` 时，Workcell 的其余部分为只读，所列目录必须事先存在。模型请求经由 Plugness 发出，容器中放入的是占位值而不是 Claude 凭据，Connector 的机密也不会进入容器。

每次运行前，Plugness 会在容器内尝试被禁止的写入和连接，只有全部失败时才启动会话。`doctor --host claude --probe` 会逐个 Blueprint 显示实测级别：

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

达不到要求级别时退出码不为 0，使用 `--json` 时相同的值位于 `native_inventory.blueprints[].measured_levels`。会话结束后容器会被删除；即使 Plugness 被强制终止，容器也会自行停止。

运维时还需留意四项限制。用 `;`、`&&`、`||`、`|` 连接的命令会逐条判定（见 [3.3](03-boundaries.md#shell-命令)），但含有重定向（`>`）、变量（`$`）或通配符（`*`）的命令无法解析，即使允许 `Bash` 也会被拒绝，这类工作请写入 Workcell 中的脚本文件再运行。在 Windows 上，由于 Docker Desktop 无法共享更深的路径，项目文件夹最多位于驱动器下 11 层（`C:\1\2\…\11`），`fence.paths` 中的目录会再增加相应层数，超出时以 `container_mount_unreadable` 结束。如果 Workcell 是 Git worktree，仓库数据位于容器之外，容器内的 `git` 命令无法使用。目前容器隔离仅在 Windows 的 Docker Desktop 上测试过。

## 1.5 配置合并

单个 Agent 最终生效的配置来自五层固定顺序的叠加，并在最终阶段接受 `Project.spec.limits` 上限校验。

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

后层的值会覆盖前层的值，但若某项值超过了 `Project.spec.limits`（组织/项目级上限），系统不会静默截断，而是直接报**配置错误**（`PLG-5101`）。凡设有上限的字段，若在 Blueprint 中省略，同样会报错（`PLG-5102`），以防止利用“不写即取默认值”绕过上限。系统不会读取用户全局配置（`~/.claude`、`~/.codex`），因此同一份代码仓库无论由谁执行，得到的配置都完全一致。无法自动消解的冲突（例如对同一目标同时要求只读与必写）不会按文件顺序覆盖，而是直接报错（`PLG-5003`、`PLG-6001`）。

可通过 `provenance` 追查任意配置值的来源：

```sh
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

会话启动时会绑定到唯一一份快照，运行期间修改 YAML 文件不会影响已在运行的会话。如果在 `apply` 之后修改了 YAML 但未重新 `apply`，新会话会因 `PLG-9003`（配置在快照生成后发生变更）而被拒绝启动。允许在会话期间调整的配置项，只能通过 Live Config 修改（见 [第 7 章](07-intervene-live.md)）。

## 1.7 Reader：查询配置的通道

**Reader** 是从已校验快照中结构化查询配置的只读接口。人通过 CLI 调用，Agent 则通过系统自动提供的 `plugness_read` 工具调用。相比直接 grep YAML 文件，Reader 能准确区分每个值所属的角色与条件，并且与 Plugness 运行时使用**同一套解析器**，因此查询结果与运行配置不会脱节；同时查询过程不会执行任何工具，也不会拉取远程数据。

Reader 提供六种查询操作。查看某个角色及其关联资源用 `role`（`plugness read role --role reviewer`），查看合并后的最终生效配置用 `effective_config`（`plugness read effective_config --role reviewer`），追查某个值来自哪个文件与层级用 `provenance`（`plugness read provenance --key "Blueprint/reviewer:spec.tools"`）。如需查看某次运行绑定的快照、Fingerprint 与已生效的 Live revision，使用 `run_config`（`plugness read run_config --snapshot sha256:…`）；查看当前配置的错误与警告用 `diagnostics`（`plugness read diagnostics`）；确认实际加载了哪些资源则用 `list`（`plugness read list --kind Blueprint`）。

所有响应采用统一信封结构：`status`、`cause`、`result`、`complete`（列表是否截断）、`cursor`（下一页游标）、`snapshot_id` 与 `runtime_application`。Reader 无法回答时会明确区分 `absent`（不存在，`PLG-9053`）、`config_error`（配置错误，`PLG-9054`）、`access_denied`（无权限，`PLG-9055`）与 `reader_failure`（内部故障，`PLG-9056`），绝不把失败伪装成空结果，避免将空列表误认为“无限制”。

> **注意。** Reader 展示的是声明配置。“YAML 里写了 `read_only`”与“宿主实际拦截了写入”是两回事。真实生效状态需结合 `doctor` 实测结果与运行记录（`run_config`、Action Trail）确认。

## 1.8 本章命令速查

```text
plugness init --preset NAME             生成项目初始文件
plugness validate                       校验配置并输出快照 ID
plugness plan --host claude|codex       检查要求级别与宿主可达级别
plugness doctor --host H --probe --require L3   实测宿主拦截能力
plugness apply --host claude|codex      应用宿主配置 (--dry-run, --yes)
plugness drift --host claude|codex      查找应用后被修改的文件
plugness run BLUEPRINT --brief FILE [--host H]  启动会话
plugness run --resume SESSION           继续中断的会话
plugness approve --list                 查看等待人工审批的调用
plugness read OPERATION [--role R] [--snapshot ID]   查询配置
plugness explain PLG-nnnn               查看错误码说明
```
