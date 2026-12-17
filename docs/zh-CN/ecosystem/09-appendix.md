# 9. 附录

> 语言: [English](../../en/ecosystem/09-appendix.md) | [한국어](../../user/ecosystem/09-appendix.md) | **简体中文**

## A. 运行时变更总表

未列入本表的所有项均为**不可变**。运行期间尝试修改会报 PLG-9044，只能在下一次会话生效（P4）。变更等级与生效时机的定义见 [7.2](07-intervene-live.md#72-变更等级) 与 [7.3](07-intervene-live.md#73-生效时机)。

本表提取自 Schema 中的 `x-plugness-mutability` 与 `x-plugness-apply` 注解；若子字段与父字段等级相同，仅列出父字段。

| Kind | 键 | 等级 | 生效 |
|---|---|---|---|
| Blueprint | `spec.class` | 需审批 | P2 |
| Blueprint | `spec.delegate`、`spec.delegate[].tools` | 仅限收紧 | P1 |
| Blueprint | `spec.links.allow`、`spec.links.max_depth` | 仅限收紧 | P1 |
| Blueprint | `spec.web` | 仅限收紧 | P1 |
| Project | `spec.classes.<名称>.model`、`.effort` | 需审批 | P2 |
| Project | `spec.classes.<名称>.max_turns` | 仅限收紧 | P2 |
| Project | `spec.approvals.timeout`、`spec.approvals.grant_ttl` | 自由 | P1 |
| Policy | `spec.rules` | 仅限收紧 | P1 |
| Shield | `spec.input.patterns`、`.max_bytes`、`.allowed_mime` | 仅限收紧 | P1 |
| Shield | `spec.input.classifier.flag_threshold`、`.block_threshold` | 仅限收紧 | P1 |
| Shield | `spec.output.pii.patterns`、`spec.output.allowed_paths` | 仅限收紧 | P1 |
| Shield | `spec.on_flag` | 仅限收紧 | P1 |
| Egress | `spec.allow`、`spec.allow_ip`、`spec.ports` | 仅限收紧 | P1 |
| Egress | `spec.max_request_bytes`、`spec.max_response_bytes` | 仅限收紧 | P1 |
| Connector | `spec.tools[名称].returns`、`.max_bytes`（SQL 另含 `.max_rows`） | 仅限收紧 | P1 |
| Check | `spec.retries`、`spec.no_progress.same_call`、`spec.no_progress.idle_turns` | 仅限收紧 | P1 |
| Budget | `spec.limits`（`session_usd`·`task_usd`·`day_usd`·`domain_usd`） | 需审批 | P2 |
| Cache | `spec.ttl` | 自由 | P3 |
| Operations | `spec.dispatch.max_concurrent` | 自由 | P3 |
| Operations | `spec.scale` 全部（`k`、`max`、`interval`、`idle_timeout`、`retries.*`） | 自由 | P3 |
| Routes | `spec.intent` 全部 | 自由 | P3 |
| Routes | `spec.hub` 全部（`routes`、`max_payload_bytes`、`queue_limit`） | 自由 | P3 |
| Watch | `spec.alarms[].threshold` | 自由 | P3 |
| （保留键） | `control.stop` | — | P1 |
| （保留键） | `control.pause`、`control.steer` | — | P2 |
| （保留键） | `control.class` | 需审批（升级时） | P2 |

常被误以为可变的不可变项：Blueprint 的 `tools`、`fence`、`instructions`、`knowledge`、`shared`、`handle`、`domains`；Brief；Connector Schema；Knowledge 数据源；`dispatch.lease` 与 `heartbeat`；Budget 单价表；Watch 指标目录；Hub 消息 Schema；Workcell 模式；`retention`；Backend。

## 常见错误码

完整说明可通过 `plugness explain PLG-nnnn` 查询。下表汇总了本手册涉及的所有错误码。

### 配置校验（`validate`·`plan`）

| 错误码 | 含义 | 处理方式 |
|---|---|---|
| PLG-1007 | 非法路径（如 kind 目录下存在子目录） | kind 目录内仅放置 `.yaml` 文件 |
| PLG-3105 | 缺少必填键（如 Connector 输入属性缺少 `type`） | 补齐缺失键 |
| PLG-4001 | 引用的资源不存在 | 检查拼写或是否遗漏 `include` |
| PLG-4005 / 4006 | Connector 密钥未在 Blueprint 中映射 / Backend 中不存在 | 补全 `secrets` 映射并注册密钥 |
| PLG-4007 | Watch 告警引用的指标不在目录中 | 核对指标名 |
| PLG-5003 | 针对同一目标存在冲突规则 | 梳理并消除冲突 |
| PLG-5101 / 5102 | 超出 `Project.limits` / 省略了受限字段 | 将值调回上限内，或显式声明 |
| PLG-6001 | `fs: read_only` 但包含写入工具 | 移除写入工具或调整 Fence |
| PLG-6002 | 工具名包含通配符 | 改为精确工具名 |
| PLG-6003 | 被前置规则遮蔽而永远不会触发的规则 | 调整规则顺序 |
| PLG-6004 | 无条件放行 Shell 工具所有命令的规则 | 增加 `argv` 匹配条件 |
| PLG-6005 | 检测到疑似明文密钥 | 改用 `secret://` 引用 |
| PLG-6006 | Agent Link 存在环路 | 梳理 Link 方向消除环路 |
| PLG-6007 | Connector 工具接收自由 SQL 或命令 | 将输入限定为参数化字段 |
| PLG-6008 | Blueprint 要求级别低于 Project | 提高要求级别 |
| PLG-6010 | 开启 `web: on` 但未引用 `egress` | 关联 Egress 资源 |
| PLG-6011 | 不同 Domain 的路径重叠 | 拆分路径使其互不重叠 |
| PLG-6012 | 列出了 Shell 工具但 `shell: off` | 保持两者一致 |
| PLG-6013 | 条件引用了工具不存在的输入字段 | 核对 `arg` pointer |
| PLG-6014 | 写入工具缺少 `idempotency` 或 `status`（警告） | `http` 与 `sql` 请补齐声明。Command Connector 没有声明手段，请设为 `ask` |
| PLG-6015 | Handle 重复或格式错误 | 修正 Handle |
| PLG-6016 | Class 所用模型在 Budget 中缺少单价 | 在 `pricing.models` 中补充 |
| PLG-6017 | Brief 变量未声明 | 在 `variables`（`required`/`optional`）中声明 |
| PLG-6018 | Egress `allow` 中填写了 IP 地址 | 移至 `allow_ip` |
| PLG-6019 | `lease` 短于 `heartbeat` 的 3 倍 | 调大 `lease` |
| PLG-6020 | 启用缓存的 Blueprint 非只读角色 | 移除缓存或改为只读 |
| PLG-6021 | Extension 未配置 `code_sha256`（警告）/ 与实际代码不一致（错误） | 确认代码并锁定哈希 |
| PLG-6022 | 定义了多个 Operations 或 Watch | 合并为单个资源 |
| PLG-6023 | 委派表中的工具不在目标 Blueprint 内 | 与目标 `tools` 保持一致 |
| PLG-6024 | 使用 `vector`·`hybrid` 检索但未配置索引 Backend | 改用 `keyword` 或接入 Backend |
| PLG-6025 | 使用 Shield 分类器但未配置 Backend | 接入 `backends.classifier` |
| PLG-6026 | `fence.fs: paths` 超出项目范围 | 修正路径 |
| PLG-6028 | 无委派表却手写了委派工具 | 不要手写 `plugness_*` 工具 |
| PLG-6029 | 告警 `window` 短于评估周期 60 秒（警告） | 调大 `window` |
| PLG-6030 | 系统提示词固定前缀中混入动态值 | 将动态值移至 Brief |

### 运行时判定

| 错误码 | 含义 | 处理方式 |
|---|---|---|
| PLG-9003 | 快照生成后配置发生变更 | 重新执行 `plugness apply` |
| PLG-9004 | Live Config 损坏，所有调用被拒绝 | 从历史日志恢复 |
| PLG-9005 | 判定写入审计失败，拒绝执行 | 检查 Trail 存储 |
| PLG-9006 | Extension 超时或报错，拒绝执行 | 修复 Extension |
| PLG-9007 | 未命中任何规则，默认拒绝 | 添加对应允许规则 |
| PLG-9008 | 实测级别低于要求级别，全部拒绝 | 修复失效的控制 |
| PLG-9009 | 请求 Domain 与目标 Domain 不一致 | 检查路由表 |
| PLG-9013 | 工具 Schema 与锁定版本不一致 | 核对 MCP 服务版本后重新 `apply` |
| PLG-9014 | 审批超时，自动拒绝 | 重新发起请求 |
| PLG-9016 / 9017 / 9018 | 超出 Tool Port / 超出 Fence / 公网关闭 | 检查 Blueprint |
| PLG-9019 | 目标不在委派表中 | 检查 `delegate` |
| PLG-9021 / 9022 | 无法确定 Domain / 写入缺少 Domain | 显式指定 `--domain` |
| PLG-9023 | 运行中启动基线值被改动 | 启动新会话 |
| PLG-9024–9026 | Handle 映射冲突 / 已被占用 / 未知 Handle | 检查 Handle 状态 |
| PLG-9027 / 9052 | 委派超出委派者权限或预算 | 缩小范围或预算 |
| PLG-9028–9030 | Connector 输入不合 Schema / 超时 / 获取密钥失败 | 检查 Connector |
| PLG-9031 | Hub 队列已满 | 检查接收端消费情况 |
| PLG-9032–9036 | Shield 分类器故障 / 输入拦截 / 扫描器故障 / 输出持续违规 / 内容不稳定 | 检查 Shield 配置与结果 |

### 运维·干预·恢复

| 错误码 | 含义 |
|---|---|
| PLG-9037 | Trail 哈希链断裂 |
| PLG-9038 / 9039 / 9040 | 未知控制命令 / 未授权签发者 / 当前状态不可执行 |
| PLG-9041 / 9042 / 9043 | 审批请求不存在 / 已裁决 / 无审批权限 |
| PLG-9044 / 9045 / 9046 | Live：不可变项 / 放宽超基线 / 缺少审批 ID |
| PLG-9047 / 9048 | Live 加锁超时 / 写入失败 |
| PLG-9049 | 缺少运维人员令牌 |
| PLG-9050 | 目标会话已结束 |
| PLG-9051 | 用量记录失败 |
| PLG-9053–9056 | Reader：不存在 / 配置错误 / 无权限 / 内部故障 |
| PLG-9058 | Ledger 状态迁移被拒 |
| PLG-9059 | 旧 Main Agent 的延迟请求 |
| PLG-9060 | Run Fingerprint 计算失败 |
| PLG-9061 | 认领失败（触及并发或预算上限） |
| PLG-9063 | 会话结束时保存产物失败，保留 Workcell |
| PLG-9065 | 守护进程启动恢复失败 |
| PLG-9066 / 9067 | 恢复被拒：缺少会话 ID / Blueprint 哈希已变更 |
| PLG-9068 | 超出 Steering 数量或长度上限 |
| PLG-9069 / 9070 / 9071 | Artifact 键名违规 / 校验和不匹配 / 禁止覆盖 |
| PLG-9072 | 拒绝删除被活跃会话锁定的 Knowledge 版本 |
| PLG-9073 | 共享笔记哈希链断裂 |

## C. Agent 自动获得的 Plugness 工具

无需在 Blueprint 的 `tools` 中声明，Plugness 会按条件自动挂载；手动写入反而会报错。

| 工具 | 挂载条件 | 作用 |
|---|---|---|
| `plugness_read` | 始终 | 查询自身生效配置（Reader） |
| `plugness_status` | 始终 | 查询自身及子任务的 Ledger 状态 |
| `plugness_hub_send` | 始终 | 经由 Hub 发送消息（仅放行路由表允许的路径） |
| `plugness_report_done` | 绑定任务的 Sub-agent 会话 | 上报任务完成 |
| `plugness_knowledge_search` | 配置了 `knowledge` | 检索 Knowledge Index |
| `plugness_note_append` | 配置了 `shared.notes` | 向共享笔记追加内容 |
| `plugness_delegate`、`plugness_collect`、`plugness_accept`、`plugness_request_changes`、`plugness_cancel` | Main Agent（配置了 `delegate` 表） | 任务委派与验收 |
| `plugness_control` | Main Agent | 暂停、恢复子会话并下达指令。仅当 `control.issuers` 中包含 `main_agent` 时才会被接受 |
| `plugness_link` | 配置了 `links.allow` | 调用其他 Agent 并取得回答 |

Connector 工具的命名格式为 `<connector>.<tool>`（如 `orders.issue_refund`）。

## D. 文件布局

```text
project/
├─ plugness.yaml                    Project（仅一个）
├─ .plugness/
│  ├─ blueprints/   policies/   shields/   briefs/   checks/
│  ├─ connectors/   egress/     routes/    budgets/  operations/
│  ├─ knowledge/    caches/     watch/                 ← 13 个 kind 目录自动加载
│  ├─ extensions/                                      ← 通过 include 引入
│  ├─ live/                                            ← Live Config（不入 git）
│  └─ state/                                           ← Ledger·Trail 等运行态数据（不入 git）
├─ plugness_ext/<名称>/                                ← Extension 代码（code_sha256 计算范围）
└─ teams/<团队>/agents/                                ← 其余位置通过 include 引入
```

- kind 目录内只能放 `.yaml` 文件，建子目录会报 PLG-1007。
- 放在其余位置的文件必须列入 `spec.include` 才会被加载，否则会**静默忽略而不报错**。
- 切勿将 `extension.yaml` 等声明文件放入 `plugness_ext/<名称>/` 目录内，否则会被计入代码哈希。

## E. 命令速查

| 领域 | 命令 |
|---|---|
| 配置 | `validate`、`plan`、`doctor`、`apply`、`drift`、`explain`、`diff` |
| 运行 | `run <blueprint> --brief <file>`、`run --resume <session>`、`serve`（见 [6.0](06-run-many-agents.md#60-启动常驻服务)、[8.6](08-audit-and-recover.md#86-从中断中继续)） |
| 查询 | `read list·role·effective_config·provenance·diagnostics·run_config` |
| 任务 | `task submit·delegate·collect·accept·changes·cancel`、`ledger ls·show` |
| 干预 | `live get·set·history`、`control stop·pause·resume·steer·change-class`、`approve`、`deny` |
| 连接 | `hub send`、`knowledge build·search`、`backend test` |
| 审计 | `trail verify·query·replay`、`watch` |
