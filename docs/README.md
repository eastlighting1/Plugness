# Plugness Documentation

> Languages: **English** ([docs/en](en/README.md)) | [한국어](ko/README.md) | [简体中文](zh-CN/README.md)

Documentation is organized by language for public entry guides (`en/`, `ko/`, `zh-CN/`) and by audience across six core sections. Component-local READMEs live next to their assets (`bindings/`, `spec/`, `conformance/`, `hosts/`, `tools/`), while frontend documentation lives in [Plugness-IaC](https://github.com/eastlighting1/Plugness-IaC) and [Plugness-Onto](https://github.com/eastlighting1/Plugness-Onto).

## Multilingual Entry Guides (EN / KO / ZH-CN)

| Topic | English | 한국어 | 简体中文 |
| --- | --- | --- | --- |
| Documentation Hub | [en/README.md](en/README.md) | [ko/README.md](ko/README.md) | [zh-CN/README.md](zh-CN/README.md) |
| YAML Authoring Guide | [en/yaml.md](en/yaml.md) | [ko/yaml.md](ko/yaml.md) | [zh-CN/yaml.md](zh-CN/yaml.md) |
| Ontology Authoring Guide | [en/ontology.md](en/ontology.md) | [ko/ontology.md](ko/ontology.md) | [zh-CN/ontology.md](zh-CN/ontology.md) |
| Ontology Inference & Audit Queries | [en/ontology-advanced.md](en/ontology-advanced.md) | [ko/ontology-advanced.md](ko/ontology-advanced.md) | [zh-CN/ontology-advanced.md](zh-CN/ontology-advanced.md) |
| Presets & Examples | [en/presets.md](en/presets.md) | [ko/presets.md](ko/presets.md) | [zh-CN/presets.md](zh-CN/presets.md) |
| Operations & Recovery | [en/operations.md](en/operations.md) | [ko/operations.md](ko/operations.md) | [zh-CN/operations.md](zh-CN/operations.md) |
| Architecture | [en/architecture.md](en/architecture.md) | [ko/architecture.md](ko/architecture.md) | [zh-CN/architecture.md](zh-CN/architecture.md) |
| Error Codes (`PLG-nnnn`) | [en/errors.md](en/errors.md) | [ko/errors.md](ko/errors.md) | [zh-CN/errors.md](zh-CN/errors.md) |
| Release & Verification | [en/release.md](en/release.md) | [ko/release.md](ko/release.md) | [zh-CN/release.md](zh-CN/release.md) |
| Agent Ecosystem Manual (01–09) | [en/ecosystem/](en/ecosystem/README.md) | [user/ecosystem/](user/ecosystem/README.md) | [zh-CN/ecosystem/](zh-CN/ecosystem/README.md) |
| Case Studies (CS-A–F) | [en/case-studies/](en/case-studies/README.md) | [user/case-studies/](user/case-studies/README.md) | [zh-CN/case-studies/](zh-CN/case-studies/README.md) |

## Sections by Audience

| Folder | Audience | Contents |
| --- | --- | --- |
| `user/` | People configuring and running Plugness agents | [Agent Ecosystem Manual (KO)](user/ecosystem/README.md), [Case Studies CS-A–F (KO)](user/case-studies/README.md), runnable authoring guides ([YAML](user/yaml.md), [Ontology](user/ontology.md), [Advanced Ontology](user/ontology-advanced.md), [Presets](user/presets.md)) |
| `reference/` | People looking up exact commands, fields, or codes | [CLI & Schema Reference](reference/cli-and-schema.md), [Agent Ecosystem Design Snapshot](reference/agent-ecosystem.md) ([snapshot notes](reference/README.md)) |
| `operations/` | Operators running services and handling incidents | [Runtime Operations](operations/runtime-operations.md), [Handover & Recovery](operations/handover-and-recovery.md) |
| `design/` | Architects and reviewers verifying normative behavior | [SRS](design/SRS.md), [SRS Annexes](design/SRS-Annexes/00-conventions.md), [Philosophy](design/Philosophy.md), [Glossary](design/Glossary.md), [RFCs](design/rfcs/README.md), [Implementation Contracts](design/contracts/README.md) |
| `development/` | Contributors modifying Plugness | [Test Scenarios](development/testing/Test-Scenarios.md), [Test Cases](development/testing/Test-Cases.md), [Ecosystem Testing](development/testing/Ecosystem/Test-Scenarios.md), [Harness Verification Experiments](development/case-studies/README.md), [Traceability](development/traceability.md), [Test Gaps](development/test-gaps.md), [Inspections](development/inspections.md), [Repository Layout](development/repository-layout.md) |
| `history/` | People needing historical milestone context | [WBS](history/WBS.md), [M2 Runtime](history/M2-runtime.md), [M3 Hosts](history/M3-hosts.md), [M4 Runtime](history/M4-runtime.md), [Verification Evidence 0.1.0](history/verification/0.1.0.md) |

## Machine-Readable Assets & Frontend Docs

- Machine-readable JSON schemas, API definitions, and error catalogs live in [`spec/`](../spec/README.md).
- Conformance vectors and shared scenarios live in [`conformance/`](../conformance/README.md).
- Acceptance records and structural catalogs live in [`tracking/`](../tracking/README.md) (raw verification evidence is packaged as a release asset).
- Frontend-specific documentation: [`plugness-iac/`](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) (YAML) and [`plugness-onto/`](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) (Ontology).
