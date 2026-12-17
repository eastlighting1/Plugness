# 10 分钟上手 Plugness 实战演练

> 语言 : [English](README.md) | [한국어](README.ko.md) | **简体中文**

本演练只需要一个**空目录**和 **`uv add plugness`**，无需 API 密钥或 Docker，即可完整体验 Plugness 的五项核心特性：

- 运行前即拦截危险配置的静态校验（`PLG-6001`）
- 使用 `$prepend` 在内置 Pack 之上叠加自定义 `.env` 拦截策略
- 通过 `Reader` 直接查询合并后的有效配置与来源溯源
- 固化不可变 Golden Image、检测配置漂移与字段级 `diff`
- YAML 到本体（Turtle）的无损转换与完全一致的快照 ID

```mermaid
flowchart LR
    S1["1. 初始化与校验"] --> S2["2. 触发 PLG-6001"]
    S2 --> S3["3. 添加 .env 拦截策略"]
    S3 --> S4["4. Reader 溯源查询"]
    S4 --> S5["5. 固化与 Diff"]
    S5 --> S6["6. 转换为本体"]
    S6 --> S7["7. Plan 与 Python API"]
```

## 准备：在空目录中安装 Plugness

创建空目录并使用 `uv` 安装 `plugness`（Windows x64，Python 3.11+）：

```sh
mkdir plugness-lab
cd plugness-lab
uv init --no-readme
uv add plugness
uv run plugness --version
```

看到版本号（例如 `0.1.6`）输出即表示环境就绪。

## 第 1 步：初始化并校验第一个项目

使用 `readonly` 预设初始化 `my-agent`，锁定内置 Pack 并校验：

```sh
mkdir my-agent
uv run plugness --root my-agent init --frontend yaml --preset readonly
uv run plugness --root my-agent pack lock
uv run plugness --root my-agent validate
```

校验通过后会输出不可变快照 ID：

```text
Snapshot sha256:79cc3a761630329831459ba4fbbf4a967db8e0f2c8c3de2c0df56b481577ffdd
```

## 第 2 步：故意写入危险配置，体验 `PLG-6001` 事前拦截

`readonly` 预设启用了只读文件系统围栏（`fence.fs: read_only`）。将 `my-agent/.plugness/blueprints/explorer.yaml` 中的 `tools` 改为包含写入工具 `Write`：

```yaml
  tools: [Read, Write]
```

再次运行 `validate`：

```sh
uv run plugness --root my-agent validate
```

在调用模型之前，Plugness 会直接报错并指出精确行列与修复提示：

```text
Configuration validation failed
.plugness/blueprints/explorer.yaml:6:3  error  PLG-6001
Blueprint "explorer" has fence.fs read_only but lists write tool "Write"
hint: remove "Write" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

可用 `uv run plugness --root my-agent explain PLG-6001` 查看详细原因，随后将 `tools` 改回 `tools: [Read]`。

## 第 3 步：添加自定义策略拦截 `.env` 读取

新建 `my-agent/.plugness/policies/block-env.yaml`：

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata:
  name: block-env
spec:
  rules:
    - id: deny-dotenv
      tool: Read
      match: {path: {glob: ["**/.env*"]}}
      decide: deny
      reason: Secrets files must never be read by the agent.
```

在 `my-agent/.plugness/blueprints/explorer.yaml` 末尾通过 `$prepend` 挂载该策略，使它在内置 `readonly-policy` 之前生效（靠前的 `deny` 不会被靠后的 `allow` 覆盖）：

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: explorer
spec:
  tools: [Read]
  instructions: |
    Explore the project and report findings without changing files.
  policy:
    $prepend: [block-env]
```

再次运行 `uv run plugness --root my-agent validate`，即可看到新的快照 ID。

## 第 4 步：使用 Reader 查询最终配置与来源

```sh
uv run plugness --root my-agent read effective_config --role explorer
uv run plugness --root my-agent read provenance --key "Blueprint/explorer:spec.fence.fs"
```

`effective_config` 会显示合并后的 `policy: ["block-env", "readonly-policy"]`，`provenance` 则能精准指出 `spec.fence.fs` 来源于 `plugness:pack/readonly@1`。

## 第 5 步：固化 Golden Image、检测漂移与字段级 Diff

```sh
uv run plugness --root my-agent freeze
uv run plugness --root my-agent golden verify <GOLDEN_ID_1>
```

将 `explorer.yaml` 中的 `tools: [Read]` 改为 `tools: [Read, Grep]` 后再次校验：

```sh
# 返回退出码 10 与 PLG-8201（检测到配置漂移）
uv run plugness --root my-agent golden verify <GOLDEN_ID_1>

# 再次固化并比较两次快照的字段差异
uv run plugness --root my-agent freeze
uv run plugness --root my-agent diff <GOLDEN_ID_1> <GOLDEN_ID_2>
```

```text
  changed  Blueprint/explorer spec.tools
           + "Grep"
The configuration is different.
```

## 第 6 步：无损转换为本体（Turtle）并验证快照一致

```sh
uv run plugness --root my-agent convert --to onto --out onto-copy
uv run plugness --root my-agent validate
uv run plugness --root my-agent/onto-copy validate
```

两个目录会输出**完全相同的 `Snapshot sha256:...`**，说明 YAML 与本体前端编译出了语义完全一致的规范 IR。

## 第 7 步：预览宿主计划并从 Python 调用

```sh
uv run plugness --root my-agent plan --host codex
```

也可以使用本目录中的 [`check.py`](check.py) 直接从 Python 调用同一 Rust 核心：

```sh
uv run python check.py ./my-agent
```

```text
Snapshot ID : sha256:...
Fence fs    : read_only
Tools       : ['Read', 'Grep']
Policies    : ['block-env', 'readonly-policy']
```

## 下一步

- 连接真实的 `claude` 或 `codex` 宿主运行会话：[第 1 章：快速上手](../../docs/zh-CN/ecosystem/01-getting-started.md)
- 查看完整多 Agent 协作案例：[CS-A 首次将缺陷修复交给 Agent 团队](../../docs/zh-CN/case-studies/cs-a-first-agent-team.md)
