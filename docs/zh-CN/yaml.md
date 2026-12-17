# YAML 用户指南

> 语言: [English](../en/yaml.md) | [한국어](../ko/yaml.md) | **简体中文**

本指南介绍如何使用 YAML 前端（`plugness-iac`）与 `plugness` CLI 编写配置。编写层级 0–3 仅表示配置复杂度，与安全强制级别 `L0`–`L3` 相互独立。

```mermaid
flowchart LR
  Y["YAML 文件 (plugness.yaml, .plugness/)"] --> P["Strict 解析器"]
  P --> M["Pack 与分层合并"]
  M --> R["rules: 简写展开"]
  R --> IR["规范 IR"]
```

前端专项说明请参阅 [`plugness-iac/README.zh-CN.md`](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md) 与 [Pack 与预设参考](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/zh-CN/packs-and-presets.md)。

## 准备工作

请使用同一构建包中的 `plugness` 核心、`plugness-frontend-yaml`、`plugness-frontend-onto`、经过哈希校验的 `frontends.lock` 以及宿主 manifest。

在仓库根目录构建本地开发 bundle：

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

## 层级 0：从两个文件或预设开始

创建 `plugness.yaml`：

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

创建 `.plugness/blueprints/worker.yaml`：

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

也可以使用 7 种内置预设之一（`starter`、`readonly`、`code-worker`、`reviewer`、`net-closed`、`shield-basic`、`multi-agent`）初始化新目录：

```sh
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate
plugness fmt --check
```

`validate` 检查 Schema 与核心契约；真实宿主安装与强制执行级别需通过 `plan` 和 `doctor --probe` 单独验证。`.plugness/packs.lock` 由核心管理，前端仅返回文件变更计划而不直接写盘。

## 层级 1：仅覆盖所需字段

在 `Blueprint.spec` 中显式指定字段，例如 `class: standard`、`tools: [Read]`、`fence: {fs: read_only, shell: "off"}`。项目值会叠加在 Pack 值之上；普通数组为整表替换，支持的列表字段可使用 `$append` 与 `$prepend`。Policy 规则顺序敏感，先匹配到的 `deny` 不会被后续规则推翻。

使用 `instructions: file://instructions.md` 可从项目根目录读取本地文件并嵌入 IR，期间不进行环境变量插值也不发起网络请求；若需字面值以 `file://` 开头，请使用字面块标量（`|-`）。运行 `plugness schema export` 可将无远程 `$ref` 的编辑器 JSON Schema 导出至 `.plugness/schema/`。任何未知字段都会附带位置、错误码与修复提示报错，使用 `plugness explain PLG-3104` 即可查询错误码说明。

## 层级 2：Policy、运维资源与 `rules:` 简写

将 `Policy`、`Shield`、`Check`、`Budget`、`Egress`、`Routes`、`Operations`、`Watch` 分别放入 `.plugness/<kind>/` 目录并按 `metadata.name` 引用。每个资源均需包含 `apiVersion`、`kind`、`metadata.name` 和 `spec`。

`.plugness/policies/no-curl.yaml` 示例：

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

YAML `rules:` 简写会确定性地展开为标准 IR 资源（`Policy`、`Check`、`Brief`、`Shield`、`Watch` 及 Blueprint 字段），可通过 `plugness explain --compile` 查看展开结果。注意显式 Policy 的 `match` 与 `rules:` 简写的 `when` 语法不同。

## 层级 3：格式化、冻结、校验与互转

```sh
plugness fmt --check
plugness fmt --yes
plugness migrate --to plugness/v1alpha1
plugness freeze
plugness golden verify <golden-id>
plugness diff <golden-id-a> <golden-id-b>
plugness convert --to onto --out converted-onto
```

`fmt` 在保留注释的同时规范键顺序、引号与缩进；`fmt --yes` 由核心带备份写入。

`freeze` 将解析后的 IR、所用 Pack 内容、锁文件记录与宿主 manifest 版本打包为内容寻址的 Golden Image。`golden verify` 一致时返回 `0`，源码漂移时返回 `10`。

`convert --to onto` 经由 IR 生成展开后的本体文件，并调用 Ontology 前端重新编译校验快照一致后报告 `roundtrip_verified`。应用到宿主前，请先审查 `plugness plan --host codex`（或 `claude`），运行 `doctor --probe` 实测，再显式执行 `apply --yes`。

## Strict YAML 限制

为确保确定性解析与有界内存占用，`plugness-iac` 对输入规模施加了严格上限：单文件 1 MiB、项目总输入 16 MiB、最多 1,024 个文件以及 2,048 个 IR 资源。锚点（`&`）、别名（`*`）、合并键（`<<`）、自定义标签（tag）以及重复键等容易产生歧义的 YAML 特性均被禁用。

省略 `Project.spec.default_domain` 时，前端会自动推导唯一声明的 Domain。如果确实需要无默认 Domain，请显式写为 `default_domain: null`，该编写期标记会在生成 IR 前自动移除。
