# Ontology Authoring Guide

> Languages: **English** | [한국어](../ko/ontology.md) | [简体中文](../zh-CN/ontology.md)

`plugness-onto` parses project-local Turtle files into a real RDF graph, validates SHACL shapes, runs fixed bounded inference and class-level rule grounding, and emits the shared canonical IR executed by the Plugness core. It is not a wrapper around YAML.

```mermaid
flowchart LR
  T["Turtle Files (plugness.onto.ttl)"] --> S["SHACL Validation"]
  S --> I["Bounded Inference"]
  I --> G["Class Rule Grounding"]
  G --> IR["Canonical IR"]
```

This guide walks through authoring Levels 0 through 3. Authoring levels 0–3 describe configuration complexity and are separate from security enforcement levels L0–L3.

## Before You Start

An ontology project starts at `plugness.onto.ttl` in the project root, and additional Turtle files under `.plugness/onto/` are loaded automatically. Compilation never performs remote HTTP fetching.

Install the core and ontology frontend (or install the `plugness` bundle if you also plan to convert between YAML and Ontology):

```sh
# Python (uv)
uv add "plugness-core[onto]"
# With both frontends: uv add plugness

# Node.js (npm)
npm i plugness-core plugness-onto
# With both frontends: npm i plugness
```

For project-local installs, prefix the commands below with `uv run` or `npx`. Contributors building from source can follow [Release & Verification](release.md).

## Level 0: Start with a Preset or Two Files

The fastest way to begin is initializing a project skeleton from a preset. The commands below generate `plugness.onto.ttl`, a starter Blueprint, and the pack lock file.

```sh
plugness init --frontend onto --preset readonly
plugness pack lock
plugness validate
```

You can also start manually with two files. First, create `plugness.onto.ttl` at the project root:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix ex: <https://example.org/guide#> .

ex:guide a plg:Project ;
    owl:imports <https://plugness.dev/onto/plg-tools> ;
    plg:use ( <plugness:pack/starter@1> ) .
```

Next, declare an Agent role in `.plugness/onto/blueprints/worker.ttl`:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/guide#> .

ex:worker a plg:Blueprint ;
    plg:use ( <plugness:pack/readonly@1> ) ;
    plg:instructions "Read the project and report findings." .
```

Resource names are derived from IRI local names (for example, `ex:worker` → `worker`) and follow the same lowercase naming rules as YAML. Standard host tools come from the embedded `https://plugness.dev/onto/plg-tools` module.

## Level 1: Properties, Sets vs. Lists & Local Imports

Instead of relying solely on pack defaults, you can declare Blueprint properties directly.

### Unordered Sets vs. Ordered Lists

RDF represents unordered **sets** and ordered **lists** differently:

- **Sets** repeat the same predicate. For example, a Blueprint's tool set repeats `plg:uses`; an empty set is written as `rdf:nil`.
- **Ordered lists** use parenthesized RDF lists `( ... )`. Pack order (`plg:use`) and Policy rule evaluation order (`plg:rulesOrdered`) require ordered lists; an empty list is written as `( )`.

```turtle
ex:worker a plg:Blueprint ;
    plg:class "standard" ;
    plg:uses plg:Read ;
    plg:uses plg:Grep ;
    plg:fenceFs "read_only" ;
    plg:fenceShell "off" .
```

Mixing sets and lists, or assigning conflicting values to a single-valued property, fails compilation.

### Sharing Team Vocabularies Offline

Plugness never fetches imports over the network during compilation. To share common vocabulary files across projects locally, map virtual URIs to local paths in `.plugness/onto/catalog.xml`:

```xml
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
  <uri name="https://example.org/team" uri="team.ttl"/>
</catalog>
```

Catalog targets must stay inside the project root. Unmapped imports, remote addresses, XML entities, and DOCTYPE declarations are rejected.

## Level 2: Policy Rules & Project Invariants

Policy rules evaluate in order, so list them inside `plg:rulesOrdered`. The example below blocks `curl` calls through `Bash`:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/project#> .

ex:no-curl a plg:Policy ;
    plg:rulesOrdered ( ex:block-curl ) .

ex:block-curl a plg:Rule ;
    plg:ruleId "block-curl" ;
    plg:appliesTo plg:Bash ;
    plg:match [ plg:argv ( "curl" "**" ) ] ;
    plg:decide plg:Deny ;
    plg:reason "Network access is not part of this task." .
```

You can also target **tool classes** (such as network tools or write tools) instead of individual tools. Fixed bounded inference expands class-level rules strictly over each Blueprint's actual tools and never grants new tools.

To enforce project-wide security invariants, enable built-in invariants on the Project resource with `plg:enableInvariant`. For example, enabling `https://plugness.dev/onto/invariant/secret-no-web` rejects any Blueprint that combines secrets with web access at validation time.

## Level 3: Connectors, Freeze & YAML Conversion

Declare private Connector tools with type `plg:ConnectorTool` and attach them using `plg:hasTool`. Referencing them in a Blueprint via `plg:uses` projects to `<connector>.<tool>` in canonical IR.

Once your configuration is ready, freeze it into an immutable Golden Image or convert it to YAML at any time:

```sh
# Freeze and verify a Golden Image
plugness freeze
plugness golden verify <golden-id>

# Convert an Ontology project to YAML
plugness convert --to yaml --out converted-yaml
```

`convert` generates target files through canonical IR and recompiles them with the YAML frontend, succeeding only when the resulting snapshot IDs match identically.

## Next Steps

- Inference explanation, SPARQL audit queries, and invariants: [Ontology Inference, Policy Grounding & Audit Queries](ontology-advanced.md)
- Notation equivalence with YAML: [Authoring Parity Notes](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/parity.md)
- Full `plugness-onto` documentation: [Plugness-Onto README](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md)
