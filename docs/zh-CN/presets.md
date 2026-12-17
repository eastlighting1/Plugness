# 预设与示例

> 语言: [English](../en/presets.md) | [한국어](../ko/presets.md) | **简体中文**

创建新目录后，运行以下命令即可快速初始化 YAML 或 Ontology 预设。如需横向对比两种前端的编译输出，请保持目录名一致，因为目录名会直接成为 `Project` 名称。

```sh
plugness --root DIRECTORY init --frontend yaml --preset NAME
plugness --root DIRECTORY init --frontend onto --preset NAME
```

## 7 种内置预设

Plugness 内置了 7 套面向常见起始角色的预设：

- **只读分析与代码评审**
  - `starter`：具备通用默认配置的最小只读助手。
  - `readonly`：附带显式拒绝写入 Policy 的只读配置。
  - `reviewer`：包含结构化评审 Brief 与 Output Check 的代码审查员。
- **代码修改与隔离执行**
  - `code-worker`：限定在 Workcell 隔离边界内的代码工作者配置。
  - `net-closed`：默认关闭外部网络的离线工作者配置。
- **安全防护与多角色协同**
  - `shield-basic`：内置基础 Input 与 Output Shield 防护的配置。
  - `multi-agent`：声明多角色及其委派关系的团队协作配置。

所有生成文件都是可直接编辑的起点，而非固定模板。`validate` 校验声明完整性，`plan --host HOST` 展示在宿主实测与 `apply` 之前所需的控制要求。预设编译通过并不代表目标宿主满足强制执行条件，运行会话前请务必审查生成的 Blueprint 及引用资源。

## 在 Codex 上使用预设

`starter`、`readonly`、`reviewer` 和 `shield-basic` 无需更换工具即可在 Claude Code 与 Codex 上通过 `plan`。在 Codex 上运行时，参照下方的 `classes` 为 Class 指定 Codex 模型即可。

而 `code-worker`、`net-closed` 和 `multi-agent` 会为 Agent 授予 `Bash` 工具。由于 Codex 没有 `Bash`，`plan --host codex` 会报告 `PLG-4001`。在 Windows 环境下，请将其替换为 `PowerShell` 并补充对应的 shell 规则。

### 在 YAML 中适配 Codex

首先修改 `.plugness/blueprints/coder.yaml` 的工具与策略列表：

```yaml
# .plugness/blueprints/coder.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: coder}
spec:
  use: [plugness:pack/code-worker@1]
  tools: [PowerShell, Read, Write]
  policy: [code-worker-policy, codex-shell]
  instructions: |
    Fix the code so that the tests of the repository pass.
```

接着在 `.plugness/policies/codex-shell.yaml` 中添加 PowerShell 规则：

```yaml
# .plugness/policies/codex-shell.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: codex-shell}
spec:
  rules:
    - {id: git-readonly, tool: PowerShell, match: {argv: [git, {any: [status, diff, log]}, "**"]}, decide: allow}
    - {id: ask-other, tool: PowerShell, decide: ask, reason: "Other shell commands need a human approval."}
```

最后在 `plugness.yaml` 中配置模型与 Workcell 模式：

```yaml
# plugness.yaml (spec)
  classes:
    standard: {model: gpt-6.2-sol, effort: medium, max_turns: 40}
  workcell: {mode: copy}
```

在 Blueprint 中指定 `policy` 会替换 Pack 的默认列表。由于 Pack 内置的 `code-worker-shell-ask` 仅覆盖 `Bash`，`validate` 会报出 `PLG-6009` 未使用策略警告。

将 `workcell.mode` 设为 `copy` 可确保 `git` 在 Codex 沙箱内正常工作，因为 git worktree 的仓库元数据位于沙箱外部。对于 `net-closed` 请同步调整 `offline-worker.yaml`，对于 `multi-agent` 则调整 `agents.yaml` 中的 `worker` 角色。

### 在 Ontology 中适配 Codex

使用 Ontology 表示法时，将 Blueprint 中的 `core#Bash` 改为 `core#PowerShell`，并添加下方的 Policy、Blueprint 覆盖与 Project Class 声明。请将 `PROJECT` 替换为实际 Project 名称，并为 Class 指定独立 IRI（因为 Pack 已占用 `https://example.org/pack/class#standard`）：

```turtle
# .plugness/onto/policies/codex-shell.ttl
@prefix ex: <https://example.org/pack#> .
@prefix plg: <https://plugness.dev/onto/core#> .

ex:codex-shell a plg:Policy ;
    plg:rulesOrdered ( ex:git-readonly ex:ask-other ) .
ex:git-readonly a plg:Rule ;
    plg:ruleId "git-readonly" ;
    plg:appliesTo plg:PowerShell ;
    plg:match [ plg:argv ( "git" [ plg:anyOf ( "status" "diff" "log" ) ] "**" ) ] ;
    plg:decide plg:Allow .
ex:ask-other a plg:Rule ;
    plg:ruleId "ask-other" ;
    plg:appliesTo plg:PowerShell ;
    plg:decide plg:Ask ;
    plg:reason "Other shell commands need a human approval." .
```

```turtle
# .plugness/onto/blueprints/coder.ttl
<https://example.org/pack#coder> <https://plugness.dev/onto/core#policies> ( "code-worker-policy" "codex-shell" ) .
```

```turtle
# plugness.onto.ttl
@prefix plg: <https://plugness.dev/onto/core#> .
<https://example.org/pack/project#PROJECT> plg:workcellMode "copy" ;
    plg:hasClass <https://example.org/PROJECT/class#standard> .
<https://example.org/PROJECT/class#standard> a plg:Class ;
    plg:model "gpt-6.2-sol" ; plg:effort "medium" ; plg:maxTurns 40 .
```

## 验证双前端等价性

分别使用 YAML 与 Ontology 初始化同一个预设并执行 `plugness validate`，即可确认两者生成完全一致的快照 ID。使用 `plugness convert --to onto` 或 `--to yaml` 转换已有项目时，Plugness 会自动重新编译并校验快照一致性（仓库维护者的完整回归脚本请参阅 [发布与验证流程](release.md)）。

## 下一步

- [YAML 用户指南（层级 0–3）](yaml.md)
- [Ontology 用户指南（层级 0–3）](ontology.md)
- [YAML Pack 与预设参考](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/zh-CN/packs-and-presets.md)
