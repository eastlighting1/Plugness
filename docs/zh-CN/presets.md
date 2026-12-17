# 预设与示例

> 语言: [English](../en/presets.md) | [한국어](../ko/presets.md) | **简体中文**

创建新目录后，运行 `plugness --root DIRECTORY init --frontend yaml --preset NAME`（或 `--frontend onto`）。如需横向对比 YAML 与 Ontology 两种前端的输出，请保持目录名一致，因为目录名会直接成为 `Project` 名称。

Plugness 内置了七套面向常见起始角色的预设。如果目标是轻量只读分析与评审，可以选择具备通用默认配置的最小只读助手 `starter`、附带显式拒绝写入 Policy 的 `readonly`，以及包含结构化评审 Brief 与 Output Check 的代码审查员 `reviewer`。

当任务涉及代码修改或更严格的隔离边界时，`code-worker` 提供限定在 Workcell 边界内的代码工作者配置，而 `net-closed` 则以关闭外部网络的起始配置运行。若希望快速验证输入输出防护或多角色协同，`shield-basic` 会配置基础 Input 与 Output Shield，`multi-agent` 则声明多角色及其委派关系。

所有生成文件都是可直接编辑的起点。`validate` 用于校验声明有效性，`plan --host HOST` 会在宿主实测与 `apply` 之前展示所需的控制要求。预设能够顺利编译并不代表目标宿主已经满足强制执行条件，运行会话前请务必审查生成的 Blueprint 及引用资源。

## 在 Codex 上使用预设

`starter`、`readonly`、`reviewer` 和 `shield-basic` 无需更换工具即可在两个宿主上通过 `plan`。在 Codex 上运行时，只需参照下面的 `classes` 为 Class 指定 Codex 模型即可。

而 `code-worker`、`net-closed` 和 `multi-agent` 会给 Agent 授予 `Bash` 工具。由于 Codex 没有 `Bash`，`plan --host codex` 会报告 `PLG-4001`。在 Windows 环境下，请将其替换为 `PowerShell` 并补充对应的 shell 规则：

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

```yaml
# plugness.yaml (spec)
  classes:
    standard: {model: gpt-6.2-sol, effort: medium, max_turns: 40}
  workcell: {mode: copy}
```

在 Blueprint 中声明 `policy` 会替换 Pack 的默认列表。因为 Pack 内置的 `code-worker-shell-ask` 只覆盖 `Bash`，`validate` 会提示该 Policy 未被使用（`PLG-6009`，警告）。将 `workcell.mode` 设为 `copy` 可以让 `git` 在 Codex sandbox 内正常工作，因为 git worktree 的仓库元数据位于 sandbox 外部。对于 `net-closed`，请在 `offline-worker.yaml` 中做同样调整；对于 `multi-agent`，则修改 `agents.yaml` 中的 `worker` 角色。

使用 Ontology 表示法时，将 Blueprint 中的 `core#Bash` 改为 `core#PowerShell`，并添加下方的 Policy、Blueprint 覆盖与 Project Class 声明。请将 `PROJECT` 替换为实际的 Project 名称，并为 Class 指定独立 IRI，因为 Pack 已经占用了 `https://example.org/pack/class#standard`：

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

## 双前端等价性验证

运行 `node tools/product-tests/test-m7-examples.mjs BUNDLE` 会使用 YAML 与 Ontology 两种方式初始化全部 7 个预设，经由两个真实前端进程编译，并校验去除 provenance 后的规范化资源数组是否完全一致。

## 下一步

- [YAML 用户指南（层级 0–3）](yaml.md)
- [Ontology 用户指南（层级 0–3）](ontology.md)
- [YAML Pack 与预设参考](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/zh-CN/packs-and-presets.md)
