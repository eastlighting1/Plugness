# Ontology 用户指南

> 语言: [English](../en/ontology.md) | [한국어](../ko/ontology.md) | **简体中文**

`plugness-onto` 将项目本地的 Turtle 文件解析为真实的 RDF 图，执行 SHACL 形状校验、固定有界推理与类级策略落地，最终输出 Plugness 核心执行的统一规范 IR。它不是对 YAML 的简单包装。

```mermaid
flowchart LR
  T["Turtle 文件 (plugness.onto.ttl)"] --> S["SHACL 校验"]
  S --> I["有界推理"]
  I --> G["类级规则落地"]
  G --> IR["规范 IR"]
```

本指南按层级 0 至层级 3 循序介绍编写方式。编写层级 0–3 表示配置复杂度，与安全强制级别 L0–L3 相互独立。

## 准备工作

本体项目以项目根目录的 `plugness.onto.ttl` 为入口，`.plugness/onto/` 下的其他 Turtle 文件会自动加载。编译期间绝不发起远程 HTTP 请求。

安装核心与本体前端（如需与 YAML 双向转换，请安装完整包 `plugness`）：

```sh
# Python (uv)
uv add "plugness-core[onto]"
# 含双前端: uv add plugness

# Node.js (npm)
npm i plugness-core plugness-onto
# 含双前端: npm i plugness
```

本地安装后请在下方命令前加上 `uv run` 或 `npx`。如需从源码构建，请参阅 [发布与验证流程](release.md)。

## 层级 0：从预设或两个文件开始

最快的上手方式是从预设初始化项目骨架。以下命令会生成 `plugness.onto.ttl`、基础 Blueprint 与 Pack 锁文件。

```sh
plugness init --frontend onto --preset readonly
plugness pack lock
plugness validate
```

也可以手动创建两个文件。首先创建项目根目录的 `plugness.onto.ttl`：

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix ex: <https://example.org/guide#> .

ex:guide a plg:Project ;
    owl:imports <https://plugness.dev/onto/plg-tools> ;
    plg:use ( <plugness:pack/starter@1> ) .
```

接着在 `.plugness/onto/blueprints/worker.ttl` 中声明 Agent 角色：

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/guide#> .

ex:worker a plg:Blueprint ;
    plg:use ( <plugness:pack/readonly@1> ) ;
    plg:instructions "Read the project and report findings." .
```

资源名称从 IRI 本地名自动提取（例如 `ex:worker` → `worker`），遵循与 YAML 相同的小写命名规则。标准宿主工具来自内置模块 `https://plugness.dev/onto/plg-tools`。

## 层级 1：显式属性、集合与列表及本地导入

除了继承 Pack 默认值外，您可以在 Blueprint 中直接声明所需属性。

### 区分无序集合与有序列表

RDF 语法对无序**集合**和有序**列表**采用不同写法：

- **集合**通过重复同一谓词表示。例如 Blueprint 的工具集合顺序无关，因此重复书写 `plg:uses`；空集合记为 `rdf:nil`。
- **有序列表**使用括号包裹的 RDF 列表 `( ... )`。Pack 应用顺序（`plg:use`）与策略规则求值顺序（`plg:rulesOrdered`）必须使用有序列表；空列表记为 `( )`。

```turtle
ex:worker a plg:Blueprint ;
    plg:class "standard" ;
    plg:uses plg:Read ;
    plg:uses plg:Grep ;
    plg:fenceFs "read_only" ;
    plg:fenceShell "off" .
```

混用集合与列表，或对单值属性赋予冲突标量值，均会在编译阶段报错。

### 离线复用团队本地词表

Plugness 编译期绝不访问外部网络。如需在多个项目间离线共享词表文件，请在 `.plugness/onto/catalog.xml` 中建立虚拟 URI 与本地路径的映射：

```xml
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
  <uri name="https://example.org/team" uri="team.ttl"/>
</catalog>
```

目录映射的目标文件必须位于项目根目录内。未映射导入、远程地址、XML 实体及 DOCTYPE 声明均会被拒绝。

## 层级 2：策略规则与项目不变量

Policy 规则顺序敏感，因此需放入 `plg:rulesOrdered` 有序列表中。以下示例禁止通过 `Bash` 执行 `curl`：

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/project#> .

ex:no-curl a plg:Policy ;
    plg:rulesOrdered ( ex:block-curl ) .

ex:block-curl a plg:Rule ;
    plg:ruleId "block-curl" ;
    plg:appliesTo plg:Bash ;
    plg:match [ plg:argv ( "curl" "**" ) ] ;
    plg:decide plg:Deny ;
    plg:reason "Network access is not part of this task." .
```

您也可以针对“网络工具”或“写入工具”等**工具类**统一声明规则。编译时固定推理规则仅针对各 Blueprint 实际使用的工具展开落地，绝不会额外授予新工具。

如需在项目级启用内置安全不变量，请在 Project 资源上声明 `plg:enableInvariant`。例如启用 `https://plugness.dev/onto/invariant/secret-no-web` 后，任何同时拥有密钥和外网访问权限的 Blueprint 都会在校验阶段被拦截。

## 层级 3：Connector、冻结与 YAML 转换

私有 Connector 工具需声明为 `plg:ConnectorTool` 类型，通过 `plg:hasTool` 挂载并在 Blueprint 中以 `plg:uses` 引用；投影到规范 IR 时名称为 `<connector>.<tool>`。

配置就绪后，可随时冻结为不可变 Golden Image 或转换为 YAML 项目：

```sh
# 冻结并校验 Golden Image
plugness freeze
plugness golden verify <golden-id>

# 将 Ontology 项目转换为 YAML 项目
plugness convert --to yaml --out converted-yaml
```

`convert` 始终经由规范 IR 生成目标文件，并调用 YAML 前端重新编译，仅在快照 ID 完全一致时报告成功。

## 下一步

- 推导溯源、SPARQL 审计查询与不变量：[Ontology 推理、策略落地与审计查询](ontology-advanced.md)
- 与 YAML 语法的等价性对比：[等价性说明](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/zh-CN/parity.md)
- `plugness-onto` 完整文档：[Plugness-Onto README](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md)
