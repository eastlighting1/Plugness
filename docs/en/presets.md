# Presets and Examples

> Languages: **English** | [한국어](../ko/presets.md) | [简体中文](../zh-CN/presets.md)

Create a new directory and run `plugness --root DIRECTORY init --frontend yaml --preset NAME` (or `--frontend onto`). Use the same directory basename when comparing notations, as it becomes the `Project` name.

| Preset | Starting Role |
| --- | --- |
| `starter` | Minimal read-only assistant with common defaults |
| `readonly` | Read-only role with a write-denying Policy |
| `reviewer` | Structured code reviewer with review Brief and Check |
| `code-worker` | Workcell-scoped code worker |
| `net-closed` | Network-closed starting configuration |
| `shield-basic` | Basic Input and Output Shield configuration |
| `multi-agent` | Multiple roles and delegation declarations |

Generated files are editable starting points. `validate` checks declarations and `plan --host HOST` shows required controls before host measurement and `apply`. A preset compiling successfully does not assert that a host meets its enforcement requirements—always inspect the generated Blueprint and references before running.

## Cross-Frontend Verification

Run `node tools/product-tests/test-m7-examples.mjs BUNDLE` to initialize all seven presets in both YAML and Ontology notations, compile them through both frontend processes, and verify that their normalized resource arrays match identically.

## Next Steps

- [YAML Authoring Guide (Levels 0–3)](yaml.md)
- [Ontology Authoring Guide (Levels 0–3)](ontology.md)
- [YAML Packs & Presets Reference](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/en/packs-and-presets.md)
