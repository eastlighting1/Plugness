# Plugness Examples

Start with `quickstart-walkthrough/` if you are new to Plugness—it only needs an empty directory and `uv add plugness` (no API keys or Docker required).

- [`quickstart-walkthrough/`](quickstart-walkthrough/README.md) ([한국어](quickstart-walkthrough/README.ko.md) · [简体中文](quickstart-walkthrough/README.zh-CN.md)) : 10-minute beginner hands-on tutorial from an empty folder (`init`, fail-closed `PLG-6001` check, custom Policy, Reader provenance, Golden Image drift & `diff`, lossless YAML → Ontology conversion, and Python API).
- [`direct-ir/`](direct-ir/README.md) : Running `plugness-core` directly against a compiled JSON IR without installing YAML or Ontology frontends.
- [`harness-code-project/`](harness-code-project/README.md) : Single-implementer Codex code-fixing harness with regression tests and Workcell isolation.
- [`file-backend/`](file-backend/README.md) : Reference Node.js external backend adapter persisting state to JSON files.
