# Ontology Authoring Guide

> Languages: **English** | [한국어](../ko/ontology.md) | [简体中文](../zh-CN/ontology.md)

The Ontology frontend (`plugness-onto`) parses project-local Turtle into a real RDF graph, validates SHACL shapes, runs fixed bounded inference and class-level rule grounding, and emits the shared canonical IR. It is not a wrapper around YAML. Authoring levels 0–3 are separate from security enforcement levels `L0`–`L3`.

```mermaid
flowchart LR
  T["Turtle Files (plugness.onto.ttl)"] --> S["SHACL Validation"]
  S --> I["Bounded Inference"]
  I --> G["Class Rule Grounding"]
  G --> IR["Canonical IR"]
```

For inference explanation, SPARQL audit queries, and invariants, see [Ontology Inference & Audit Queries](ontology-advanced.md). For frontend-specific references, see [`plugness-onto/README.md`](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md).

## Prerequisites

Install the `plugness` core, `plugness-frontend-yaml`, `plugness-frontend-onto`, a hash-verified `frontends.lock`, and the host manifest from the same bundle. The entry file is `plugness.onto.ttl`; additional Turtle files under `.plugness/onto/` are loaded automatically. Remote HTTP fetching is never performed during compilation.

To build a local development bundle from the repository root:

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

## Level 0: Start with Two Files or a Preset

`plugness.onto.ttl`:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix ex: <https://example.org/guide#> .

ex:guide a plg:Project ;
    owl:imports <https://plugness.dev/onto/plg-tools> ;
    plg:use ( <plugness:pack/starter@1> ) .
```

`.plugness/onto/blueprints/worker.ttl`:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/guide#> .

ex:worker a plg:Blueprint ;
    plg:use ( <plugness:pack/readonly@1> ) ;
    plg:instructions "Read the project and report findings." .
```

Or initialize from a preset (or convert an existing YAML project):

```sh
plugness init --frontend onto --preset readonly
plugness pack lock
plugness validate
```

Resource names come from IRI local names and follow the same lowercase `Name` rules as YAML. Standard host tools are imported from the embedded module `https://plugness.dev/onto/plg-tools`.

## Level 1: Explicit Properties, Sets vs. Lists & Local Imports

Declare Blueprint properties such as `plg:class "standard"`, `plg:uses plg:Read`, `plg:fenceFs "read_only"`, and `plg:fenceShell "off"`. The RDF surface distinguishes unordered sets from ordered lists: **sets** use repeated predicates (for example, repeated `plg:uses`, with `rdf:nil` representing an empty set), whereas **ordered collections** use RDF lists `( ... )` (with `( )` for an empty list). Mixing the two forms or assigning conflicting scalar values to a single-valued property fails compilation. Likewise, `plg:use` is an ordered pack and profile list evaluated before project assertions.

To share team vocabularies locally without network access, register local ontology imports in `.plugness/onto/catalog.xml`:

```xml
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
  <uri name="https://example.org/team" uri="team.ttl"/>
</catalog>
```

Catalog targets must remain inside the project root. Unmapped imports, remote targets, XML entities, and DOCTYPE declarations are rejected.

## Level 2: Tool Classes, Class-Level Policy Rules & Invariants

Assign standard tool-hierarchy types to tool individuals and declare class-level rules. Bounded inference expands class-level rules over each Blueprint's actual tools and orders generated rules deterministically by priority, strictness, specificity, rule IRI, and tool name. Class rules never grant new tools.

Explicit ordered Policy example:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/project#> .

ex:no-curl a plg:Policy ; plg:rulesOrdered ( ex:block-curl ) .
ex:block-curl a plg:Rule ;
    plg:ruleId "block-curl" ;
    plg:appliesTo plg:Bash ;
    plg:match [ plg:argv ( "curl" "**" ) ] ;
    plg:decide plg:Deny ;
    plg:reason "Network access is not part of this task." .
```

Enable shipped project invariants explicitly via `plg:enableInvariant` (e.g., `https://plugness.dev/onto/invariant/secret-no-web`). Invariants tighten validation diagnostics and never weaken shapes or grant permissions.

## Level 3: Connectors, Freeze & Round-Trip Conversion

Connector tools are RDF nodes typed `plg:ConnectorTool`, attached with `plg:hasTool`, and referenced from a Blueprint via `plg:uses`. They project to `<connector>.<tool>` in IR.

```sh
plugness freeze
plugness golden verify <golden-id>
plugness convert --to yaml --out converted-yaml
```

When exporting, `export` writes expanded concrete resources across all 15 resource kinds (`tools.ttl`, `plugness.onto.ttl`, and per-kind folders) without guessing original packs or class abstractions. Round-trip conversion always passes through canonical IR and recompiles with the destination frontend before reporting `roundtrip_verified`. For notation equivalence details, see [Authoring Parity Notes](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/en/parity.md).
