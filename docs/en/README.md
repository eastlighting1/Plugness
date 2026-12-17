# Plugness Documentation (English)

> Languages: **English** | [한국어](../ko/README.md) | [简体中文](../zh-CN/README.md) | [Full Index](../README.md)

## Getting Started & Authoring

- [Presets & Examples](presets.md): overview of the seven starter presets and Codex setup examples
- [YAML Authoring Guide](yaml.md): configuring Plugness with `plugness-iac` (Levels 0–3)
- [Ontology Authoring Guide](ontology.md): configuring Plugness with `plugness-onto` (Levels 0–3)
- [Ontology Inference, Policy Grounding & Audit Queries](ontology-advanced.md): `plugness-onto explain`, SPARQL audit queries, and invariants

## Operations

- [Operations, Handover & Recovery Guide](operations.md): Knowledge versions, Watch metrics and alarms, Egress and Connectors, Credential Broker, planning and probing, incident investigation, and release gates
- [Release & Verification Process](release.md): local and CI checks, verified bundles, source archive, and evidence release assets

## Frontend Documentation

- **YAML Frontend (`plugness-iac`)**: [README](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) · [User Guide](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/en/guide.md) · [Syntax & Merge](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/en/syntax-and-merge.md) · [Packs & Presets](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/en/packs-and-presets.md)
- **Ontology Frontend (`plugness-onto`)**: [README](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) · [User Guide](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/guide.md) · [Vocabulary & Invariants](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/vocabulary-and-invariants.md) · [Audit Queries](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/audit-queries.md) · [Parity Notes](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/parity.md)

## Reference, Bindings & Design

- [Architecture](architecture.md) · [Error Codes (`PLG-nnnn`)](errors.md) · [CLI & Schema Reference](../reference/cli-and-schema.md)
- [Node.js Binding](../../bindings/node/README.md) · [Python Binding](../../bindings/python/README.md)
- [SRS](../design/SRS.md) · [Philosophy](../design/Philosophy.md) · [Glossary](../design/Glossary.md) · [Implementation Contracts](../design/contracts/README.md)
- [Agent Ecosystem Manual (Chapters 01–09)](ecosystem/README.md) · [Case Studies (CS-A–F)](case-studies/README.md)
