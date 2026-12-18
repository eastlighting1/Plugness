# Ontology 推理、策略落地与审计查询

> 语言: [English](../en/ontology-advanced.md) | [한국어](../ko/ontology-advanced.md) | **简体中文**

本指南介绍 `plugness-onto` 的推导溯源、只读 SPARQL 审计查询与项目不变量机制。`plugness-onto` 是只读检查可执行文件；`plugness-frontend-onto` 支持相同的检查命令，并在无参数启动时通过标准输入输出提供前端协议（FEP）服务。

```mermaid
flowchart LR
  G["源 RDF 图"] --> S["SHACL 形状校验"]
  S --> I["有界推理"]
  I --> V["规则落地与不变量"]
  V --> IR["规范 IR"]
  I --> Q["SPARQL 审计查询"]
```

请始终与当前核心和前端构建包对应的 `frontends.lock` 配套使用。

Python 与 npm 包不会把 `plugness-onto` 加入 `PATH`，因此无法通过 `uv run plugness-onto` 或 `npx plugness-onto` 运行。请使用 [Windows ZIP](https://github.com/eastlighting1/Plugness/releases)，或直接运行包内文件：Python 为 `.venv\Lib\site-packages\plugness\bin\plugness-onto.exe`，npm 为 `node_modules\plugness-onto\bin\plugness-onto.exe`。

## 解释有效值与推导链 (`explain`)

使用 `explain` 可以追踪任意有效值的来源及其完整推导链，直至附带文件与行号证据的源三元组：

```sh
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

- **策略落地规则**：显式 Policy 列表保持编写顺序，类目标规则仅按 Blueprint 实际使用的具体工具展开。生成的规则会公开全部 5 个确定性排序维度。
- **去重与级别增强**：语义相同的生成规则会去重并合并前提证据；推导出的强制级别仅在 `plg:levelBelow` 中严格高于显式声明时才增强。
- **协议输出隔离**：编译时会将单行推理指标写入 `stderr`，保持 `stdout` 协议 JSON 洁净。内置固定推理规则不可由项目修改。

## 只读 SPARQL 审计查询 (`query`)

运行只读 SPARQL 查询可审计编译图中的安全边界与工具可达性：

```sh
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT \
  --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" \
  --graph both --format csv
```

通过 `--graph` 选择查询目标图：

- `source`：仅查询项目文件中直接声明的源三元组。
- `inferred`：仅查询固定推理推导出的三元组。
- `both`：同时查询源三元组与推理三元组（默认值）。

可通过 `--file`、`--sparql` 或 `--name` 指定查询，并用 `--param ?var=<iri>` 或带引号字面量绑定参数。`--timeout` 限制在 1–60 秒并受工作进程截止时间监督；仅允许 `SELECT` 与 `ASK`，更新语句、远程数据集、`SERVICE` 与非确定性函数在求值前即被拒绝。

Node 与 Python 调用方通过 `ir.query`（`sparql`、`graph`、`limit`）执行同类查询，其中 FEP 的 `inferred` 对应 CLI 的 `both`。针对历史归档快照的 SPARQL 请求会返回 `historical_source_graph_unavailable`，绝不静默读取当前文件。

## 显式启用项目不变量

在 `Project` 资源上声明 `plg:enableInvariant` 即可启用内置安全不变量：

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .

<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

仅显式启用的不变量会在源图与推理图 SHACL 校验之后运行。错误级别不变量会中止编译，警告级别保持可见。

审计查询止步于形状校验之后，因此即使违反了不变量，依然可以对图进行审计。不变量仅用于校验，绝不修改图内容或授予 Policy 权限。

## 显式命令语法解析器

宿主适配器提取格式支持 `posix_command`、`powershell_command` 与 `cmd_command` 三种语法，均由受检宿主 manifest 显式声明，而非按操作系统猜测。

这些纯解析器在不执行命令的前提下仅接受有界字面简单命令；不支持的变量展开、复合命令或歧义引号均按默认拒绝或询问底线处理。

## 下一步

- 基础编写方法（层级 0–3）：[Ontology 用户指南](ontology.md)
- 全部 12 个内置审计查询及 IR 等价形式：[审计查询列表](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/audit-queries.md)
- 词汇、推理与不变量详解：[词汇、推理与不变量](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/vocabulary-and-invariants.md)
