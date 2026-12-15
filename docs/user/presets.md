# Presets and examples

> Languages: **English** ([docs/en](../en/presets.md)) | [한국어](../ko/presets.md) | [简体中文](../zh-CN/presets.md)

Create a new directory and run `plugness --root DIRECTORY init --frontend yaml
--preset NAME` or select `--frontend onto`. Use the same directory basename when
comparing notations: it becomes the Project name.

| Preset | Starting role |
| --- | --- |
| starter | Minimal read-only assistant and common defaults |
| readonly | Read-only role, write-denying Policy |
| reviewer | Structured review and review Brief |
| code-worker | Workcell-scoped code worker |
| net-closed | Network-closed starting configuration |
| shield-basic | Basic Input and Output Shield configuration |
| multi-agent | Multiple roles and delegation declarations |

Generated files are editable authoring examples. `validate` checks declarations;
`plan --host HOST` shows requirements before host measurement and apply. An
example compiling successfully does not assert that a host meets its controls.
Read the generated Blueprint and references before running it.

`node tools/product-tests/test-m7-examples.mjs BUNDLE` initializes all seven presets
in both notations, compiles through the actual frontend processes and compares
the complete resource arrays after removing provenance. Independent authored
expectations also require each preset's Blueprint files, exact role names,
tools, instructions and fences, plus the review Check and delegation links.
Thus two frontends omitting the same assets cannot pass merely by agreeing.
The test fails on a missing IR, missing preset content, diagnostics failure or difference. The original docs/guides provide
[YAML levels 0–3](yaml.md) and [ontology levels 0–3](ontology.md).
