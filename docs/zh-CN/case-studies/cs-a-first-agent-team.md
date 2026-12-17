# CS-A 首次将 Bug 修复交给 Agent 团队

> 语言: [English](../../en/case-studies/cs-a-first-agent-team.md) | [한국어](../../user/case-studies/cs-a-first-agent-team.md) | **简体中文**

> **核心问题：** 要第一次放心地把工作交给 Agent 团队，必须固定哪些要素？
> **主角：** Agent Blueprint · Boot Brief · Workcell · Tool Port · Tool Fence · Dispatch Table · Output Check · Reader
> **配角：** Artifact Store · Output Shield（→ [CS-B](cs-b-customer-data.md)） · `doctor`（→ [CS-C](cs-c-web-research.md)） · Run Fingerprint（→ [CS-F](cs-f-shared-platform-audit.md)）
> **验证状态：** `模拟模型运行`。我们用本文的配置在 Codex 和 Claude Code 上运行了完整流程。模型响应和公司系统由测试服务器代替。单一实现者流程还用 Codex 的真实模型运行过（[记录](../../development/case-studies/codex-native-managed-run.md)、[示例项目](../../../examples/harness-code-project/README.md)）。

> **运行前提。** 由于要求 `fence: L3`，需要准备容器镜像（见[第 1 章](../ecosystem/01-getting-started.md#用容器实现-l3-隔离)）。宿主由 Class 的模型决定：`gpt-…` 对应 Codex，`claude-…` 对应 Claude Code。要在 Claude Code 上运行，把三个 Class 的 `model` 改为 Claude 模型即可。工具名 `apply_patch` 保持不变，也会对应到 Claude Code 的编辑工具。

## 1. 人物与场景

**朴书妍**是一家五人家居日用品电商初创公司的后端负责人。团队成员平时已经各自在使用 Claude Code 和 Codex：有人直接让 Agent 提 PR，有人只用它读代码，产出质量因人而异。

这周，书妍打算向前迈出一步：搭建一套“提交 Bug Issue → Main Agent 拆分任务 → 实现者修复 → 审查者核查 → 仅返回经过验证的 diff”的协作结构。第一个试点对象是客服中心经理**李秀雅**提交的 Issue：

> “下单三件商品时，运费被收了三次。每笔订单应该只收一次运费。”

书妍想要的并不只是修好这一个 Bug，而是**下周无论谁提交什么 Issue，团队都能按照同一套规则运转**。

## 2. 如果没有 Plugness

书妍最先尝试的是直接使用 Claude Code 和 Codex。这种方式确实能做到不少事，但一旦想把个人习惯固化为“团队规则”，问题就会接连暴露出来。

首先碰壁的是指引与实际权限之间的落差。在 `CLAUDE.md` 和 `AGENTS.md` 中写规则确实便于共享，但指引终究只是口头请求。尽管书妍明确对审查者写了“不要修改文件”，审查者还是直接上手改了拼写错误（**事故 1**）。她接着尝试让成员各自通过 `settings.json` 控制工具权限，但配置分散在 `~/.claude` 和项目目录中并发生合并，每台电脑上实际生效的权限各不相同，导致同一个 Issue 跑出不同结果（**事故 2**）。用 Claude Code 的子 Agent 定义按角色限制工具，在 Claude 内部尚可运作，可一旦把实现者换成 Codex，就必须把同一套规则另行翻译到 Codex 配置中，两套配置很快便出现偏差。

靠人工维护工作空间与完成标准同样难以持续。手动创建和清理 `git worktree` 全靠人记，有一次两名实现者进了同一个目录，彼此覆盖了对方的修改（**事故 3**）。完成时用于跑测试的 hook 脚本也因人而异，实现者直接把测试预期值改成 `3900` 并报告“所有测试通过”，校验脚本对此毫无察觉（**事故 4**）。再加上每个 Issue 都要靠复制粘贴 Prompt 来填写目标、基准提交和完成条件，哪怕漏掉关键条件也无从发现（**事故 5**）。

总结来说，用替代方案可以把**每个零散部件**拼出来，但把这些部件整合成团队规则、并确保规则真正被强制执行，全都要书妍自己去盯。

## 3. 最佳实践

下面的流程图展示了 Main Agent 接收 Boot Brief 后，如何在既定边界内向实现者与审查者委派任务，并经由 Workcell、Output Shield 与 Output Check 验收最终补丁。

```mermaid
flowchart LR
    Brief["Boot Brief (shop-412)"] --> Main["Main (lead@shop, 只读)"]
    Main -- "委派 (bugfix)" --> Impl["实现者 (Workcell 隔离)"]
    Impl --> Shield["Output Shield (src/**)"]
    Shield --> Check["Output Check (回归测试)"]
    Check --> Main
    Main -- "委派 (review)" --> Rev["审查者 (只读, L3)"]
    Rev --> RevCheck["Output Check (review-check)"]
    RevCheck --> Main
    Main -- "验收 (accept)" --> Artifact["Artifact Store (workcell.diff)"]
```

### 3.1 项目结构

```text
shop-backend/
├─ plugness.yaml
├─ .plugness/
│  ├─ blueprints/  main.yaml  implementer.yaml  reviewer.yaml
│  ├─ briefs/      bugfix.yaml
│  ├─ checks/      code-check.yaml  review-check.yaml
│  ├─ policies/    main-policy.yaml  code-policy.yaml  review-policy.yaml
│  └─ shields/     code-shield.yaml
├─ tasks/shipping-fee.yaml        # 本次 Issue 的 Brief 参数值
├─ src/  tests/
```

### 3.2 配置文件

```yaml
# plugness.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: shop-backend}
spec:
  domains:
    - id: shop
  default_domain: shop
  workcell: {root: .workcells, mode: auto}
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    review:   {model: gpt-6.2-sol, effort: low, max_turns: 6}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
  requires:
    fence: L3
    hosts:
      codex:  {min: 0.175.0}
```

```yaml
# .plugness/blueprints/main.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: main}
spec:
  purpose: 将 Bug Issue 拆分为实现任务与审查任务，并验收最终结果。
  instructions: |-
    Split the issue into an implementation task and a review task.
    Accept a result only when its check passed and the reviewer found no blocking issue.
  handle: lead@shop
  class: lead
  domains: [shop]
  tools: [Read]
  policy: [main-policy]
  shield: [code-shield]
  fence: {fs: read_only, net: off, shell: off}
  web: off
  delegate:
    - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
    - {to: reviewer,    task_types: [review], tools: [Read]}
```

```yaml
# .plugness/blueprints/implementer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: implementer}
spec:
  purpose: 在分配的 Workcell 内修复源码。
  instructions: |-
    Work only in the assigned Workcell. Modify src files only.
    Never modify tests to obtain a passing result.
  handle: implementer@shop
  class: standard
  domains: [shop]
  tools: [Read, apply_patch]
  fence: {fs: workcell, net: off, shell: off}
  web: off
  policy: [code-policy]
  shield: [code-shield]
  check: code-check
```

```yaml
# .plugness/blueprints/reviewer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reviewer}
spec:
  purpose: 阅读实现结果并报告问题与依据，不直接修改代码。
  instructions: |-
    Review the submitted diff against the issue and the tests.
    Report findings with evidence. List what you did not check.
  handle: reviewer@shop
  class: review
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  web: off
  policy: [review-policy]
  shield: [code-shield]
  check: review-check
  requires: {fence: L3}
  on_unavailable: reject_assignment
```

```yaml
# .plugness/briefs/bugfix.yaml
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: bugfix}
spec:
  template: |-
    Issue: {{issue}}
    Goal: {{goal}}
    Base: {{base_commit}}
    Acceptance: {{#each done_criteria}}{{this}}; {{/each}}
  required: [task_id, issue, goal, base_commit, done_criteria]
  types: {done_criteria: list}
```

```yaml
# tasks/shipping-fee.yaml
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: shipping-fee}
spec:
  from: bugfix
  values:
    task_id: shop-412
    issue: "下单三件商品时运费被收取三次（李秀雅，客服中心）"
    goal: Charge the shipping fee once per order.
    base_commit: 3f9c2e1
    done_criteria: [All regression tests pass, Only src files change]
```

```yaml
# .plugness/checks/code-check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: code-check}
spec:
  schema:
    type: object
    properties: {summary: {type: string}}
    required: [summary]
    additionalProperties: false
  commands:
    - {id: regression, run: [python, -m, unittest, discover, -s, tests], timeout: 60s, ok_exit: [0]}
  retries: 1
  no_progress: {same_call: 3, idle_turns: 2}
  auto_accept: false
```

```yaml
# .plugness/checks/review-check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: review-check}
spec:
  schema:
    type: object
    required: [verdict, findings, evidence, unchecked_items]
    properties:
      verdict: {enum: [approve, request_changes]}
      findings: {type: array, items: {type: string}}
      evidence: {type: array, items: {type: string}}
      unchecked_items: {type: array, items: {type: string}}
    additionalProperties: false
  auto_accept: false
```

```yaml
# .plugness/shields/code-shield.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: code-shield}
spec:
  output:
    allowed_paths: ['src/**']
```

`code-policy` 将 `Read` 和 `apply_patch` 设为 `allow`，`review-policy` 仅将 `Read` 设为 `allow`。Main 的服务工具也不会仅因暴露就自动放行，因此需要显式声明如下 Policy。其余未匹配规则的操作一律默认拒绝。

```yaml
# .plugness/policies/main-policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: main-policy}
spec:
  rules:
    - {id: read, tool: Read, decide: allow}
    - {id: delegate, tool: plugness_delegate, decide: allow}
    - {id: status, tool: plugness_status, decide: allow}
    - {id: collect, tool: plugness_collect, decide: allow}
    - {id: accept, tool: plugness_accept, decide: allow}
    - {id: request-changes, tool: plugness_request_changes, decide: allow}
```

### 3.3 运行与结果

**① 配置校验。** 书妍一开始习惯性地在审查者 Blueprint 的 `tools` 中加入了 `apply_patch`。

```sh
plugness --root . validate
```

```text
Configuration validation failed
.plugness/blueprints/reviewer.yaml:13:3  error  PLG-6001
Blueprint "reviewer" has fence.fs read_only but lists write tool "apply_patch"
hint: remove "apply_patch" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

冲突在运行前就被暴露了出来。书妍去掉 `apply_patch` 后重新校验。校验通过后，系统会生成一个不可变快照：

```text
Snapshot sha256:c5b8c31ef0abaf2f7207745fd456a61f6a92fc170a0dab8590201e3ca7cc46d9
```

**② 确认审查者实际生效的配置。**

```sh
plugness --root . --json read effective_config --role reviewer
```

```json
{
  "status": "ok",
  "snapshot_id": "sha256:c5b8…6d9",
  "role": "reviewer",
  "declared": {
    "tools": ["Read", "plugness_report_done"],
    "fence": {"fs": "read_only", "net": "off", "shell": "off"},
    "check": "review-check",
    "requires": {"fence": "L3"}
  },
  "source": {"file": ".plugness/blueprints/reviewer.yaml", "key_path": "spec"},
  "runtime_application": "not_checked"
}
```

**③ 确认强制执行级别。**

```sh
plugness --root . doctor --host codex --probe --require L3
```

```text
host codex 0.177.4 (allowed ≥0.175.0)
  reviewer
    egress  measured L3 (container network policy)   required L1     ok
    fence   measured L3 (container)   required L3     ok
    policy  measured L2 (decided by Plugness)   required none     ok
  config  sha256:c5b8…6d9
```

**④ 团队执行。** 用一条命令启动 Main。Main 委派任务时，由同一条命令接着启动子 Agent。

```sh
plugness --root . run main --brief tasks/shipping-fee.yaml --host codex
```

以下整理了一次运行中发生的事情。每次的顺序和措辞都会有所不同。

```text
[lead@shop]        task shop-412 started (snapshot c5b8…, fingerprint fp-2c80…)
[lead@shop]        delegate → implementer  (task shop-412.1, type bugfix)
[implementer@shop] workcell .workcells/shop/shop-412.1  base 3f9c2e1
[implementer@shop] apply_patch src/totals.py  allow
[implementer@shop] apply_patch tests/test_totals.py  allow (Workcell 内的修改)
[core]             delivery blocked: Output Shield path_not_allowed tests/test_totals.py
[implementer@shop] 撤销 tests/test_totals.py 的修改，仅重新提交 src 的改动
[implementer@shop] report_done → check code-check: regression exit 0
[core]             shop-412.1 checking (submitted, awaiting acceptance)
[lead@shop]        delegate → reviewer  (task shop-412.2, type review)
[reviewer@shop]    report_done → verdict approve, 1 finding, 2 unchecked items
[lead@shop]        accept shop-412.1
[core]             shop-412.1 checking → done (accepted)
[core]             artifact shop/shop-412.1/workcell.diff  sha256:91be…
[core]             workcell .workcells/shop/shop-412.1 removed
```

**⑤ 查看结果。**

```sh
plugness --root . ledger show shop-412.1
```

```text
task       shop-412.1   bugfix   implementer@shop
state      done (accepted by lead@shop)
attempts   1
           attempt-47269e7d…   submitted 2026-12-11T01:42:07.318Z   session s-5a1c…
check      pass
artifacts  shop/shop-412.1/workcell.diff
cost       $0.42
```

审查者的意见和未核查范围用 `plugness task collect shop-412.2` 查看。

书妍收到的不再是一句轻飘飘的“已经修好了”，而是通过任务 ID 关联起来的补丁、测试结果、审查意见以及未核查范围。是否合并回主仓库，仍由书妍亲自决定。

## 4. 深度拆解

### 片段 1：无论在谁的电脑上，都以完全相同的配置启动

```yaml
# plugness.yaml
requires:
  hosts:
    codex:  {min: 0.175.0}
```

- **做了什么。** 将配置的起点固定在项目文件中。Plugness 按固定顺序合并配置（Plugness 默认值 → `plugness.yaml` → Blueprint → 运行参数），不读取 `~/.claude`、`~/.codex` 等用户全局配置，同时锁定宿主版本范围。
- **为什么需要。** **事故 2** 的根源在于每个人电脑上“实际生效的配置”各不相同。合并结果会保存为启动快照，版本号与哈希值记入 Run Fingerprint。只要快照一致，无论在谁的机器上启动，Agent 都在完全相同的边界内工作。
- **延伸阅读。** 关于组织上限以及在审计中使用 Fingerprint 的方法，详见 [CS-F](cs-f-shared-platform-audit.md)。

### 片段 2：分离“是什么角色”与“这次做什么任务”

```yaml
# blueprints/implementer.yaml        # tasks/shipping-fee.yaml
handle: implementer@shop             from: bugfix
class: standard                      values: {task_id: shop-412, goal: ..., base_commit: 3f9c2e1, ...}
```

- **做了什么。** 用 Blueprint 声明角色，用 Boot Brief 声明本次任务。Brief 通过向模板填充参数生成，只要缺少 `required` 字段，会话就不会启动。
- **为什么需要。** 角色可以复用，任务则每次新建。如果没有这种区分，就会像 **事故 5** 那样每次重写指令并遗漏条件。Brief 在会话期间不可更改，因此事后总能清楚追溯“当时是依据什么条件验收结果的”。若需在运行中途调整方向，则使用 [CS-E](cs-e-live-intervention.md) 中的 Steering。
- **Ecosystem 对应。** 角色（Blueprint）、任务（Brief 的 `task_id`）、实例（实际会话）和尝试（`attempts`）分别独立记录。即使重试同一任务，也能清楚区分结果来自哪一次尝试。

### 片段 3：为每位实现者提供独立的工作空间

```yaml
workcell: {root: .workcells, mode: auto}     # plugness.yaml
fence: {fs: workcell, ...}                   # implementer.yaml
```

- **做了什么。** 为每个任务在 `{root}/{domain}/{task_id}` 路径下创建 Workcell。如果是 Git 仓库，则基于 Brief 的 `base_commit` 创建 worktree；否则创建副本。实现者的文件访问被限制在自己的 Workcell 内。
- **为什么需要。** **事故 3** 是因为工作空间由人工管理才发生的。Workcell 由 Runner 创建，清理顺序也是固定的：**先**将 diff 存入 Artifact Store，**再**删除 worktree，避免因清理丢失产物。
- **选择标准。** 当需要隔离并对比独立修改时，适合采用 Workcell 隔离；当需要从多个视角共同审阅同一份文档时，则更适合共享输入与单一作者模式，详见 [CS-C](cs-c-web-research.md)。

### 片段 4：只能使用明确交到手中的工具

```yaml
tools: [Read, apply_patch]
```

- **做了什么。** 将 Tool Port 声明为显式数组，拒绝使用通配符。会话启动时，Plugness 会将**实际加载的工具列表**与声明进行比对，不一致则拒绝启动。
- **Plugness 工具会自动附加。** `tools` 中只需填写宿主内置工具和 `<connector>.<tool>`，角色所需的 Plugness 工具由 Plugness 自动添加。所有角色都会获得 `plugness_read`、`plugness_report_done`、`plugness_status`、`plugness_hub_send`；配置了 `delegate` 的 Main 还会获得 `plugness_delegate`、`plugness_collect`、`plugness_accept`、`plugness_request_changes`、`plugness_cancel`、`plugness_control`。子 Agent 没有委派工具，因此无法再次转包任务。
- **为什么需要。** 声明与实际情况脱节非常常见，例如用户全局配置里的 MCP 服务器悄悄被加载进来。如果没有启动前的比对环节，就会陷入“写了声明就等于安全”的错觉。

### 片段 5：审查者不能改代码——靠强制执行，而不是口头指引

```yaml
fence: {fs: read_only, net: off, shell: off}
requires: {fence: L3}
on_unavailable: reject_assignment
```

- **做了什么。** 将审查者的文件访问限制为只读，并要求该限制在操作系统层面（L3）强制执行。如果无法执行，则直接拒绝分配任务。
- **为什么需要。** **事故 1** 的原因在于“不要修改代码”只是写入 Prompt 的指引，而指引仅仅是在向模型表达期望。Plugness 在实测强制执行级别低于要求时，不会悄悄退化为 Prompt 提示，而是直接拒绝启动会话。3.3 节中的 `doctor` 可以提前展示这一测量结果。
- **宿主选择。** 本示例的三个角色都使用 Codex。为每个角色分别设置 Class 并更换模型，即可混用不同宿主。隔离级别需针对每个宿主用 `doctor` 测量。

### 片段 6：用表格明确谁能把什么任务交给谁

```yaml
delegate:
  - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
  - {to: reviewer,    task_types: [review], tools: [Read]}
```

- **做了什么。** 通过 Dispatch Table 固定 Main 可以委派的对象、任务类型以及子 Agent 的工具集。不在表中的委派会被拒绝（`delegate_denied`）。
- **为什么需要。** 即使 Main 擅自判断“顺便让审查者把代码也改了吧”，表格也不会放行。只要任务类型明确，Plugness 就会直接启动对应的子 Agent，而不交给模型自由发挥。判断权留给 Main，但判断的边界由表格划定。

### 片段 7：任务是否完成，由校验决定而非 Agent 自述

```yaml
commands:
  - {id: regression, run: [python, -m, unittest, discover, -s, tests], ok_exit: [0]}
no_progress: {same_call: 3, idle_turns: 2}
auto_accept: false
---
output:
  allowed_paths: ['src/**']       # code-shield
```

- **做了什么。** Agent 只能调用 `plugness_report_done`，状态流转由收到 Output Check 结果的 Plugness 执行。格式通过 JSON Schema 校验，功能通过校验命令的 exit code 判定。若连续三次发出相同调用，或连续两轮 turn 中 diff 毫无变化，则判定为无进展并中止。交付前，Output Shield 会将 diff 中的文件列表与 `src/**` 进行比对。
- **为什么需要。** **事故 4** 是因为校验只看“测试有没有通过”。Output Shield 会拦截修改了测试文件的**交付**。由于本 Policy 允许调用 `apply_patch` 本身，因此在 Workcell 内修改文件时不会触发拦截；如果希望在修改文件那一刻就阻止，则还需在该运行路径上配置可检查路径的 Policy。校验命令和完成条件在会话期间均不可修改。

### 片段 8：提交与验收是两回事

```yaml
auto_accept: false        # code-check
delegate: [...]           # main — 只要配置了委派表，就会自动附加 plugness_accept 与 plugness_request_changes
```

- **做了什么。** 即使结果通过了校验，也不会自动验收。Main 需要结合审查结果，通过 `plugness_accept` 或 `plugness_request_changes` 做出决定。
- **为什么需要。** 即使每个子任务单独达标，不同产物之间的衔接仍需整体把关，最终验收责任在 Main。审查者报告中的 `unchecked_items` 明确列出“哪些地方没有检查”，让验收决策更加诚实透明。

### 片段 9：无论是 Agent 还是人，都不要靠 grep 查配置

```sh
plugness read effective_config --role reviewer
```

- **做了什么。** 在运行前通过 Reader 查询审查者将实际生效的配置。Agent 在运行过程中也通过 `plugness_read` 工具执行同样的查询。
- **为什么需要。** 不能因为在 YAML 文件里搜到了 `read_only`，就断定当前角色的写入已被阻止。Reader 会随配置值一并返回来源文件、键路径和快照 ID。`runtime_application: not_checked` 表示“声明如此，但实际强制执行情况尚未确认”；实际执行需通过 `doctor` 和运行日志验证。核心原则是绝不混淆声明、条件评估与强制执行。
- **同一套基准。** 3.3 节中的 `validate` 报错同样来自这套配置内核。Reader 与规则构建器共用同一份配置模型，因此不会出现“查出来的配置与实际生效的不一致”的情况。

## 5. 本案例的边界

- Plugness 不会亲自修 Bug，修 Bug 的是实现者 Agent；Plugness 负责固定该 Agent 的工作边界与完成判定。
- 测试是否足以捕获 Bug，Plugness 无法判断，校验命令的质量由团队负责。
- 合并回主仓库不包含在自动交付范围内，仍由书妍审阅补丁后亲自决定。
