# YAML 用户指南

> 语言: [English](../en/yaml.md) | [한국어](../ko/yaml.md) | **简体中文**

`plugness-iac` 负责解析项目本地的 Strict YAML 文件，执行 Pack 与分层合并，并将其编译为 Plugness 核心执行的统一规范 IR。本指南按层级 0 至层级 3 循序介绍配置编写方法。

```mermaid
flowchart LR
  Y["YAML 文件 (plugness.yaml, .plugness/)"] --> P["Strict 解析器"]
  P --> M["Pack 与分层合并"]
  M --> R["rules 简写展开"]
  R --> IR["规范 IR"]
```

编写层级 0–3 仅表示配置复杂度，与安全强制级别 L0–L3 相互独立。自动化测试直接编译校验的可执行原文位于 [docs/user/yaml.md](../user/yaml.md)。

## 准备工作

安装核心与 YAML 前端（如需与 Ontology 双向转换，请安装完整包 `plugness`）：

```sh
# Python (uv)
uv add "plugness-core[iac]"
# 含双前端: uv add plugness

# Node.js (npm)
npm i plugness-core plugness-iac
# 含双前端: npm i plugness
```

本地安装后请在下方命令前加上 `uv run` 或 `npx`。如需从源码构建，请参阅 [发布与验证流程](release.md)。

## 层级 0：从预设或两个文件开始

最快的上手方式是使用 7 种内置预设之一初始化新目录。以下命令会自动生成 `plugness.yaml`、基础 Blueprint 与 Pack 锁文件。

```sh
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate
plugness fmt --yes
plugness fmt --check
```

也可以手动创建两个最小文件。首先在项目根目录创建 `plugness.yaml`：

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

接着在 `.plugness/blueprints/worker.yaml` 中声明 Agent 角色：

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

`validate` 只校验 Schema 与核心契约。真实宿主安装与强制执行级别需通过 `plan` 和 `doctor --probe` 单独确认。`.plugness/packs.lock` 由核心负责维护。

## 层级 1：仅覆盖所需字段

您无需复制 Pack 默认值，只需在 `Blueprint.spec` 中列出需要覆盖的字段。项目配置会叠加在 Pack 配置之上，普通数组会整体替换上一层的值。

- **追加列表项**：支持的列表字段可使用 `$append` 与 `$prepend` 在既有项前后追加内容。
- **规则求值顺序**：Policy 规则按声明顺序求值，先匹配到的 `deny` 不会被后续规则推翻。
- **引用本地指令文件**：`instructions: file://instructions.md` 会直接读取项目根目录内的本地文件并嵌入 IR，不进行环境变量插值也不发起网络请求。如需以 `file://` 开头的普通文本，请使用字面块标量（`|-`）。

需要编辑器自动补全或查询错误码修复提示时，可运行以下命令：

```sh
# 将无远程 $ref 的本地 JSON Schema 导出至 .plugness/schema/
plugness schema export

# 查询任意错误码及其修复提示
plugness explain PLG-3104
```

## 层级 2：Policy、运维资源与 `rules:` 简写

将 Policy、Shield、Check、Budget、Egress、Routes、Operations、Watch 资源分别放入 `.plugness/<kind>/` 目录，并按 `metadata.name` 引用。每个资源文件都必须包含 `apiVersion`、`kind`、`metadata.name` 与 `spec`。

下面是禁止通过 `Bash` 执行 `curl` 的 `.plugness/policies/no-curl.yaml` 示例：

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: no-curl}
spec:
  rules:
    - id: block-curl
      tool: Bash
      match: {argv: [curl, "**"]}
      decide: deny
      reason: Network access is not part of this task.
```

YAML `rules:` 简写会确定性地展开为标准 IR 资源，可通过 `plugness explain --compile` 查看展开结果。注意显式 Policy 的 `match` 与 `rules:` 简写的 `when` 语法不同，请勿混用。

## 层级 3：格式化、冻结、校验与互转

配置稳定后，可以使用格式化、不可变镜像冻结与双向格式转换来保障项目可复现：

```sh
# 保留注释的同时规范键顺序与缩进
plugness fmt --check
plugness fmt --yes

# 冻结为内容寻址 Golden Image 并检测源码漂移
plugness freeze
plugness golden verify <golden-id>
plugness diff <golden-id-a> <golden-id-b>

# 将 YAML 项目转换为 Ontology 项目
plugness convert --to onto --out converted-onto
```

- **格式化与迁移**：`fmt --yes` 由核心带备份写入变更；升级 Schema 版本时使用 `plugness migrate --to plugness/v1alpha1`。
- **Golden Image 校验**：`freeze` 会打包解析后的 IR、Pack 内容、锁记录与宿主 manifest 版本。`golden verify` 一致时返回 `0`，源码漂移时返回 `10`。
- **双向转换**：`convert --to onto` 经由规范 IR 生成本体文件，并由 Ontology 前端重新编译校验快照一致后报告 `roundtrip_verified`。

应用到宿主前，请先审查计划与实测结果：

```sh
plugness plan --host codex
plugness doctor --probe --host codex
plugness apply --host codex --yes
```

## Strict YAML 限制

为确保确定性解析与有界内存占用，`plugness-iac` 强制执行以下约束：

- **规模上限**：单文件 1 MiB、项目总输入 16 MiB、最多 1,024 个文件、最多 2,048 个 IR 资源。
- **禁用语法**：锚点（`&`）、别名（`*`）、合并键（`<<`）、自定义标签以及重复键均被拒绝。
- **默认 Domain 处理**：省略 `Project.spec.default_domain` 时会自动推导唯一声明的 Domain；若需要无默认 Domain，请显式写为 `default_domain: null`。

## 下一步

- 7 种内置预设与 Codex 适配方法：[预设与示例](presets.md)
- 语法规则与分层合并详解：[YAML 语法与合并](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/zh-CN/syntax-and-merge.md)
- `plugness-iac` 完整文档：[Plugness-IaC README](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md)
