# 预设与示例

> 语言: [English](../en/presets.md) | [한국어](../ko/presets.md) | **简体中文**

创建新目录后，运行 `plugness --root DIRECTORY init --frontend yaml --preset NAME`（或 `--frontend onto`）。如需比较两种前端的输出，请使用相同的目录名（目录名将作为 `Project` 名称）。

| 预设 | 起始角色 |
| --- | --- |
| `starter` | 最小只读助手与通用默认配置 |
| `readonly` | 附带拒绝写入 Policy 的只读角色 |
| `reviewer` | 含结构化评审 Brief 与 Check 的代码审查员 |
| `code-worker` | 限定在 Workcell 边界内的代码工作者 |
| `net-closed` | 关闭外部网络的起始配置 |
| `shield-basic` | 基础 Input 与 Output Shield 配置 |
| `multi-agent` | 多角色与任务委派声明配置 |

生成的文件是可直接编辑的起点。`validate` 检查声明有效性，`plan --host HOST` 在宿主实测与 `apply` 之前展示所需控制要求。示例成功编译并不代表宿主已满足强制执行要求，运行前请务必审查生成的 Blueprint 及引用资源。

## 在 Codex 上使用预设

`starter`、`readonly`、`reviewer` 和 `shield-basic` 无需更换工具即可在两个宿主上通过 `plan`。用 Codex 运行时，请按下面的 `classes` 为 Class 指定 Codex 模型。

`code-worker`、`net-closed` 和 `multi-agent` 会给 Agent 提供 `Bash` 工具。Codex 没有 `Bash`，因此 `plan --host codex` 会报告 `PLG-4001`。在 Windows 上，请改用 `PowerShell` 并添加相应的 shell 规则：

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

- `policy` 会替换 Pack 中的列表。Pack 的 `code-worker-shell-ask` 只涉及 `Bash`，所以 `validate` 会提示该 Policy 未被使用（`PLG-6009`，警告）。
- 使用 `mode: copy` 时，`git` 可以在 Codex sandbox 内运行，而 git worktree 的仓库数据位于 sandbox 之外。
- `net-closed` 修改 `offline-worker.yaml`，`multi-agent` 修改 `agents.yaml` 中的 `worker` 角色。

使用 Ontology 表示法时，把 Blueprint 中的 `core#Bash` 改为 `core#PowerShell`，并添加以下内容。`PROJECT` 是 Project 名称。Pack 已经使用 `https://example.org/pack/class#standard`，因此请为 Class 指定单独的 IRI。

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
