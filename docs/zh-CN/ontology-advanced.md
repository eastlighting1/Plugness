# Ontology 推理、策略落地与审计查询

> 语言: [English](../en/ontology-advanced.md) | [한국어](../ko/ontology-advanced.md) | **简体中文**

请使用与当前核心和前端构建包匹配的 `frontends.lock`。`plugness-onto` 是只读检查可执行文件；`plugness-frontend-onto` 同样支持这些检查命令，并在无参数启动时通过标准输入输出提供前端协议（FEP）服务。

```mermaid
flowchart LR
  G["源 RDF 图"] --> S["SHACL 形状校验"]
  S --> I["有界推理"]
  I --> V["规则落地与不变量"]
  V --> IR["规范 IR"]
  I --> Q["SPARQL 审计 (source, inferred, both)"]
```

## 解释有效值与推导链 (`explain`)

```sh
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

`explain` 会报告值来源（origin）以及直到断言三元组（附带文件与行号证据）的完整推导链。生成的 Policy 规则公开其五个确定性排序维度；显式 Policy 列表保持编写顺序，类目标规则则按 Blueprint 实际使用的具体工具展开。

语义相同的生成规则会去重并合并前提证据；推导出的强制级别仅在 `plg:levelBelow` 中严格高于显式声明时才增强。编译时会将单行推理指标写入 `stderr`，确保 `stdout` 的协议 JSON 洁净，且内置固定推理规则不可由项目篡改。

## 运行只读 SPARQL 审计查询 (`query`)

```sh
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" --graph both --format csv
```

CLI 图范围支持 `source`、`inferred`（仅推导三元组）与 `both`（默认）。您可通过 `--file`、`--sparql` 或 `--name` 选择查询，并使用 `--param ?var=<iri>` 或带引号字面量传入绑定参数。`--timeout` 限制在 1–60 秒并受隔离工作进程截止时间监督；仅允许 `SELECT` 与 `ASK`，更新语句、远程数据集、`SERVICE` 与非确定性函数在求值前即被拒绝。

Node/Python 调用方使用 `ir.query`（`sparql`、`graph`、`limit`），其中 FEP 的 `inferred` 对应 CLI 的 `both`。针对历史归档快照的显式 SPARQL 请求会返回 `historical_source_graph_unavailable`，绝不静默读取当前项目文件。全部 12 个内置审计问题及其 IR 等价形式请参阅 [`plugness-onto/docs/zh-CN/audit-queries.md`](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/audit-queries.md)。

## 显式启用项目不变量

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .

<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

仅在 `Project` 上显式启用的不变量会在源图与推理图 SHACL 校验之后运行。错误级别不变量会中止编译，警告级别保持可见；审计查询停在形状校验之后，因此即使违反了已启用的不变量仍可对图进行审计。不变量绝不修改图内容，也不授予任何 Policy 权限。

## 显式命令语法解析器

宿主适配器提取格式支持 `posix_command`、`powershell_command` 与 `cmd_command`，均由受检宿主 manifest 显式声明而非按操作系统猜测。这些纯解析器在不执行命令的前提下仅接受有界字面简单命令；不支持的展开、复合命令或歧义引号均按默认拒绝/询问底线处理。
