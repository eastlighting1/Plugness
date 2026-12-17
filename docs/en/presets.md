# Presets and Examples

> Languages: **English** | [한국어](../ko/presets.md) | [简体中文](../zh-CN/presets.md)

Create a new directory and run `plugness --root DIRECTORY init --frontend yaml --preset NAME` (or `--frontend onto`). When comparing YAML and Ontology outputs side by side, use the same directory basename for both projects because Plugness derives the `Project` name from that directory.

Plugness ships with seven built-in presets tailored to common starting roles. For lightweight read-only inspection and review workflows, `starter` initializes a minimal read-only assistant with shared defaults, `readonly` adds an explicit write-denying Policy so accidental mutations are blocked from the start, and `reviewer` provisions a structured code reviewer equipped with a review Brief and Output Check.

When an agent needs to modify code or run under stricter isolation boundaries, `code-worker` creates a Workcell-scoped code worker suited to repository edits, while `net-closed` starts from a network-closed configuration that prevents outbound connectivity. For teams validating guardrails or coordinating multiple specialists, `shield-basic` wires up baseline Input and Output Shield protection, and `multi-agent` sets up multiple roles along with explicit delegation declarations.

Every generated file is an editable starting point rather than a frozen template. Running `validate` verifies declaration integrity, and `plan --host HOST` reveals the controls required before host measurement and `apply`. Because a preset compiling cleanly does not prove that a target host satisfies its enforcement requirements, always review the generated Blueprint and its referenced resources before running a session.

## Use a Preset on Codex

The `starter`, `readonly`, `reviewer`, and `shield-basic` presets pass `plan` on both hosts without changing tools; to run them on Codex, simply configure the Class models under `classes` as shown below.

By contrast, `code-worker`, `net-closed`, and `multi-agent` grant an Agent the `Bash` tool, which Codex does not expose, causing `plan --host codex` to report `PLG-4001`. On Windows, replace `Bash` with `PowerShell` and attach matching shell rules:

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

Setting `policy` on the Blueprint replaces the pack's default list. Because the pack's built-in `code-worker-shell-ask` Policy targets only `Bash`, `validate` reports it as unused with a `PLG-6009` warning. Setting `workcell.mode` to `copy` ensures `git` works inside the Codex sandbox, since a git worktree keeps repository metadata outside the sandbox boundary. For `net-closed`, apply the equivalent tool adjustment in `offline-worker.yaml`; for `multi-agent`, update the `worker` role inside `agents.yaml`.

In ontology notation, replace `core#Bash` with `core#PowerShell` in the Blueprint and add the policy, blueprint override, and project class declarations below. Substitute `PROJECT` with your `Project` name, and assign the `Class` its own IRI because the pack already defines `https://example.org/pack/class#standard`:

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

## Cross-Frontend Verification

Run `node tools/product-tests/test-m7-examples.mjs BUNDLE` to initialize all seven presets in both YAML and Ontology notations, compile them through both frontend processes, and verify that their normalized resource arrays match identically.

## Next Steps

- [YAML Authoring Guide (Levels 0–3)](yaml.md)
- [Ontology Authoring Guide (Levels 0–3)](ontology.md)
- [YAML Packs & Presets Reference](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/en/packs-and-presets.md)
