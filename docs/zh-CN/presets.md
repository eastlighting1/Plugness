# 预设与示例

> 语言: [English](../en/presets.md) | [한국어](../ko/presets.md) | **简体中文**

创建新目录后，运行 `plugness --root DIRECTORY init --frontend yaml --preset NAME`（或 `--frontend onto`）。如需比较两种前端的输出，请使用相同的目录名（目录名将作为 `Project` 名称）。

| 预设 | 起始角色 |
| --- | --- |
| `starter` | 最小只读助手与通用默认配置 |
| `readonly` | 附带拒绝写入 Policy 的只读角色 |
| `reviewer` | 含结构化评审 Brief 与 Check 的代码审查员 |
| `code-worker` | 限定在 Workcell 边界内的代码工作者 |
| `net-closed` | 关闭外部网络的起始配置 |
| `shield-basic` | 基础 Input 与 Output Shield 配置 |
| `multi-agent` | 多角色与任务委派声明配置 |

生成的文件是可编辑的起点。`validate` 检查声明有效性，`plan --host HOST` 在宿主实测与 `apply` 之前展示所需控制要求。示例成功编译并不代表宿主已满足强制执行要求，运行前请务必审查生成的 Blueprint 及引用资源。

## 双前端等价性验证

运行 `node tools/product-tests/test-m7-examples.mjs BUNDLE` 会使用 YAML 与 Ontology 两种方式初始化全部 7 个预设，经由两个真实前端进程编译，并校验去除 provenance 后的规范化资源数组是否完全一致。

## 下一步

- [YAML 用户指南（层级 0–3）](yaml.md)
- [Ontology 用户指南（层级 0–3）](ontology.md)
- [YAML Pack 与预设参考](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/zh-CN/packs-and-presets.md)
