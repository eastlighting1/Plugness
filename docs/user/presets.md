# Presets and Examples

> Languages: **English** ([docs/en](../en/presets.md)) | [한국어](../ko/presets.md) | [简体中文](../zh-CN/presets.md)

Create a new directory and run `plugness --root DIRECTORY init --frontend yaml --preset NAME` (or `--frontend onto`). Use the same directory basename when comparing notations, since it becomes the Project name.

| Preset | Starting role |
| --- | --- |
| `starter` | Minimal read-only assistant and common defaults |
| `readonly` | Read-only role, write-denying Policy |
| `reviewer` | Structured review and review Brief |
| `code-worker` | Workcell-scoped code worker |
| `net-closed` | Network-closed starting configuration |
| `shield-basic` | Basic Input and Output Shield configuration |
| `multi-agent` | Multiple roles and delegation declarations |

Generated files are editable authoring examples. `validate` checks declarations, and `plan --host HOST` shows requirements before host measurement and `apply`. An example compiling successfully does not assert that a host meets its controls, so always read the generated Blueprint and references before running it.

## Use a Preset on Codex

`starter`, `readonly`, `reviewer`, and `shield-basic` pass `plan` on both hosts without a tool change. For a Codex run, set the Class models as shown under `classes` below.

`code-worker`, `net-closed`, and `multi-agent` give an Agent the `Bash` tool, which Codex does not have, so `plan --host codex` reports `PLG-4001`. On Windows, replace it with `PowerShell` and add shell rules for it:

```yaml
# .plugness/blueprints/coder.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: coder}
spec:
  use: [plugness:pack/code-worker@1]
  tools: [PowerShell, Read, Write]
  policy: [code-worker-policy, codex-shell]
  instructions: |
    Fix the code so that the tests of the repository pass.
```

```yaml
# .plugness/policies/codex-shell.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: codex-shell}
spec:
  rules:
    - {id: git-readonly, tool: PowerShell, match: {argv: [git, {any: [status, diff, log]}, "**"]}, decide: allow}
    - {id: ask-other, tool: PowerShell, decide: ask, reason: "Other shell commands need a human approval."}
```

```yaml
# plugness.yaml (spec)
  classes:
    standard: {model: gpt-6.2-sol, effort: medium, max_turns: 40}
  workcell: {mode: copy}
```

- `policy` replaces the pack's list. The pack Policy `code-worker-shell-ask` covers only `Bash`, so `validate` reports it as unused (`PLG-6009`, a warning).
- `mode: copy` lets `git` work inside the Codex sandbox; with a git worktree, the repository data is outside the sandbox.
- For `net-closed`, update `offline-worker.yaml`; for `multi-agent`, update the `worker` role in `agents.yaml`.

In ontology notation, replace `core#Bash` with `core#PowerShell` in the Blueprint and add the following. `PROJECT` is the Project name. Give the Class an IRI of its own, because the pack already uses `https://example.org/pack/class#standard`.

```turtle
# .plugness/onto/policies/codex-shell.ttl
@prefix ex: <https://example.org/pack#> .
@prefix plg: <https://plugness.dev/onto/core#> .

ex:codex-shell a plg:Policy ;
    plg:rulesOrdered ( ex:git-readonly ex:ask-other ) .
ex:git-readonly a plg:Rule ;
    plg:ruleId "git-readonly" ;
    plg:appliesTo plg:PowerShell ;
    plg:match [ plg:argv ( "git" [ plg:anyOf ( "status" "diff" "log" ) ] "**" ) ] ;
    plg:decide plg:Allow .
ex:ask-other a plg:Rule ;
    plg:ruleId "ask-other" ;
    plg:appliesTo plg:PowerShell ;
    plg:decide plg:Ask ;
    plg:reason "Other shell commands need a human approval." .
```

```turtle
# .plugness/onto/blueprints/coder.ttl
<https://example.org/pack#coder> <https://plugness.dev/onto/core#policies> ( "code-worker-policy" "codex-shell" ) .
```

```turtle
# plugness.onto.ttl
@prefix plg: <https://plugness.dev/onto/core#> .
<https://example.org/pack/project#PROJECT> plg:workcellMode "copy" ;
    plg:hasClass <https://example.org/PROJECT/class#standard> .
<https://example.org/PROJECT/class#standard> a plg:Class ;
    plg:model "gpt-6.2-sol" ; plg:effort "medium" ; plg:maxTurns 40 .
```

## Check That Both Notations Agree

`node tools/product-tests/test-m7-examples.mjs BUNDLE` initializes all seven presets in both notations, compiles them through the actual frontend processes, and compares the complete resource arrays after removing provenance. Independent authored expectations also require each preset's Blueprint files, exact role names, tools, instructions, and fences, plus the review Check and delegation links, so two frontends omitting the same assets cannot pass merely by agreeing. The test fails on a missing IR, missing preset content, diagnostics failure, or difference.

See [YAML levels 0–3](yaml.md) and [ontology levels 0–3](ontology.md) for the runnable authoring guides.
