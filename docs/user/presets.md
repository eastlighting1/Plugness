# Presets and Examples

> Languages: **English** | [한국어](../ko/presets.md) | [简体中文](../zh-CN/presets.md)

Create a new directory and initialize a YAML or Ontology preset. Use the same directory basename when comparing notations, since it becomes the Project name.

```sh
plugness --root DIRECTORY init --frontend yaml --preset NAME
plugness --root DIRECTORY init --frontend onto --preset NAME
```

## Seven Built-In Presets

- **Read-only inspection and review**
  - `starter`: minimal read-only assistant and common defaults.
  - `readonly`: read-only role with an explicit write-denying Policy.
  - `reviewer`: structured review with a review Brief and Output Check.
- **Code editing and isolation**
  - `code-worker`: Workcell-scoped code worker.
  - `net-closed`: network-closed starting configuration.
- **Guardrails and multi-agent collaboration**
  - `shield-basic`: basic Input and Output Shield configuration.
  - `multi-agent`: multiple roles and delegation declarations.

Generated files are editable authoring examples. `validate` checks declarations, and `plan --host HOST` shows requirements before host measurement and `apply`. An example compiling successfully does not assert that a host meets its controls, so always review the generated Blueprint and references before running it.

## Use a Preset on Codex

`starter`, `readonly`, `reviewer`, and `shield-basic` pass `plan` on both hosts without a tool change. For a Codex run, set the Class models as shown under `classes` below.

`code-worker`, `net-closed`, and `multi-agent` give an Agent the `Bash` tool, which Codex does not expose, so `plan --host codex` reports `PLG-4001`. On Windows, replace it with `PowerShell` and add matching shell rules.

### Adapting YAML for Codex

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

- `policy` replaces the pack's list. Because the pack Policy `code-worker-shell-ask` covers only `Bash`, `validate` reports it as unused with a `PLG-6009` warning.
- `mode: copy` lets `git` work inside the Codex sandbox, since a git worktree keeps repository data outside the sandbox.
- For `net-closed`, update `offline-worker.yaml`; for `multi-agent`, update the `worker` role in `agents.yaml`.

### Adapting Ontology for Codex

In ontology notation, replace `core#Bash` with `core#PowerShell` in the Blueprint and add the declarations below. Substitute `PROJECT` with the Project name, and give the Class its own IRI because the pack already uses `https://example.org/pack/class#standard`:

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

Initialize the same preset with `--frontend yaml` and `--frontend onto` (using the same project name) and run `plugness validate` in each directory to confirm identical snapshot IDs. For repository-wide parity test scripts used by maintainers, see [Release & Verification](../en/release.md).

## Next Steps

- Runnable authoring guides: [YAML levels 0–3](yaml.md) and [Ontology levels 0–3](ontology.md)
- Localized English guides: [YAML Authoring Guide](../en/yaml.md) and [Ontology Authoring Guide](../en/ontology.md)
