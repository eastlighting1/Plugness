# CS-F 多团队共享的 Agent 平台与合规审计

> 语言: [English](../../en/case-studies/cs-f-shared-platform-audit.md) | [한국어](../../user/case-studies/cs-f-shared-platform-audit.md) | **简体中文**

**核心问题：** 如何用统一标准约束多个团队的 Agent，并在事后证明发生过什么？

- **涉及功能：** Agent Domain · 配置合并顺序与 `Project.limits` · 扩展规则 · Agent Link · Agent Hub · Action Trail · Run Fingerprint
- **关联案例：** Reader（[CS-A](cs-a-first-agent-team.md)） · Credential Broker（[CS-B](cs-b-customer-data.md)） · Egress Proxy（[CS-C](cs-c-web-research.md)） · Live Config（[CS-E](cs-e-live-intervention.md)） · Artifact Store（[CS-A](cs-a-first-agent-team.md)）
- **验证状态：** 已用模拟模型在 Codex 和 Claude Code 上运行完整流程；模型响应和公司系统由测试服务器代替。

## 1. 人物与场景

**吴贤宇**是一家持有电子金融业务牌照的金融科技公司的平台治理工程师。公司里有两个团队在运维 Agent：

- **结算团队**运维商户结算 Agent，负责查询结算明细；需要汇率换算时，会调用汇率 Agent。
- **客户支持团队**运维商户咨询 Agent；要回答“这周的结算为什么延迟了？”这类问题，就必须向结算团队的 Agent 发起询问。

贤宇的职责是让两个团队各自保持敏捷，同时确保任何人都**不得越过公司的安全底线**。此外，内部审计团队的**尹佳蓝**每个季度都会来抽查：“12 月 3 日面对 R 商户的咨询，Agent 回复了‘结算暂挂’。请出示这条回复的依据，以及当时实际生效的规则。”

这个季度还突发了一起安全事件：安全运营中心（SOC）负责人**南宫善**发现合作支付网关（PG）的 API 密钥疑似泄露到了外部仓库。

## 2. 没有 Plugness 时会发生的 7 起事故

起初各团队各自运维 Agent，公司层面的管控依赖现有基础设施；可当团队边界与审计要求叠加在一起，七处缺口接连暴露。

### 事故 1：账号共享击穿团队边界

- **尝试**：为了让客服 Agent 快速回答结算问题，团队直接把结算库的只读连接串配进了客服服务的环境变量。

  ```yaml
  # support-bot/deploy.yaml
  env:
    - name: SETTLEMENT_DB_URL
      valueFrom: { secretKeyRef: { name: settle-db-ro, key: dsn } }
  ```

- **结果**：各团队自建 Harness 的禁用清单本就不一致，共享账号更让客服团队直接跨界查库，业务边界彻底失效。

### 事故 2：团队随意覆盖公司模板

- **尝试**：平台团队在公共仓库提供了一份默认配置模板，希望各团队遵守单任务 5 美元的预算上限。

  ```yaml
  # teams/payments/agent-config.yaml
  extends: ../../platform/default-template.yaml
  budget:
    task_usd: 20   # 直接覆盖公司模板上限，无人拦截
  ```

- **结果**：模板只是软性建议，结算团队把单任务预算改成四倍后直接上线，平台侧毫无察觉。

### 事故 3：服务网格看不到 Agent 环路调用

- **尝试**：结算 Agent 与汇率 Agent 各自通过内部 HTTP 接口互相调用，服务网格只看到合法的 200 响应。

  ```text
  settlement -> POST /fx/convert -> fx-rate -> POST /settle/status -> settlement (循环)
  ```

- **结果**：为了“顺手查一下结算状态”加的一条反向调用触发了 Agent 环路，调用量与模型费用瞬间暴涨。

### 事故 4：跨团队咨询在公共频道丢失

- **尝试**：客服 Agent 通过发 Slack 频道消息向结算团队的 Agent 发起跨团队问询。

  ```python
  slack.post("#team-handoff", f"@settlement-bot 商户 {mid} 为什么结算延迟？")
  ```

- **结果**：无固定 Schema 的消息一旦格式不对或对方短暂离线就直接石沉大海，商户咨询无人应答。

### 事故 5：集中日志无法自证未被篡改

- **尝试**：所有 Agent 日志统一推送到了公司的 ELK/Splunk 集群保存。

  ```sh
  # 审计抽查时只能检索日志，无法提供加密完整性证明
  curl -s "https://elk.internal/logs/_search?q=merchant:M-20931"
  ```

- **结果**：内部审计追问“如何证明 12 月 3 日的日志事后没有被运维改过或删过”时，常规日志系统无法自证清白。

### 事故 6：Git 历史还原不出当天实际生效的配置

- **尝试**：为了回答审计抽查，工程师切回 12 月 3 日的 Git 提交查看配置。

  ```sh
  git checkout $(git rev-list -1 --before="2026-12-03" main)
  ```

- **结果**：运行中动态改过的值、当时宿主的二进制版本以及外部规则脚本的实际哈希都不在 Git 里，还原不出当天真正生效的规则。

### 事故 7：轮换泄露密钥迫使全部服务重启

- **尝试**：合作支付网关密钥疑似泄露后，运维只能轮换密钥并滚动重启全部 Agent 服务。

  ```sh
  kubectl rollout restart deploy/settlement-agent deploy/support-bot
  ```

- **结果**：所有在线会话被迫中断，高峰期商户咨询全面停摆。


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

### 3.1 固化公司底线（`Project.limits`）、防篡改 Trail 与 Vault 后端（防止事故 1、事故 2、事故 5、事故 6、事故 7）

多团队共享平台最难平衡的是“团队自治”和“公司底线”。如果只发一份公共配置模板，结算团队随手就能把预算上限改大四倍（**事故 2**），客服团队也会为了图省事把结算库账号直接塞进环境变量（**事故 1**）；到了季度审计和密钥泄露时，普通 ELK 日志自证不了没被改过（**事故 5**），Git 历史还原不出当天生效的运行环境（**事故 6**），轮换密钥还得滚动重启全部在线服务（**事故 7**）。

平台治理工程师贤宇把这五条底线全部收口在公司级的 `plugness.yaml` 里，同时允许两个团队在各自的 `teams/` 目录下独立维护 Blueprint：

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

这份文件里有四层约束值得细看。第一，`domains` 把 `payments` 与 `support` 映射到各自目录，运行中一旦发生跨界工具调用，内核会直接以 `PLG-9009` 拦截（解决**事故 1**）。第二，`limits` 不是软性模板，而是 `validate` 阶段的硬性天花板：任何团队试图把 `task_usd` 改超 5 美元、放宽 `requires` 级别、超出 `net.allow` 范围，或是新建 Blueprint 时漏配预算，都会在构建快照前直接报错（解决**事故 2**），`deny_rules` 更是在全局层面封死了 `pg_dump`、`mysqldump` 这类原始导库命令。第三，`backends.trail` 接入了 WORM 哈希链存储并设置 5 年（1825 天）保留与脱敏存储，每次关键动作先落盘记账再执行，配合 Run Fingerprint 把快照 ID、宿主版本、扩展代码哈希与实测隔离级别一并固化（解决**事故 5**、**事故 6**）。第四，`backends.secret` 将密钥托管给 Vault，由 Credential Broker 在每次调用 Connector 前动态注入，轮换泄露密钥无需重启任何服务（解决**事故 7**）。

对于跨团队共性的风控策略，例如“工作日非工作时间的结算写入必须人工审批”，平台侧可以挂接带 `code_sha256` 校验的扩展规则统一收紧：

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

扩展规则只能收紧不能放宽，且每次运行的实际代码哈希都会写入 Run Fingerprint，审计时可以直接证明规则脚本从未被私自替换。

### 3.2 在团队目录内声明单向 Agent Link 与独立 Egress（防止事故 3）

在**事故 3**中，结算 Agent 与汇率 Agent 通过内部 HTTP 互相调用，服务网格只看到合法的 HTTP 200，完全察觉不到已经形成逻辑死循环。Plugness 在同一 Domain 内用显式的单向 `Agent Link` 和调用链深度检查取代自由互调。

结算团队在 `teams/payments/agents/` 下自主维护 `settlement` 与 `fx-rate`。其中 `settlement` 只允许单向调用 `fx-rate`，且 `max_depth: 2` 受公司级 `limits.link_depth: 2` 约束：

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

而 `fx-rate` 根本不声明 `links` 字段，意味着它只能响应汇率查询，绝不能反过来调用 `settlement` 或任何其他 Agent：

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

内核在每次 Link 转发时还会携带完整调用链，即便将来有人在白名单里误加了反向路径，只要检测到调用链里已经出现过 `settlement@payments` 或超过最大深度，也会立刻熔断，从根本上杜绝环路风暴。

同时，团队仍可在公司 `limits.net.allow` 的子集内为不同角色细分出口白名单，例如 `settle-net` 只放行结算内网与合作 PG 接口：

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

这样既保留了业务团队按需拆分服务的敏捷度，又确保所有出口域名和 L3 隔离要求始终落在公司底线之内。

### 3.3 用 Agent Hub 路由表规范跨 Domain 协作（防止事故 4）

跨越团队边界的协作不能再靠往公共 Slack 频道发自然语言消息（**事故 4**）。缺少固定 Schema 和投递保障的聊天消息，只要格式稍有偏差或对方短暂离线就会石沉大海。Plugness 用 `Agent Hub` 把跨 Domain 通信收口到一张确定性路由表里：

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

Hub 路由完全不经过模型转发，只按声明的 `from`、`to`、`types` 和 `cross_domain: true` 严格匹配。任何未登记的路径或不在允许列表里的消息类型（例如随手发的 `urgent`）都不会静默丢失，而是落入死信队列并记录拒收原因。与此同时，`max_payload_bytes: 16384` 与 `queue_limit: 500` 为跨团队通道加上了背压保护，避免客服高峰期的异常大包或突发流量直接拖垮结算团队的 Agent 池。

### 3.4 运行与结果

下面通过四个真实运营与合规场景，检验公司底线、跨团队路由、季度审计与应急轮换密钥的具体输出。

#### 第 1 步：结算团队试图调高预算被校验拦截

假设结算团队把 `payments-budget` 里的 `task_usd` 改成了 `"20"`，运行 `validate` 会立刻报错：

```sh
plugness --root . validate
```

```text
Configuration validation failed
teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
hint: lower the value or raise the limit in Project.spec.limits
```

报错信息直接指出越界文件、冲突数值以及 `plugness.yaml` 中设定上限的精确位置。结算团队必须找贤宇申请提高上限或者拆分任务，不可能悄悄绕过公司红线。同样地，如果新成员编写 Blueprint 时漏掉了 `budget` 或把 `requires.egress` 降成了 `L1`，校验阶段也会直接拦截：

```text
error  PLG-5102
Blueprint/refund-helper has no spec.budget, but limit spec.limits.budget.task_usd exists
error  PLG-5101
Blueprint/refund-helper spec.requires.egress = "L1" exceeds limit spec.limits.requires.egress = "L3"
```

#### 第 2 步：跨团队商户咨询与越界拦截

12 月 3 日，R 商户询问：“这周的结算为什么还没到账？”完整的跨团队协作日志如下：

```text
[support-bot@support] hub_send → settlement@payments  type question  route support-asks-settlement  ok
[settlement@payments] settle.get_status {merchant: M-20931}        allow
[settlement@payments] settle.get_hold_reason {merchant: M-20931}   allow
[settlement@payments] link → fx-rate@payments  chain [support-bot@support, settlement@payments]  depth 1  ok
[fx-rate@payments]    fx.get_rate {pair: USD/KRW}                  allow (egress api.fx-provider.example)
[settlement@payments] hub_send → support-bot@support  type submit   ok
[support-bot@support] draft: "因境外交易部分尚待汇率最终确认，结算已暂挂至 12 月 5 日。"
```

日志清晰展示了正常路径：客服通过 Hub 路由 `support-asks-settlement` 发起 `question`，结算 Agent 在自己的 Domain 内查询状态并通过 `depth 1` 的单向 Link 询问汇率，再以 `submit` 返回答复。

同一天，三类异常尝试都在内核边界被第一时间拦下。首先是客服 Agent 试图跨 Domain 直接读取结算库：

```text
[support-bot@support] settle.get_status  DENY  PLG-9009 domain_mismatch (support → payments)
```

其次是结算团队开发者试图让 `fx-rate` 反向调用 `settlement`：

```text
[fx-rate@payments] link → settlement@payments  DENY  not in link allowlist (fx-rate has no links)
                   (即便在白名单中：chain already contains settlement@payments → cycle rejected)
```

最后是格式不合规的 Hub 消息被送入死信队列（dead-letter queue），保留完整编号便于排查：

```text
[hub] message from support-bot@support type "urgent" → schema invalid (types) → dead-letter dl-0412
```

#### 第 3 步：内部审计核验哈希链、操作明细与运行指纹

2027 年 2 月，面对审计员尹佳蓝对 12 月 3 日答复的抽查，贤宇依次出示三项可加密验证的证据。

首先，校验 `payments` Domain 的 WORM 哈希链完整性，证明记录从未被事后修改或删减：

```sh
plugness trail verify --domain payments
```

```text
trail payments: 1284551 records, seq 1..1284551, head sha256:c03e…71fa
chain: ok
```

`chain: ok` 配合连续序号 `1..1284551` 与头部哈希，直接回应了“如何证明日志没被运维动过”的质疑。

其次，按任务 ID 调出当天实际发生的操作明细：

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

每一条记录都标注了精确时间戳、命中规则与当时生效的 `live_rev 41`，可以完整还原答复产生的每一步依据。

最后，按快照 ID 还原当天真实生效的配置与运行指纹：

```sh
plugness --json --domain payments read run_config --snapshot sha256:aa19…3e07
plugness --json --domain payments read effective_config --role settlement --snapshot sha256:aa19…3e07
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

以上仅摘录 `fingerprint` 部分。它把宿主二进制版本、扩展与 Connector 代码哈希、启动时的 Live revision 以及实测隔离级别（`FNC: L3`、`EGR: L3`、`POL: L2`）全部锁在了一起，尹佳蓝由此拿到了完整闭环的审计证据：“这条答复正是在这套规则、这份代码和这份配置下产生的，且记录未经篡改。”

#### 第 4 步：密钥泄露后的零停机应急处置

季度末，南宫善通报合作 PG 密钥疑似泄露。贤宇在不中断任何在线 Agent 会话的前提下完成了应急处置：

```text
[vault]  secret settle_db_ro, pg_partner rotated → v2
[broker] settle connector next call uses v2 (P1)          ← 无需重启
[live]   config_change rev 52 egress allow -= api.pg-partner.example  (tighten, P1)
[proxy]  api.pg-partner.example  403 (live rev 52)
```

在 Vault 完成密钥轮换后，Credential Broker 在下一次 Connector 调用（`P1`）便自动切到 `v2`；同时通过 Live Config 热收紧 Egress 白名单移除 `api.pg-partner.example`，代理层立刻返回 `403`。整个应急过程零重启、零中断，高峰期商户咨询照常运转。

## 4. 事故与防护方案一览

| 事故 | 防护配置 | 效果 |
| --- | --- | --- |
| 事故 1（账号共享击穿团队边界） | `Agent Domain` 隔离（`payments` / `support`） | 越界调用第一时间以 `PLG-9009` 拦截 |
| 事故 2（团队覆盖公司安全模板） | `Project.limits` 强校验上限 | 超限或漏配在 `validate` 阶段报 `PLG-5101`/`5102` |
| 事故 3（Agent 间环路调用暴涨） | 单向 `Agent Link` + `link_depth: 2` | 校验调用链并拒绝循环与超深调用 |
| 事故 4（跨团队咨询静默丢失） | `Agent Hub` 路由表 + 死信队列 | 确定性 Schema 路由，异常消息入死信可追溯 |
| 事故 5（日志无法自证防篡改） | WORM 哈希链 `Action Trail` + `trail verify` | 先记账再执行，提供加密级完整性证明 |
| 事故 6（Git 还原不出当天规则） | `Run Fingerprint` + `read --snapshot` | 精确还原当时快照、宿主、扩展哈希与实测级别 |
| 事故 7（轮换密钥须全员重启） | `Credential Broker`（Vault）+ Live Config Egress | 新密钥与出口封禁于 `P1` 生效，零停机处置 |

---

**下一步**：在 [Agent Ecosystem 使用指南](../ecosystem/README.md) 中查阅各功能的详细配置与行为，或返回 [案例研究目录](README.md)。
