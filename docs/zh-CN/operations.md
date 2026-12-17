# 运维、交接与恢复指南

> 语言: [English](../en/operations.md) | [한국어](../ko/operations.md) | **简体中文**

请确保 `plugness` 可执行文件、两个前端二进制、`frontends.lock` 与 host manifest 来自同一构建包（bundle）。在项目根目录运行命令或通过 `--root` 指定目录；多 Domain 项目需传 `--domain`。`--json` 返回与 IPC 和语言绑定一致的统一响应信封。

```mermaid
flowchart LR
  P["计划 (plan --host)"] --> B["实测 (doctor --probe)"]
  B --> A["应用 (apply --yes)"]
  A --> M["监控 (drift, watch)"]
  M --> R["恢复 (ledger, trail, resume)"]
```

完整命令与资源字段请参阅 [CLI 与 Schema 参考](../reference/cli-and-schema.md)。

## 1. 计划、实测与应用

修改宿主配置前，先运行 `plugness doctor --json` 并保存 `plugness plan --host codex` 或 `plugness plan --host claude` 的输出。计划结果中，**Required** 表示配置声明的最低强制级别，**Achievable** 表示所选宿主契约可提供的级别。

声明本身不等于实测通过，因此请运行 `plugness doctor --probe --host HOST --require L2` 验证该宿主版本与配置下的真实拦截行为，并将 `measured` 记录连同二进制、manifest 与配置指纹一并保存。若实测结果为 `failed` 或 `unknown`，切勿降低要求级别绕过，而应执行对应控制项的修复闭环方案。仅在 `plan` 与 `probe` 均通过后执行 `plugness apply --host HOST --yes`，并通过 `plugness drift` 持续检查受管文件漂移。需要注意的是，`on_unavailable: reject_assignment` 导致的拒绝属于预期的默认拒绝（fail-closed）行为，而非执行成功。

## 2. Knowledge 索引版本

在 `.plugness/knowledge/*.yaml` 中使用项目相对路径声明 `Knowledge` 资源：

```yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: manuals}
spec:
  sources:
    - id: manuals
      paths: ["docs/**/*.md"]
```

使用 `plugness knowledge build manuals` 构建索引，使用 `plugness knowledge search "deployment" -k 5` 检索（可通过 `--index-version VERSION` 指定历史版本）。运行中的会话会保持其锁定的索引版本，重建索引不会替换活跃会话正在使用的版本。缺失或构建失败的索引会直接报错（默认拒绝），绝不返回空成功结果，且所有检索内容在进入 Agent 前都必须经过会话的 Input Shield。

## 3. 指标与告警（Watch）

使用 `plugness watch --name plugness.queue.length --window 15m` 查询指标与告警状态（可多次指定 `--name`）。守护进程独立于请求工作线程运行 Watch；OTLP 导出默认关闭且按需启用，导出失败仅在本地缓存样本，绝不影响任何安全裁决。

告警与导出只在 `plugness serve` 运行期间生效，并沿用 `serve` 启动时加载的配置。仅构建索引或读取配置不会激活 Watch 规则。

## 4. 网络、Egress 与私有 Connector

如需受控地开放外部网络访问，请通过 `Blueprint.spec.egress` 引用 Egress 资源并启用 `web: on`。会话启动时由框架托管回环代理，且仅将代理凭据注入宿主启动环境。仅凭 HTTP 代理不能证明操作系统级隔离，防直连绕过仍需实测宿主沙箱级别支撑。

私有系统集成在 `Connector` 资源中声明，并在 `Blueprint.spec.tools` 中以精确名称 `<connector>.<tool>` 授权（不存在 `Blueprint.spec.connectors` 字段）。网关负责校验固定 Schema、执行 Policy 与 Live Config 约束、运行固定模板并通过 Input Shield 过滤输出。切勿将固定端点或查询模板替换为任意自由 URL 或 SQL 输入。

写操作使用幂等键，既可以显式提供，也可以由 Domain、任务、工具、输入摘要与调用序号持久化生成。若写操作结果不确定，任务进入对账（reconciliation）状态；此时应使用声明的状态查询来确认结果，切勿换新幂等键重复写入。

## 5. 凭据与输出交付

`Blueprint.spec.secrets` 将连接器名称映射到 `secret://name` 引用。Credential Broker 仅在调用时解析密钥，并在返回与审计数据中脱敏。文件型密钥存储必须位于 Workcell 与共享存储之外的私密路径；密钥缺失时直接失败，不做回退。

Output Shield 在产物交付前运行。扫描器报错、检出密钥/PII 或存在未授权路径变更时，即使输出符合 Schema 也会阻断交付。

## 6. 故障排查与恢复

排查故障时建议按以下顺序定位：

1. 查看任务状态与等待原因：`plugness ledger show TASK`
2. 追踪裁决序列：`plugness trail query --domain DOMAIN --task TASK`
3. 校验哈希链完整性：`plugness trail verify --domain DOMAIN`
4. 定位规则或错误原因：`plugness explain --rule RULE --session SESSION` 与 `plugness explain PLG-nnnn`

恢复过程中，**严禁篡改受损的 Action Trail** 以强行通过校验；应与最后一个可信外部 head 对比，并在恢复前保留原始证据。保留会话的快照、Run Fingerprint、宿主与 Brief 摘要，即可准确重建当时的执行配置。

使用 `plugness run --resume SESSION` 继续中断的会话。`waiting` 不是失败，解决括号中的原因（`approval`、`input`、`budget_exhausted`、`paused`）后任务即会恢复。预算等待在审批调整预算后恢复；审批请求在核对请求 ID 与原因后通过 `plugness approve` 或 `plugness deny` 处理。

异常终止后，残留的 Knowledge pin 会被保守保留。切勿手动删除使用中的快照、Workcell、SQLite 数据库或锁文件，应先确认进程退出与归属，再按保留策略清理。可通过 `plugness backend test index|metrics|secret|scanner` 在隔离临时目录中验证内置后端适配器；生产构建包默认禁用故障注入（可通过 `doctor --json` 核查）。

## 7. 可复现验证与发布门禁

运行 `pwsh -File tools/product-tests/test-m7-demo.ps1 -Bundle BUNDLE` 可在 synthetic fake-host 生命周期中端到端验证 YAML 与 Ontology 前端（快照等价、Brief 注入与压缩后重注入、Output Check、验收及 Trail 校验）。合成观测不能替代真实宿主实测。

真实宿主 G0 实测、模型评测（`eval/`）、长时 Fuzz 与性能门禁均需独立执行证据并记录在验收台账（`tracking/M7-ACCEPTANCE.md`）中；未执行项保持 `not_run`，绝不视作零失败。
