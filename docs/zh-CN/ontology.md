# Ontology 用户指南

> 语言: [English](../en/ontology.md) | [한국어](../ko/ontology.md) | **简体中文**

Ontology 前端（`plugness-onto`）将项目本地的 Turtle 文件解析为真实的 RDF 图，经由 SHACL 形状校验、固定有界推理与类级策略落地（grounding）生成统一的规范中间表示（IR），而非 YAML 的简单包装。编写层级 0–3 与安全强制级别 `L0`–`L3` 相互独立。

```mermaid
flowchart LR
  T["Turtle 文件 (plugness.onto.ttl)"] --> S["SHACL 校验"]
  S --> I["有界推理"]
  I --> G["类级规则落地"]
  G --> IR["规范 IR"]
```

关于推理解释、SPARQL 审计查询与不变量，请参阅 [Ontology 推理、策略落地与审计查询](ontology-advanced.md)。前端专项说明见 [`plugness-onto/README.zh-CN.md`](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md)。

## 准备工作

请使用同一构建包中的 `plugness` 核心、`plugness-frontend-yaml`、`plugness-frontend-onto`、经过哈希校验的 `frontends.lock` 与宿主 manifest。入口文件为 `plugness.onto.ttl`，`.plugness/onto/` 下的其他 Turtle 文件会自动加载。编译期绝不发起远程 HTTP 拉取。

在仓库根目录构建本地开发 bundle：

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

## 层级 0：从两个文件或预设开始

`plugness.onto.ttl`：

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix ex: <https://example.org/guide#> .

ex:guide a plg:Project ;
    owl:imports <https://plugness.dev/onto/plg-tools> ;
    plg:use ( <plugness:pack/starter@1> ) .
```

`.plugness/onto/blueprints/worker.ttl`：

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/guide#> .

ex:worker a plg:Blueprint ;
    plg:use ( <plugness:pack/readonly@1> ) ;
    plg:instructions "Read the project and report findings." .
```

也可以使用预设初始化，或从已有 YAML 项目转换：

```sh
plugness init --frontend onto --preset readonly
plugness pack lock
plugness validate
```

资源名称取自 IRI 本地名，遵循与 YAML 相同的小写 `Name` 规则。标准宿主工具从内置模块 `https://plugness.dev/onto/plg-tools` 导入。

## 层级 1：显式属性、集合与列表区分及本地导入

在 Blueprint 上声明属性，例如 `plg:class "standard"`、`plg:uses plg:Read`、`plg:fenceFs "read_only"`、`plg:fenceShell "off"`。RDF 语法严格区分无序集合与有序列表：**集合（Set）**使用重复谓词（例如重复 `plg:uses`，空集合为 `rdf:nil`），**有序列表（List）**使用 RDF 列表 `( ... )`（空列表为 `( )`）。混用两种写法或对单值标量属性赋予冲突值都会导致编译失败。`plg:use` 同样是有序 Pack/Profile 列表，在项目声明之前应用。

如需在离线环境下复用本地词表，请在 `.plugness/onto/catalog.xml` 中登记本地本体导入：

```xml
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
  <uri name="https://example.org/team" uri="team.ttl"/>
</catalog>
```

目录目标必须位于项目根目录内。未映射导入、远程目标、XML 实体及 DOCTYPE 声明均会被拒绝。

## 层级 2：工具类、类级 Policy 规则与不变量

可为工具个体赋予标准工具层级类型并声明类级规则。固定推理规则仅针对 Blueprint 实际使用的工具展开落地，并按优先级、严格度、特异性、规则 IRI 与工具名确定性排序。类级规则不会授予新工具。

显式有序 Policy 示例：

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/project#> .

ex:no-curl a plg:Policy ; plg:rulesOrdered ( ex:block-curl ) .
ex:block-curl a plg:Rule ;
    plg:ruleId "block-curl" ;
    plg:appliesTo plg:Bash ;
    plg:match [ plg:argv ( "curl" "**" ) ] ;
    plg:decide plg:Deny ;
    plg:reason "Network access is not part of this task." .
```

通过 `plg:enableInvariant` 显式启用内置项目不变量（例如 `https://plugness.dev/onto/invariant/secret-no-web`）。不变量仅用于加强编译期诊断，不会放宽形状校验或授予额外权限。

## 层级 3：Connector、冻结与双向转换

Connector 工具是类型为 `plg:ConnectorTool` 的 RDF 节点，通过 `plg:hasTool` 挂载并由 Blueprint 以 `plg:uses` 引用；投影到 IR 时名称为 `<connector>.<tool>`。

```sh
plugness freeze
plugness golden verify <golden-id>
plugness convert --to yaml --out converted-yaml
```

导出时，`export` 会将全部 15 种资源以展开后的具体形式输出（`tools.ttl`、`plugness.onto.ttl` 及各类型子目录），不反向猜测原始 Pack 或类抽象。双向转换始终经由规范 IR 并由目标前端重新编译校验一致后报告 `roundtrip_verified`。语法等价性说明请参阅 [等价性说明](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/parity.md)。
