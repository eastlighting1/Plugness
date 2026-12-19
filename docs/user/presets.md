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
