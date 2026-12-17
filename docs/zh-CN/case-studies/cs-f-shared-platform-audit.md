# CS-F 多团队共享的 Agent 平台与合规审计

> 语言: [English](../../en/case-studies/cs-f-shared-platform-audit.md) | [한국어](../../user/case-studies/cs-f-shared-platform-audit.md) | **简体中文**

> **核心问题：** 如何用统一标准约束多个团队的 Agent，并在事后证明发生过什么？
> **主角：** Agent Domain · 配置合并顺序与 `Project.limits` · 扩展规则 · Agent Link · Agent Hub · Action Trail · Run Fingerprint
> **配角：** Reader（→ [CS-A](cs-a-first-agent-team.md)） · Credential Broker（→ [CS-B](cs-b-customer-data.md)） · Egress Proxy（→ [CS-C](cs-c-web-research.md)） · Live Config（→ [CS-E](cs-e-live-intervention.md)） · Artifact Store（→ [CS-A](cs-a-first-agent-team.md)）
> **验证状态：** `模拟模型运行`。我们用本文的配置在 Codex 和 Claude Code 上运行了完整流程。模型响应和公司系统由测试服务器代替。

## 1. 人物与场景

**吴贤宇**是一家持有电子金融业务牌照的金融科技公司的平台治理工程师。公司里有两个团队在运维 Agent：

- **结算团队**运维商户结算 Agent，负责查询结算明细；需要汇率换算时，会调用汇率 Agent。
- **客户支持团队**运维商户咨询 Agent；要回答“这周的结算为什么延迟了？”这类问题，就必须向结算团队的 Agent 发起询问。

贤宇的职责是让两个团队各自保持敏捷，同时确保任何人都**不得越过公司的安全底线**。此外，内部审计团队的**尹佳蓝**每个季度都会来抽查：“12 月 3 日面对 R 商户的咨询，Agent 回复了‘结算暂挂’。请出示这条回复的依据，以及当时实际生效的规则。”

这个季度还突发了一起安全事件：安全运营中心（SOC）负责人**南宫善**发现合作支付网关（PG）的 API 密钥疑似泄露到了外部仓库。

## 2. 如果没有 Plugness

贤宇所在的公司最初也是由各团队各自运维 Agent，公司层面的管控则依赖现有基础设施。可当团队边界与审计要求叠加在一起，七处缺口接连暴露出来。

首先是团队隔离与基线约束迅速失守。各团队自建 Harness 与配置后，两个团队的“禁用命令”清单各不相同，客户支持团队的 Agent 甚至直接拿着结算数据库的只读账号查库（**事故 1**）。下发公司统一配置模板也拦不住团队自行覆盖字段，有个团队直接把单任务预算改成了模板的四倍（**事故 2**）。API 网关与服务网格只能按服务粒度管控，看不到“哪个 Agent 以怎样的调用链调用了哪个 Agent”，汇率 Agent 反过来调用结算 Agent 形成环路，调用量瞬间暴涨（**事故 3**）。跨团队消息走公共 Slack 频道时，消息缺乏固定格式，出错的消息悄无声息地丢失，咨询石沉大海（**事故 4**）。

事后审计与应急响应同样留下盲区。ELK、Splunk 等集中式日志采集系统虽然方便检索，但审计团队追问“如何证明这些日志没有被篡改过”时却无从作答（**事故 5**）。Git 提交历史也还原不出 12 月 3 日当天**实际生效**的配置，因为运行中修改过的值、宿主版本和扩展代码版本都不在其中（**事故 6**）。一旦发生密钥泄露，轮换密钥必须重启所有 Agent，导致商户咨询处理在重启期间全部中断（**事故 7**）。

每种工具在各自的层级上都足够好用，缺失的是**Agent 这一层**的边界管控与防篡改记录。

## 3. 最佳实践

下面的流程图展示了 `Project.limits` 如何为 `support` 与 `payments` 两个 Domain 设定公司底线，如何通过 Agent Hub 与 Agent Link 控制协作路径，以及审计人员如何借助 Action Trail 哈希链、Run Fingerprint 与 Reader 完成回溯校验。

```mermaid
flowchart LR
    Limits["Project.limits (公司底线)"] -. "校验" .-> Sup
    Limits -. "校验" .-> Settle
    Sup["support Domain (support-bot@support)"] -- "Agent Hub (跨 Domain 路由)" --> Settle["payments Domain (settlement@payments)"]
    Settle -- "Agent Link (深度 <= 2)" --> FX["fx-rate@payments"]
    Settle --> Trail["Action Trail (哈希链 + WORM)"]
    Settle --> FP["Run Fingerprint (快照 + 代码哈希)"]
    Trail --> Audit["审计人员 + Reader (trail verify / read --snapshot)"]
    FP --> Audit
```

### 3.1 配置文件

```yaml
# plugness.yaml — 由平台团队（贤宇）维护
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: fin-agent-platform}
spec:
  include: [.plugness/extensions/after-hours-write.yaml, .plugness/extensions/worm-trail-store.yaml,
            .plugness/extensions/vault-secrets.yaml,
            teams/payments/agents, teams/support/agents]   # 一并加载各团队目录下的 YAML 文件
  domains:
    - {id: payments, paths: [teams/payments]}
    - {id: support,  paths: [teams/support]}
  classes:
    standard: {model: claude-sonnet-5-5, max_turns: 40}
  limits:
    budget: {task_usd: "5", day_usd: "400"}
    max_turns: 120
    link_depth: 2
    requires: {fence: L3, egress: L3, policy: L2}
    net: {allow: [api.pg-partner.example, api.fx-provider.example, settle.internal.example], max_response_bytes: 1048576}
    deny_rules:
      - {id: no-raw-sql-export, tool: Bash, decide: deny,
         match: {argv: [{any: [pg_dump, mysqldump]}, "**"]}, reason: 禁止导出原始数据库转储}
  requires:
    hosts: {codex: {min: 0.175.0}}
  retention: {trail: 1825d, ledger: 1825d, sessions: 90d, payload: redacted}
  backends:
    trail:  {extension: worm-trail-store}
    secret: {extension: vault-secrets}
```

```yaml
# .plugness/extensions/after-hours-write.yaml — 公司通用扩展规则
apiVersion: plugness/v1alpha1
kind: Extension
metadata: {name: after-hours-write}
spec:
  type: rule
  protocol: 1
  run: [node, plugness_ext/after-hours-write/main.mjs]   # 工作日 18:00~09:00 的结算写入工具 → ask
  timeout: 1s
  code_sha256: "0000000000000000000000000000000000000000000000000000000000000000"   # 实际值：基于 plugness_ext/<名称>/ 内文件计算出的哈希。若不匹配则拒绝加载
```

```yaml
# teams/payments/agents/settlement.yaml — 由结算团队维护
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: settlement}
spec:
  purpose: 查询并说明商户结算状态。
  instructions: |-
    Answer settlement questions using the settlement connector.
    Ask fx-rate for currency conversion.
  handle: settlement@payments
  class: standard
  budget: payments-budget
  requires: {fence: L3, egress: L3, policy: L2}
  domains: [payments]
  tools: [settle.get_status, settle.get_hold_reason]
  secrets: {settle: [secret://settle_db_ro]}
  web: on               # Connector 的 HTTP 调用同样经过 Egress
  egress: settle-net    # 仅允许 settle.internal.example、api.pg-partner.example
  links:
    allow: [{to: fx-rate}]
    max_depth: 2
  policy: [payments-policy]
  shield: [payments-shield]
```

```yaml
# teams/payments/agents/fx-rate.yaml
spec:
  handle: fx-rate@payments
  budget: payments-budget
  requires: {fence: L3, egress: L3, policy: L2}
  domains: [payments]
  tools: [fx.get_rate]
  secrets: {fx: [secret://fx_api]}
  web: on
  egress: fx-net
  fence: {fs: read_only, net: egress, shell: off}
  # 无 links：fx-rate 不可调用任何其他 Agent
```

```yaml
# teams/payments/agents/settle-net.yaml — fx-net 格式相同
apiVersion: plugness/v1alpha1
kind: Egress
metadata: {name: settle-net}
spec:
  allow: [settle.internal.example, api.pg-partner.example]
  max_response_bytes: 1048576
  requires: L3
```

```yaml
# .plugness/routes/cross-team.yaml — 跨团队消息仅通过 Hub 路由表流转
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: cross-team}
spec:
  hub:
    max_payload_bytes: 16384
    queue_limit: 500
    routes:
      - {id: support-asks-settlement, from: support-bot@support, to: settlement@payments,
         types: [question], cross_domain: true}
      - {id: settlement-answers, from: settlement@payments, to: support-bot@support,
         types: [submit], cross_domain: true}
```

### 3.2 运行与结果

**① 结算团队试图调高预算。** 结算团队把 `payments-budget` 的 `task_usd` 改成了 `"20"`。

```sh
plugness --root . validate
```

```text
Configuration validation failed
teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
hint: lower the value or raise the limit in Project.spec.limits
```

结算团队必须找贤宇申请提高上限，或者把任务拆小；团队配置绝不可能悄悄覆盖公司上限。

新加入的成员在新建 Blueprint 时若漏掉了 `budget` 和 `requires`，同样会在校验阶段被拦下：

```text
error  PLG-5102
Blueprint/refund-helper has no spec.budget, but limit spec.limits.budget.task_usd exists
error  PLG-5101
Blueprint/refund-helper spec.requires.egress = "L1" exceeds limit spec.limits.requires.egress = "L3"
```

**② 商户咨询跨越团队边界。** 12 月 3 日，R 商户询问：“这周的结算为什么还没到账？”可能产生的运行日志如下：

```text
[support-bot@support] hub_send → settlement@payments  type question  route support-asks-settlement  ok
[settlement@payments] settle.get_status {merchant: M-20931}        allow
[settlement@payments] settle.get_hold_reason {merchant: M-20931}   allow
[settlement@payments] link → fx-rate@payments  chain [support-bot@support, settlement@payments]  depth 1  ok
[fx-rate@payments]    fx.get_rate {pair: USD/KRW}                  allow (egress api.fx-provider.example)
[settlement@payments] hub_send → support-bot@support  type submit   ok
[support-bot@support] draft: "因境外交易部分尚待汇率最终确认，结算已暂挂至 12 月 5 日。"
```

同一天，如果客户支持团队的 Agent 试图直接读取结算数据库，Domain 检查会第一时间将其拦下：

```text
[support-bot@support] settle.get_status  DENY  PLG-9009 domain_mismatch (support → payments)
```

如果结算团队开发者为了给汇率 Agent 加上“顺便查一下结算状态”的功能，让 `fx-rate` 去调用 `settlement`，循环调用会被立即拒绝：

```text
[fx-rate@payments] link → settlement@payments  DENY  not in link allowlist (fx-rate has no links)
                   (即便在白名单中：chain already contains settlement@payments → cycle rejected)
```

格式不合规的 Hub 消息会被送入死信队列（dead-letter queue）：

```text
[hub] message from support-bot@support type "urgent" → schema invalid (types) → dead-letter dl-0412
```

**③ 2027 年 2 月，内部审计。** 面对尹佳蓝的问询，贤宇出示了三项证据。

首先，证明记录未经篡改：

```sh
plugness trail verify --domain payments
```

```text
trail payments: 1284551 records, seq 1..1284551, head sha256:c03e…71fa
chain: ok
```

其次，调出该任务当时实际发生的一切：

```sh
plugness trail query --domain payments --task sup-77120 --limit 50
```

```text
seq 902114  2026-12-03T05:12:40.114Z  decision    settle.get_status       allow   live_rev 41  rule payments-policy/read-status
seq 902115  2026-12-03T05:12:41.020Z  decision    settle.get_hold_reason  allow   live_rev 41  rule payments-policy/read-hold
seq 902118  2026-12-03T05:12:43.871Z  delegation  settlement → fx-rate    link    live_rev 41  depth 1
seq 902121  2026-12-03T05:12:58.402Z  message     submit                          live_rev 41  {"summary":"…"}
seq 902122  2026-12-03T05:12:58.467Z  artifact    payments/sup-77120/workcell.diff  put  live_rev 41  sha256:e3b0c44298fc
```

最后，还原当时的配置与运行环境：

```sh
plugness --json read run_config --snapshot sha256:aa19…3e07
plugness --json read effective_config --role settlement --snapshot sha256:aa19…3e07
```

```json
{
  "plugness_version": "0.1.0",
  "host": {"name": "claude", "binary_version": "2.1.186"},
  "blueprint_hash": "sha256:5d0c…",
  "snapshot_id": "sha256:aa19…3e07",
  "extension_code_hashes": {"after-hours-write": "sha256:77f1…"},
  "connector_code_hashes": {"settle": "sha256:0b4e…", "fx": "sha256:e912…"},
  "live_revision_at_start": 39,
  "price_table_version": "2026-12",
  "measured_levels": {"FNC": "L3", "EGR": "L3", "POL": "L2"}
}
```

以上仅摘录 `fingerprint` 部分。尹佳蓝由此得到了依据：“这条答复正是在这套规则、这份代码和这份配置下产生的，且记录未经篡改。”

**④ 密钥泄露事故。** 南宫善通报合作 PG 密钥疑似泄露，贤宇在不中断任何 Agent 的情况下完成处置：

```text
[vault]  secret settle_db_ro, pg_partner rotated → v2
[broker] settle connector next call uses v2 (P1)          ← 无需重启
[live]   config_change rev 52 egress allow -= api.pg-partner.example  (tighten, P1)
[proxy]  api.pg-partner.example  403 (live rev 52)
```

## 4. 深度拆解

### 片段 1：每个团队一个 Domain——所有检查的第一关

```yaml
domains:
  - {id: payments, paths: [teams/payments]}
  - {id: support,  paths: [teams/support]}
```

- **做了什么。** 为每个团队划分独立的 Agent Domain，启动会话时必须指定 Domain ID。Workcell、Trail 记录、Ledger 行、产物键等所有资源都会打上 Domain ID 标签；判定引擎永远最先检查“请求 Domain = 目标 Domain”。
- **团队维护各自文件。** 各团队配置放在 `teams/<团队>/agents/` 下，由公司 `plugness.yaml` 通过 `include` 统一加载。团队只改自己的目录，公司上限与通用规则留在平台团队文件中，所有文件共同校验并打包为同一个快照。
- **为什么需要。** **事故 1** 是因为共享账号击穿了团队边界。跨 Domain 无法直接访问对方的数据和 Agent，跨团队协作只能走片段 5 的 Hub。Domain 在会话期间不可更改。

### 片段 2：公司底线不可被团队配置突破

```yaml
limits:
  budget: {task_usd: "5", day_usd: "400"}
  requires: {fence: L3, egress: L3, policy: L2}
  deny_rules: [...]
```

- **做了什么。** 配置合并顺序固定为：Plugness 默认值 → `plugness.yaml` → Blueprint → 运行参数，后者覆盖前者；但一旦超出 `Project.limits`，系统不会覆盖，而是直接报配置错误。`deny_rules` 会作为拒绝规则叠加在所有团队策略之上。
- **为什么需要。** **事故 2** 是因为模板只是软性建议。在这里，越界配置连快照都生成不了（见 3.2 ①）。但在上限**之内**，团队享有充分自由，结算团队可以自主维护自己的策略与 Blueprint。
- **遗漏声明同样报错。** 只要公司设置了预算上限，所有 Blueprint 都必须声明 `budget`（`PLG-5102`），要求的强制执行级别也必须达到或高于公司基线。未声明 `requires` 的 Blueprint 默认为 L1，弱于公司基准 L3，同样会被拒绝（`PLG-5101`），绝不给“不写就走默认值”留后门。

### 片段 3：规则语言之外的公司政策用扩展规则实现——且只能更严格

```yaml
kind: Extension
spec: {type: rule, run: [node, plugness_ext/after-hours-write/main.mjs], timeout: 1s}
```

- **做了什么。** 将“工作日 18 点后调用结算写入工具须经审批”这类时间条件封装为公司通用扩展规则。
- **为什么需要。** 扩展代码只能让判定更严格，最终结果取规则判定与扩展判定中更严格的一方。因此即便公司叠加了扩展，也绝不会把团队策略未放行的操作意外放行。超时与异常一律按拒绝处理。扩展代码哈希写入 Fingerprint，审计时可精确回答“当时是哪一版代码做的判定”。金额条件示例详见 [CS-B](cs-b-customer-data.md)。

### 片段 4：团队内部的直接调用限定方向与深度

```yaml
# settlement.yaml                         # fx-rate.yaml
links:                                    # 无 links
  allow: [{to: fx-rate}]
  max_depth: 2
```

- **做了什么。** Agent Link 用于定义一名 Agent 像调用工具一样调用另一名 Agent 的关系。白名单按“调用方 → 被调用方”单向声明；调用链随消息传递，只要同一 Handle 再次出现在链中即拒绝调用；输入与输出均按 schema 校验。公司上限 `link_depth: 2` 锁定最大深度。
- **为什么需要。** **事故 3** 的死循环正是因为服务网格不了解 Agent 调用链。Link 白名单和深度上限在运行期间只能往收紧的方向修改。

### 片段 5：跨团队消息只走 Hub 路由表

```yaml
routes:
  - {id: support-asks-settlement, from: support-bot@support, to: settlement@payments,
     types: [question], cross_domain: true}
```

- **做了什么。** 跨 Domain 的消息由 Agent Hub 中转。Hub 不调用模型，只严格按照路由表转发。消息格式（`from`、`to`、`task_id`、`type`、`payload`、`chain`）随 Plugness 版本固定；未在表中登记的路径、未允许的消息类型或 schema 错误都不会被投递，而是进入死信队列。
- **为什么需要。** **事故 4** 是因为无格式频道把失败静默吞掉了。进入死信队列的消息连同失败原因一起保留，便于事后复查。客户支持团队看不到结算数据，只能发送**问题**，由结算团队 Agent 返回**答案**。简言之，Link 负责团队内直连，Hub 负责团队间中转。
- **变更特性。** 路由表属于会话外层级，可以自由修改并从下一条消息起生效；消息 schema 不可修改；队列存储可通过 Backend 替换（见 [CS-D](cs-d-resident-service.md)）。

### 片段 6：不可抹除的记录——先记账，再执行

```yaml
retention: {trail: 1825d, payload: redacted}
backends: {trail: {extension: worm-trail-store}}
```

- **做了什么。** Action Trail 仅支持追加，记录之间通过哈希链串联，且每条记录都写明该次判定使用的 Live Config revision。两个宿主都是先记录再放行。日志保留 5 年，载荷以脱敏形式存储，底层接入公司 WORM（一次写入多次读取）存储适配器。
- **为什么需要。** `trail verify` 正面回答了 **事故 5** 的质询（“如何证明未被篡改”）：只要有一条记录被改动，哈希链就会断裂。因为遵循“先记录再执行”，绝不会存在没有留下记录的行为；若记录写入失败，动作本身就不会执行。

### 片段 7：随时还原当天的真实配置

```sh
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
```

- **做了什么。** 每次会话都会留下 Run Fingerprint，记录 Plugness/SDK/CLI 版本、Blueprint 哈希、合并后配置哈希、扩展代码与 Connector 代码哈希、启动时的 Live Config revision、单价表版本以及实测的强制执行级别。Reader 支持按**该次运行锁定的快照**（而非最新配置）回查。
- **为什么需要。** **事故 6** 是因为 Git 只知道“声明过什么配置”，而 Fingerprint 与快照查询能还原“当时实际生效了什么配置”。Agent 的输出具有非确定性，不可能重新生成一字不差的答复，但可以证明“结果始终产生于同一边界之内”。

### 片段 8：事故响应无需停机，朝收紧方向即时处置

```text
[broker] settle connector next call uses v2 (P1)
[live]   egress allow -= api.pg-partner.example  (tighten, P1)
```

- **做了什么。** 密钥值本身可在运行期间自由轮换，因为 Connector 每次调用都会向 Credential Broker 获取最新值；Egress 白名单也可立即收紧。
- **为什么需要。** **事故 7** 是因为密钥写死在进程里。在这里，密钥轮换从下一次调用起生效，风险目的地从下一次请求起拦截。但反之，Connector 与密钥之间的**绑定关系**不可在运行中更改；即便在事故期间，若要让“这个 Connector 改用另一把密钥”，仍必须启动新会话。运行中变更的完整规则详见 [CS-E](cs-e-live-intervention.md)。

## 5. 本案例的边界

- 每个团队用 Agent 做什么业务由团队自行决定，平台负责提供安全底线与审计记录。
- Trail 记录的是 Agent 层的行为，不能替代数据库访问日志、网络日志等其他层级的审计记录。
- WORM 存储、Vault 等基础设施由公司提供，Plugness 通过 Backend 接口调用它们。
