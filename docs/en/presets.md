# Presets and Examples

> Languages: **English** | [한국어](../ko/presets.md) | [简体中文](../zh-CN/presets.md)

Create a new directory and initialize a YAML or Ontology preset with the commands below. When comparing both notations side by side, use the same directory basename because Plugness derives the `Project` name from it.

```sh
plugness --root DIRECTORY init --frontend yaml --preset NAME
plugness --root DIRECTORY init --frontend onto --preset NAME
```

## Seven Built-In Presets

Plugness ships with seven presets tailored to common starting roles:

- **Read-only inspection and review**
  - `starter`: minimal read-only assistant with shared defaults.
  - `readonly`: read-only configuration with an explicit write-denying Policy.
  - `reviewer`: structured code reviewer with a review Brief and Output Check.
- **Code editing and isolation**
  - `code-worker`: Workcell-scoped code worker suited to repository edits.
  - `net-closed`: network-closed worker that blocks outbound connectivity from the start.
- **Guardrails and multi-agent collaboration**
  - `shield-basic`: baseline Input and Output Shield protection.
  - `multi-agent`: multiple specialist roles with explicit delegation declarations.

Every generated file is an editable starting point, not a frozen template. `validate` checks declaration integrity, while `plan --host HOST` shows what controls are needed before host measurement and `apply`. Because a clean compile does not prove that a host satisfies enforcement requirements, always review the generated Blueprint and its referenced resources before running a session.

## Task Presets

A task preset writes the configuration for a whole workflow instead of one role: the roles, what each one may use, the Brief form and the completion Checks. It does not create task files or working material.

| Preset | Roles | Also configures | Edit before the first run |
|---|---|---|---|
| `paper-writing` | `lead`, `researcher`, `writer`, `reviewer` | Crossref search, web allowlist, document search | Allowed sites, your notes folder |
| `market-research` | `lead`, `scout`, `writer` | Web allowlist, document search, result reuse | Allowed sites, your documents folder |
| `bug-fix` | `lead`, `implementer`, `reviewer` | Automatic tests, limit on changed folders | Test command, source folder |
| `data-analysis` | `lead`, `analyst`, `writer` | Fixed read-only SQLite queries, personal data block | Queries, `SALES_DB`, identifiers to block |
| `translation` | `lead`, `translator`, `reviewer` | Glossary search, omission check | Glossary folder, output folder |
| `customer-support` | `product-support`, `order-support` | Request routing, help desk and order APIs, approval before each reply | API addresses and fields, `HELPDESK_API`, `ORDERS_API`, keywords |

Files to change start with an `EDIT` comment. If the preset has a `knowledge` folder, run `plugness knowledge build` after you add your documents. No task preset uses a shell, so the tools need no change on Codex.

### Test Program for `bug-fix`

Plugness runs the test command of `bug-fix` itself, inside a sandbox, and starts only programs that you listed beforehand. Without the list the implementer ends with `check_inventory_unavailable`. Write `check-executables.lock` and set `PLUGNESS_CHECK_EXECUTABLES` to its absolute path before you start the npm or Python package. This is an example for Node.js on Windows:

```json
{
  "schema": 2,
  "platform": "windows-x64",
  "sandbox": {"kind": "appcontainer", "executable": null},
  "executables": {
    "node": {"path": "C:\\check\\node\\node.exe", "sha256": "SHA-256 of node.exe"}
  },
  "runtime_files": [],
  "environment": {"SystemRoot": "C:\\Windows"}
}
```

- The name under `executables` is the first word of `run` in the `fix` Check. Get the hash with `(Get-FileHash C:\check\node\node.exe).Hash.ToLower()`.
- Copy the program to a folder that you own. The sandbox cannot grant itself access to a program in `C:\Program Files`.
- `runtime_files` lists other files that the program needs, such as DLLs, each with its `path` and `sha256`.
- For Node.js, use `run: [node, --preserve-symlinks, --preserve-symlinks-main, tests/cart.mjs]`. Without the two options Node.js tries to read the folders above the Workcell and fails.

## Use a Preset on Codex

`starter`, `readonly`, `reviewer`, and `shield-basic` pass `plan` on both Claude Code and Codex without tool changes. To run them on Codex, configure the Class model under `classes` as shown below.

By contrast, `code-worker`, `net-closed`, and `multi-agent` grant the `Bash` tool, which Codex does not expose, causing `plan --host codex` to report `PLG-4001`. On Windows, replace `Bash` with `PowerShell` and attach matching shell rules.

### Adapting YAML for Codex

First, update the tools and policy list in `.plugness/blueprints/coder.yaml`:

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

Next, add PowerShell rules in `.plugness/policies/codex-shell.yaml`:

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

Finally, set the model and Workcell mode in `plugness.yaml`:

```yaml
# plugness.yaml (spec)
  classes:
    standard: {model: gpt-6.2-sol, effort: medium, max_turns: 40}
  workcell: {mode: copy}
```

Setting `policy` on the Blueprint replaces the pack's default list. Because the pack's built-in `code-worker-shell-ask` Policy targets only `Bash`, `validate` emits a `PLG-6009` unused-policy warning.

Setting `workcell.mode` to `copy` keeps `git` working inside the Codex sandbox, since a git worktree places repository metadata outside the sandbox boundary. Apply the same adjustment to `offline-worker.yaml` in `net-closed` and to the `worker` role in `agents.yaml` for `multi-agent`.

### Adapting Ontology for Codex

In Ontology notation, replace `core#Bash` with `core#PowerShell` in the Blueprint and add the policy, blueprint override, and project class declarations below. Substitute `PROJECT` with your Project name, and give the Class its own IRI because the pack already defines `https://example.org/pack/class#standard`:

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

## Verifying Cross-Frontend Parity

Initialize the same preset in both YAML and Ontology and run `plugness validate` in each directory to confirm that both produce the exact same snapshot ID. When converting an existing project with `plugness convert --to onto` or `--to yaml`, Plugness automatically recompiles the output and verifies snapshot equality. (Maintainers running the full repository suite can see [Release & Verification](release.md).)

## Next Steps

- [YAML Authoring Guide (Levels 0–3)](yaml.md)
- [Ontology Authoring Guide (Levels 0–3)](ontology.md)
- [YAML Packs & Presets Reference](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/en/packs-and-presets.md)
