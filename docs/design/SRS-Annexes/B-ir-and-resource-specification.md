# Annex B: IR and Resource Specification

| Item | Value |
| --- | --- |
| Document ID | PLG-SRS-001 Annex B |
| Parent | `docs/design/SRS.md` Section 3.2.1 (FR-IR-01..16), Appendix C (error ranges) |
| Version | 1.0 (baseline; decisions ADR-018 to ADR-047 applied) |
| Date | 2026-11-05 |
| Status | Complete for implementation. No item is open: every `PROPOSED` item is accepted (ADR-031), every issue is closed (ADR-044), numeric `[PD-B*]` tags are provisional defaults (ADR-028). Host-fact items tagged `[UNVERIFIED:G0-nn]` are gates (ADR-045). |
| Conventions | `00-conventions.md` (PLG-SRS-001). Requirement IDs: `IR-nn`, `RS-<KIND>-nn`, `CHK-nnnn`. |

Annex B is the contract between the configuration frontends (Y = `plugness-iac`, O = `plugness-onto`) and the core (P = `plugness`). It specifies the IR document, the resource envelope, the field-level `spec` of the 14 resource kinds plus `Extension`, canonicalization and hashing, merge and limit semantics at the IR level, the Live Schema annotations, the semantic and capability checks, the error code catalog, and the parameter catalog.

## 0 Reading Guide and Notation

### 0.1 Source and proposal marking

- `Src:` cites `Baseline` (the design baseline, Annex G) or a component acceptance criterion (`AC-POL-2`, a legacy key of a DR row, Annex G section 10).
- The tag **PROPOSED** marks text written beyond the original baseline. It is accepted by ADR-031 and is kept as a provenance mark. In field tables the tag has the form `PROPOSED[Pn]`; `Pn` points to the rationale list under the same table. In other tables the rationale is in the row.
- A number that no source gives and that the author could not derive is written `[PD-Bn]` and listed in Section 10.4. Each such number is a provisional default (ADR-028).
- The author did not verify any external product behavior. Host facts carry the `[UNVERIFIED:G0-nn]` tag from `docs/design/SRS.md` Appendix B.2. Such a tag marks a gate (ADR-045), not an open issue.

### 0.2 Field table columns

Every resource kind in Section 3 uses these columns.

| Column | Meaning |
| --- | --- |
| path | Key path under the resource. `spec.a.b` is a map key. `spec.a[]` is an element of a list or set. `spec.a{}` is a value of a map. |
| type | Type from Section 2.3 or a JSON type. `list<T>` is ordered. `set<T>` is unordered, unique, and sorted by the core (Section 4.3). `map<K,V>` is a JSON object. |
| req | `Y` required. `N` optional. `C` conditional (condition is in the constraints column). |
| default | Value that the core fills when the field is absent (normalization step N1, Section 4.2). `-` means no default: the field stays absent. |
| constraints | Allowed values, ranges, patterns, and cross-field rules. |
| grade | `x-plugness-mutability`: `immutable`, `tighten`, `free`, or `approval`. |
| apply | `x-plugness-apply`: `P1` next decision, `P2` next turn, `P3` next cycle, `P4` next session. An `immutable` field has `P4`. |
| merge | For `tighten` and `approval` fields: the value of `x-plugness-merge` (`intersect`, `min`, `max`, `stricter`, `union`; ADR-034). For all other fields: the frontend merge behavior (Section 5) (`replace` for scalars and lists, `deep` for maps and objects). `replace` and `deep` are informative and are not schema annotations. |
| comp | Component codes configured by the field. |
| ID | Requirement ID `RS-<KIND>-<nn>`. Each row states one obligation: the core shall accept the field only with the given type and constraints, shall fill the default, and shall annotate it as given. |

Table cell syntax: enumerations are written `{a, b, c}`. A pipe character inside a cell is written `\|`.

### 0.3 Terms used by this annex

| Term | Meaning |
| --- | --- |
| Surface syntax | Frontend constructs that do not exist in the IR: `use:`, `include:`, `$append:`, `$prepend:`, `rules:`, pack references, class-level rules, `--set`. |
| Normalization | The deterministic rewriting of an IR by the core before hashing (Section 4.2). |
| Closure | The set of resources reachable from a Blueprint by name references. |

---

## 1 The IR Document

The IR is a fully resolved set of resources. It has no surface syntax. The core accepts it from a frontend (`compile` result) or directly (`--frontend ir`, FR-IR-10).

### 1.1 Top-level fields

| Field | JSON type | Req | Constraints | Src | ID |
| --- | --- | --- | --- | --- | --- |
| `irVersion` | string | Y | Pattern `^plugness\.dev/ir/v[0-9]+((alpha\|beta)[0-9]+)?$`. This release supports exactly `plugness.dev/ir/v1alpha1`. Any other value is rejected with PLG-3001. | FR-IR-13 | IR-01 |
| `frontend` | object | Y | Keys `name`, `version`, `binarySha256` (all required, no other key). | Baseline | IR-02 |
| `frontend.name` | string | Y | Pattern `^[a-z][a-z0-9-]{0,31}$`. The names `yaml` and `onto` are the shipped frontends. The name `ir` is reserved for direct IR input. | Baseline | IR-02 |
| `frontend.version` | string | Y | Semantic version `^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$`. | Baseline | IR-02 |
| `frontend.binarySha256` | string | Y | 64 lowercase hexadecimal characters. For `name = ir` the value is the SHA-256 of the IR file. PROPOSED[P1] | Baseline | IR-02 |
| `inputs` | array of object | Y | May be empty only when `frontend.name = ir`. Sorted ascending by `path`, no duplicate `path`. Max 4096 entries. Each entry has `path` (string) and `sha256` (64 lowercase hex), no other key. | Baseline | IR-03 |
| `inputs[].path` | string | Y | A `ProjectPath` (Section 2.3), or a pack URI `plugness:pack/<name>@<int>` where `<name>` is a `Name` and `<int>` is a positive integer. For a pack URI, `sha256` is the content hash of the pack. PROPOSED[P2] | Baseline | IR-03 |
| `resources` | array of Resource | Y | 1 to 2048 entries. Exactly one entry has `kind = Project`. The pair (`kind`, `name`) is unique (FR-IR-03). Canonical order: Section 4.3. | FR-IR-03 | IR-04 |

Table rows in Section 1 that share one ID (IR-02, IR-03, IR-05, IR-16) form one requirement.

No other top-level key is allowed. An unknown top-level key is rejected with PLG-3002. PROPOSED[P3]

PROPOSED notes for 1.1:

| Tag | Rationale |
| --- | --- |
| P1 | The original design text fixes the hash only for frontends. A direct IR file has no frontend binary; hashing the file keeps the Fingerprint field defined. |
| P2 | Packs are inputs of a compile but are not files in the project. A pack URI keeps `inputs` complete (the original design text: "all input files") without inventing a file. The stale-snapshot check (FR-FEP-11) skips entries that start with `plugness:pack/`. |
| P3 | FR-IR-02 makes unknown keys in `spec` an error. The same strictness for the top level is needed so that a frontend cannot smuggle data outside `resources`. |

### 1.2 Resource entry

An entry of `resources[]` is the IR form of a resource envelope.

| Field | JSON type | Req | Constraints | Src | ID |
| --- | --- | --- | --- | --- | --- |
| `kind` | string | Y | One of `Project`, `Blueprint`, `Policy`, `Shield`, `Brief`, `Check`, `Connector`, `Egress`, `Routes`, `Budget`, `Operations`, `Knowledge`, `Cache`, `Watch`, `Extension`. | Baseline | IR-05 |
| `name` | string | Y | `Name` (Section 2.3). The `Project` resource name is the project name. | Baseline | IR-05 |
| `spec` | object | Y | Validated by the schema of `kind` (Section 3). Unknown keys are errors (PLG-3104). | FR-IR-02 | IR-05 |
| `origin` | object | N | Map from key path to `Origin` (Section 1.4). Required when `frontend.name` is not `ir` (PLG-3112 if a value has no origin). It is never part of `resources` for hashing. | FR-IR-11 | IR-05 |

The IR resource has no `apiVersion` and no `metadata`. The version is `irVersion`. The `metadata.description` of the surface envelope is not part of the IR; a frontend may keep it in the origin sidecar under the key `metadata.description`. PROPOSED[P4]

| Tag | Rationale |
| --- | --- |
| P4 | The original design text shows resource entries with only `kind`, `name`, `spec`, `origin`. The description is non-semantic, so it must not change the snapshot ID (S-05). |

### 1.3 IR-level requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-06 | The core shall reject an IR whose `irVersion` is not `plugness.dev/ir/v1alpha1`. | FR-IR-13 | PLG-3001, stage stops. | U: Given `irVersion` `plugness.dev/ir/v9` When validated Then PLG-3001. |
| IR-07 | The core shall reject an IR document that has a top-level key other than `irVersion`, `frontend`, `inputs`, `resources`. | PROPOSED[P3] | PLG-3002. | U: Given extra key `origin` at top level Then PLG-3002. |
| IR-08 | The core shall reject JSON `null` anywhere in an IR. An absent optional field means "not set". | PROPOSED[P5] | PLG-3005. | U: Given `"check": null` Then PLG-3005. |
| IR-09 | The core shall accept only integers as JSON numbers in `spec`. An integer shall be in the range -(2^53 - 1) to 2^53 - 1. A number with a fraction or exponent shall be rejected. | PROPOSED[P5]; Baseline | PLG-3004. | U: Given `max_turns: 10.5` Then PLG-3004. |
| IR-10 | The core shall validate every IR against the `spec` schema of each `kind`, whichever frontend produced it, and shall collect all schema errors of the document before it stops. | FR-IR-02 | PLG-31xx, PLG-30xx. | C: Given the corpus `conformance/ir/invalid/*` Then the diagnostic codes equal the expected set. |
| IR-11 | The core shall reject an IR that has no `Project` resource, or more than one. | PROPOSED[P6] | PLG-3113. | U. |
| IR-12 | The core shall reject an IR whose size exceeds `limits.ir_bytes` = 8388608 bytes, whose `resources` has more than 2048 entries, or whose nesting depth exceeds 32. | PROPOSED[P7]; [PD-B1] | PLG-3003. | U/P: Given a document of 8388609 bytes Then PLG-3003. |
| IR-13 | The `plugness-ir` crate shall expose only pure functions. It shall not read files, clocks, environment variables, or the network. File hashes, sizes, and modification times in `inputs` shall be supplied by `plugness-frontend` or the caller. | NFR-DC-01 | Compile-time dependency rule (I). | I. |
| IR-14 | The core shall run the stages in this order and shall stop at the first stage that has an error: (3') schema validation, (5') limit check, (6) semantic check, (7) capability check (on `plan` only), (8) pinning. Within a stage the core shall report all errors. | Baseline | See Section 7. | U. |
| IR-15 | `--frontend ir` shall read one IR JSON file. It shall give `origin` entries `{layer: project, source: <IR file path>}` to resources that have none. | FR-IR-10; PROPOSED[P8] | PLG-3002 for an unreadable structure. | U. |

| Tag | Rationale |
| --- | --- |
| P5 | The decision function uses no floating point. RFC 8785 serializes numbers as IEEE-754 doubles; restricting the IR to safe integers removes every cross-language number difference. Fractional quantities use integer units or decimal strings (Section 2.3). |
| P6 | The Project resource is the root of Domains, limits, classes, and backends. The sources define it as required for every project. A document without it cannot be checked against limits. |
| P7 | The sources give no IR size limit. FR-FEP-07 requires an output-size limit; the number is a provisional default (ADR-028). |
| P8 | The sources allow direct IR input but do not say what to do with the missing `origin` (FR-IR-11 requires an origin for every value). |

### 1.4 Origin format

`Origin` is the provenance of one value. It is excluded from the snapshot ID (FR-IR-05).

| Field | JSON type | Req | Constraints | Src | ID |
| --- | --- | --- | --- | --- | --- |
| `layer` | string | Y | One of `default` (Plugness defaults), `pack`, `project` (`plugness.yaml` or the onto entry file), `blueprint`, `run` (run arguments), `inferred` (ontology inference or grounding). | Baseline; `inferred` PROPOSED[P9] | IR-16 |
| `source` | string | Y | The file path (`ProjectPath`) for file layers, the pack URI `plugness:pack/<name>@<int>` for `pack`, the string `plugness:default` for `default`, the string `run:--set` for `run`. | Baseline | IR-16 |
| `keyPath` | string | N | The key path in `source` where the value was written, when it differs from the IR key path (for example `rules[0].apply.tools.references`). Syntax: Section 1.5. | Baseline | IR-16 |
| `line` | integer | N | 1-based line in `source`. | Baseline | IR-16 |
| `column` | integer | N | 1-based column in `source`. | Baseline | IR-16 |
| `subject` | string | N | Absolute IRI of the RDF subject (ontology frontend only). | Baseline | IR-16 |
| `derivation` | object | N | Ontology frontend only. Keys `rule` (string, rule ID) and `premises` (array of string, IRIs or triple identifiers, sorted). Required when `layer = inferred`. The core stores and returns it and does not interpret it. | FR-ONT-08 | IR-16 |

Per-frontend variants:

| Frontend | Required keys | Optional keys | Notes |
| --- | --- | --- | --- |
| `yaml` | `layer`, `source` | `keyPath`, `line`, `column` | `line` and `column` are required when `layer` is `project`, `blueprint`, or `run` and the value comes from a file (FR-YML-16). For `pack`, `keyPath` is required. PROPOSED[P9] |
| `onto` | `layer`, `source` | `subject`, `line`, `derivation` | `subject` is required for every value with `layer` other than `default`. `derivation` is required when `layer = inferred`. PROPOSED[P9] |
| `ir` | `layer`, `source` | all | Section 1.3 IR-15. |

| Tag | Rationale |
| --- | --- |
| P9 | The sources list `layer`, `source` and the optional `line`, `column`, `subject`, `derivation`. The enumeration of layers (the original design text gives the merge layers; ontology values need a layer for inferred values) and the conditional requirements are added so that the core can validate origin without knowing the frontend. |

### 1.5 Origin map and key path syntax

The `origin` member of a resource maps IR key paths (relative to the resource, starting with `spec`) to `Origin` objects.

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-17 | A key path shall be a dot-separated list of segments. A map key is written as itself. An element of a `list<T>` is written `[n]` with a zero-based index. An element of a `set<T>` is written `[<canonical value>]` after the path of the set, for example `spec.tools[Read]` and `spec.domains[default].paths`. The canonical value is the element itself for a scalar element (a string as it is, an integer in decimal digits) and the value of the sort key of Section 4.3 (`id`, `to`, or `name`) for an object element. A canonical value that contains `]`, `\`, `"`, white space, or a control character shall be written as a JSON string literal (double quotes, JSON escapes), for example `spec.tools["my tool"]`; every other value is written bare. A map key that contains `.`, `[`, `]`, or `\` shall be written with a backslash before each such character. | PROPOSED[P10]; ADR-042 (d) | PLG-3112 for a syntax error. | U: Given the set `["Read","Write"]` at `spec.tools` When the origin of the first element is addressed Then the key path is `spec.tools[Read]`. |
| IR-18 | Every leaf value (scalar, empty array, empty object) of a `spec` shall have an origin entry at its key path, or at the nearest ancestor key path that has an entry. | FR-IR-11, AC-RBL-7 | PLG-3112 naming the key path. | U: Given a `spec.tools` value without an entry for `spec.tools` or `spec` Then PLG-3112. |
| IR-19 | A default value that the core filled during normalization (step N1) shall get the origin `{layer: default, source: plugness:default}`. | AC-RBL-7; PROPOSED[P11] | - | U. |

| Tag | Rationale |
| --- | --- |
| P10 | The IR example in the original design text uses dot paths (`spec.class`). The escape and index rules are needed because pricing model names and tool names can contain dots. A set element is addressed by its value, not by a position, so that the key path does not change when another element is added (ADR-042 (d)). |
| P11 | Defaults filled by the core are resolved values and need an origin; the reserved `plugness:default` source keeps `provenance` answers complete. |

### 1.6 Origin sidecar file

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-20 | At pinning (stage 8) the core shall write the origin data of the snapshot to `.plugness/state/snapshots/<id>.origin.json`, where `<id>` is the 64-character hexadecimal digest of the snapshot ID (without the `sha256:` prefix, because `:` is not valid in Windows file names). | FR-IR-11; PROPOSED[P12] | PLG-8004. | U/E. |
| IR-21 | The sidecar shall be a JSON object with exactly these members: `snapshotId` (string `sha256:<hex>`), `irVersion`, `frontend` (as in the IR), `inputs` (as in the IR, with `size` integer and `mtimeMs` integer added by the core per file entry), and `origins` (object mapping `<Kind>/<name>` to the resource's origin map after normalization). The file shall be written in RFC 8785 canonical form. | Baseline; PROPOSED[P12] | PLG-8004. | U. |
| IR-22 | The sidecar is not part of the snapshot ID. Two sidecars for the same snapshot ID may differ. The sidecar written last for an ID shall replace the earlier one atomically (write temporary file, then rename or replace). | FR-IR-05 | PLG-8004. | F: kill during write leaves either the old or the new file. |

| Tag | Rationale |
| --- | --- |
| P12 | The sources give the file name pattern `snapshots/<id>.origin.json` and say the Reader's `provenance` reads it. Content layout, the file-name form of the ID, and the `size`/`mtimeMs` fields for the hook freshness check are added. |

### 1.7 Example IR (non-normative)

```json
{
  "irVersion": "plugness.dev/ir/v1alpha1",
  "frontend": {"name": "yaml", "version": "0.1.0", "binarySha256": "9f2c0000000000000000000000000000000000000000000000000000000000a1"},
  "inputs": [
    {"path": ".plugness/blueprints/coder.yaml", "sha256": "1c00000000000000000000000000000000000000000000000000000000000001"},
    {"path": "plugness.yaml", "sha256": "2d00000000000000000000000000000000000000000000000000000000000002"},
    {"path": "plugness:pack/starter@1", "sha256": "3e00000000000000000000000000000000000000000000000000000000000003"}
  ],
  "resources": [
    {
      "kind": "Blueprint",
      "name": "coder",
      "spec": {"class": "standard", "instructions": "Fix the code so that the repository tests pass.", "tools": ["Bash", "Read", "Write"], "fence": {"fs": "workcell", "net": "off", "shell": "on"}, "policy": ["code-worker-policy"]},
      "origin": {
        "spec.class": {"layer": "pack", "source": "plugness:pack/starter@1", "keyPath": "spec.class"},
        "spec.tools": {"layer": "blueprint", "source": ".plugness/blueprints/coder.yaml", "line": 9, "column": 3}
      }
    }
  ]
}
```

The example is abbreviated: a valid IR also contains the `Project` resource and the filled defaults of Section 3.

---

## 2 Resource Envelope, Naming, and Common Types

### 2.1 Envelope

The surface (YAML) envelope is `apiVersion`, `kind`, `metadata`, `spec`. The IR keeps `kind`, `name` (= `metadata.name`), and `spec`.

| Surface field | Type | Req | Constraints | IR form | Src | ID |
| --- | --- | --- | --- | --- | --- | --- |
| `apiVersion` | string | Y | `plugness/v1alpha1` is the only value in this release. An older value is accepted with a warning only after `plugness migrate` rules exist; no older value exists yet. | Dropped; replaced by `irVersion`. | Baseline | RS-ENV-01 |
| `kind` | string | Y | One of the 15 kinds of Section 1.2. | `kind` | Baseline | RS-ENV-02 |
| `metadata.name` | string | Y | `Name`. The pair (`kind`, `name`) is unique in a project. | `name` | FR-IR-03 | RS-ENV-03 |
| `metadata.description` | string | N | 1 to 512 characters. | Not in IR (sidecar only). PROPOSED[P4] | Baseline | RS-ENV-04 |
| `spec` | object | Y | Per kind. Unknown keys are errors with a "did you mean" hint. | `spec` | FR-YML-07 | RS-ENV-05 |

### 2.2 Envelope and naming requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-ENV-06 | The core shall accept a `name` only if it matches `^[a-z0-9-]{1,64}$` and does not start with `-`. | FR-IR-03; leading-hyphen rule PROPOSED[P13] | PLG-3108. | U/P: names of 64 and 65 characters; leading hyphen. |
| RS-ENV-07 | The core shall reject a second resource with the same (`kind`, `name`). | FR-IR-03 | PLG-3109 (stage 3'); PLG-4002 when found at reference resolution. | U. |
| RS-ENV-08 | A reference from one resource to another by name shall name a resource of the expected kind. A reference to an absent name shall be PLG-4001. A reference to a name of another kind shall be PLG-4003. | Baseline | PLG-4001, PLG-4003. | U. |
| RS-ENV-09 | Names of different kinds are independent: `Policy/x` and `Check/x` may coexist. | Baseline | - | U. |
| RS-ENV-10 | The folder name of a kind in the YAML layout is the plural lower-case form (`blueprints/`, `policies/`, `shields/`, `briefs/`, `checks/`, `connectors/`, `egress/`, `routes/`, `budgets/`, `operations/`, `knowledge/`, `caches/`, `watch/`). The folder is a frontend concern and is not part of the IR. | Baseline | - | I. |
| RS-ENV-11 | Resource kinds `Project`, `Routes`, `Operations`, `Watch` are expected to be singletons in practice but the core shall allow several resources of these kinds with different names, except `Project`, which shall be unique (IR-11). Two `Operations` or two `Watch` resources shall be reported by PLG-6022 (error). | PROPOSED[P14] | PLG-6022. | U. |

| Tag | Rationale |
| --- | --- |
| P13 | A leading hyphen can be taken for an option on the CLI (`plugness run -x`). The sources say "lowercase letters, digits and hyphens". |
| P14 | The sources do not say whether global kinds are singletons. Two competing `Operations` resources would give two dispatch rule sets; the daemon would have to choose. |

### 2.3 Common types

These types are used in the field tables. The core shall validate them in step 3'.

| ID | Type | Definition | Normalization | Src |
| --- | --- | --- | --- | --- |
| RS-TYPE-01 | `Name` | String, `^[a-z0-9-]{1,64}$`, no leading `-`. | none | FR-IR-03 |
| RS-TYPE-02 | `DomainId` | Same as `Name`. | none | Baseline |
| RS-TYPE-03 | `Handle` | `<name>@<domain>`: `^[a-z0-9][a-z0-9-]{0,63}@[a-z0-9][a-z0-9-]{0,63}$`. | none | AC-HDL-1; the exact pattern PROPOSED[P15] |
| RS-TYPE-04 | `ToolName` | String of 1 to 128 characters without whitespace and control characters. A wildcard character (`*`, `?`, `[`, `]`, `{`, `}`) is accepted by the schema and rejected by check PLG-6002. A connector tool is written `<connector-name>.<tool-name>`. PROPOSED[P16] | none | AC-TPT-1, FR-IR-08 |
| RS-TYPE-05 | `RuleId` | String, `^[a-z0-9][a-z0-9_-]{0,63}$`. | none | Baseline |
| RS-TYPE-06 | `Duration` | String, `^[1-9][0-9]*(ms\|s\|m\|h\|d)$`, value between 1 ms and 3650 d. Canonical form: the largest unit that divides the value exactly (`120s` becomes `2m`; `1500ms` stays). | N3 | Baseline; canonical form PROPOSED[P17] |
| RS-TYPE-07 | `UsdAmount` | String, `^(0\|[1-9][0-9]*)(\.[0-9]{1,6})?$`, at most 6 fractional digits. Canonical form has no trailing fractional zeros (`2.00` becomes `2`). The runtime converts to integer micro-USD. | N4 | Baseline; PROPOSED[P18] |
| RS-TYPE-08 | `SecretRef` | String, `^secret://[a-z0-9][a-z0-9_-]{0,63}$`. | none | FR-YML-06; character set PROPOSED[P19] |
| RS-TYPE-09 | `ProjectPath` | A relative POSIX path: separator `/` only, no leading `/`, no drive letter, no empty segment, no `.` segment except the whole value `.`, no `..` segment, no backslash, no NUL or control character, no segment that is a Windows reserved name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, case-insensitive, with or without extension), no segment that ends in `.` or space, at most 240 characters. The value `.` denotes the project root. A trailing `/` is removed by normalization. | N5 | AC-WCL-6, NFR-PORT-02; limits PROPOSED[P20] |
| RS-TYPE-10 | `FileUri` | `file://` followed by a `ProjectPath`. It is a data reference; the file content is not part of the snapshot. | none | Baseline |
| RS-TYPE-11 | `HostPattern` | A DNS host name in lower case (IDNA A-label form), `^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*$`, at most 253 characters; or `*.` followed by such a name (matches any subdomain of depth 1 or more and not the apex). | none | AC-EGR-5; PROPOSED[P21] |
| RS-TYPE-12 | `Glob` | String of 1 to 512 characters. Segments separated by `/`. `*` matches any characters inside one segment. `**` as a whole segment matches zero or more segments. `?` matches one character inside a segment. Brackets, braces, and backslash escapes are not supported (PLG-3107, IR-60). | none | Baseline; grammar PROPOSED[P22] |
| RS-TYPE-13 | `Regex` | String of 1 to 1024 characters in one linear-time dialect (ADR-042 (b)): matching time is linear in the input length; no back-references; no look-around; no inline flags (a group of the form `(?flags)` or `(?flags:...)` is rejected, so a case-insensitive pattern spells out each letter, for example `[aA]`); no possessive quantifiers; bounded repetition at most 1000. The non-capturing group `(?:...)`, character classes, the word boundary `\b`, alternation, and the quantifiers `*`, `+`, `?`, `{n,m}` are allowed. Matching is case-sensitive and unanchored unless the pattern says otherwise (a field row may say "whole string"). The core shall reject a pattern that the engine cannot compile or that uses a feature outside this list (PLG-3107). | none | Baseline; dialect PROPOSED[P23]; ADR-042 (b) |
| RS-TYPE-14 | `Level` | Enumeration `{L0, L1, L2, L3}`, ordered `L0 < L1 < L2 < L3`. | none | AC-EGR-2 |
| RS-TYPE-15 | `Sha256` | 64 lowercase hexadecimal characters. | none | Baseline |
| RS-TYPE-16 | `Permille` | Integer 0 to 1000. Classifier scores and thresholds. | none | Baseline |
| RS-TYPE-17 | `TaskType` | String, `^[a-z][a-z0-9_-]{0,63}$`. | none | AC-RTR-1; PROPOSED[P24] |
| RS-TYPE-18 | `MimeType` | String, `^[a-z]+/[a-z0-9.+-]+$`, lower case. | none | AC-ISH-2; PROPOSED[P24] |
| RS-TYPE-19 | `Url` | Absolute URL string with scheme `http` or `https`, no userinfo. | none | AC-WCH-3; PROPOSED[P24] |
| RS-TYPE-20 | `JsonSchemaSubset` | A JSON Schema object (2020-12 vocabulary). Allowed keywords: `type`, `properties`, `required`, `additionalProperties`, `items`, `prefixItems`, `enum`, `const`, `minLength`, `maxLength`, `pattern` (`Regex`), `minimum`, `maximum`, `minItems`, `maxItems`, `uniqueItems`, `anyOf`, `oneOf`, `allOf`, `not`, `title`, `description`. Forbidden: `$ref`, `$dynamicRef`, `$id`, `$anchor`, `$defs`, `$schema`, `format`. Numbers inside the schema shall be integers. Maximum nesting depth 16, maximum size 65536 bytes. The `required` array at every depth is a sorted set of strings (ADR-042 (c)): the core shall sort its elements in ascending UTF-16 code unit order during normalization (step N2) and shall reject a duplicate element (PLG-3110). | N2 (`required`) | AC-OCK-1, AC-PCN-1; PROPOSED[P25]; ADR-042 (c) |
| RS-TYPE-21 | `list<T>` | JSON array; order is significant. | none | - |
| RS-TYPE-22 | `set<T>` | JSON array; the core removes order significance by sorting (Section 4.3). A duplicate element is an error (PLG-3110). | N2 | FR-IR-05 |
| RS-TYPE-23 | `map<K,V>` | JSON object; keys are sorted by RFC 8785. | none | - |
| RS-TYPE-24 | `on/off` values | The strings `"on"` and `"off"`. YAML 1.2 core schema reads unquoted `on` and `off` as strings, so the IR uses strings, not booleans. | none | Baseline; YAML 1.2 |

| Tag | Rationale |
| --- | --- |
| P15 | AC-HDL-1 says "regular expression" for `name@domain` without giving it. The pattern follows `Name`. |
| P16 | AC-TPT-1 forbids wildcards, and FR-IR-08 makes the wildcard check a semantic check (PLG-6002), so the schema type must let the wildcard through to be reported there. The canonical connector tool name is needed by Policy rules and `Blueprint.tools`. |
| P17 | S-05 requires equal meaning to give an equal snapshot. `120s` and `2m` mean the same. |
| P18 | The original design text forbids floating point for money. The YAML example writes `2.00`; a decimal string avoids a floating point value in the IR. |
| P19 | The source says `secret://<name>` without a character set. |
| P20 | The sources require rejecting `..`, reserved names and long paths (AC-WCL-6). The numeric limit 240 leaves room under the Windows 260 limit for `{workcell_root}/{domain}/{task_id}` prefixes [PD-B2]. |
| P21 | AC-EGR-5 gives "allow list" without syntax. |
| P22 | The original design text uses `glob` without syntax. The smallest grammar that covers the examples is given. |
| P23 | The original design text requires a non-backtracking engine; the dialect restrictions follow. |
| P24 | Types used by fields whose sources give only the semantics. |
| P25 | The sources require JSON Schema for Check output and Connector input without naming a draft or subset. The subset removes references (no remote content) and `format` (no implementation-defined validation). |

---
## 3 Resource Kinds

### 3.0 Rules that apply to all kinds

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-ENV-12 | The core shall fill every default in the field tables of this section during normalization (step N1) before it hashes the IR. A frontend may emit a default explicitly or omit it; both shall give the same snapshot ID. | FR-IR-05, S-05; PROPOSED[P26] | - | C: two IRs that differ only in explicit defaults have equal IDs. |
| RS-ENV-13 | A field marked `C` (conditional) shall be accepted only when its condition holds. A violated condition shall be reported as PLG-3114. | PROPOSED[P26] | PLG-3114. | U. |
| RS-ENV-14 | The core shall generate one JSON Schema per kind from the Rust resource types, with the three `x-plugness-*` annotations of Section 6 on every property, and shall write them to `schema/ir/<kind>.schema.json` in the repository and to `.plugness/schema/<kind>.schema.json` on `schema export`. CI shall fail when the stored schema differs from the generated one. | FR-IR-12, EI-5 | CI failure. | I. |
| RS-ENV-15 | Every JSON Schema object node of a `spec` shall set `additionalProperties: false`. | FR-IR-02 | PLG-3104. | U. |

| Tag | Rationale |
| --- | --- |
| P26 | The sources say the IR has "all values fixed" and that the snapshot ID is independent of frontend (S-05). They do not say who fills defaults. The core must be able to, because a hand-written IR (`--frontend ir`) cannot be trusted to include them. |

Verification for all field tables: U. Given a document that violates the row's type or constraint When the core validates it Then it reports the code PLG-3106 (type), PLG-3107 (range, pattern), PLG-3111 (enumeration), PLG-3105 (missing required), PLG-3114 (condition) at the key path, and a document that satisfies every row passes. C: the corpus `conformance/ir/` holds one valid and one invalid document per row.

---

### 3.1 Project (`kind: Project`)

Components: DOM, WCL, CLS, CRB, LDG, ART, HUB, ATT, CTL, SVL, TRL, FPR. Src: Baseline. Milestone: M0 (IR), M1 (YAML), M1b (ontology). Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.domains` | set<Domain> | Y | - | 1 to 256 entries; `id` unique; sorted by `id` | immutable | P4 | replace | DOM | RS-PROJECT-01 |
| `spec.domains[].id` | DomainId | Y | - | unique among domains | immutable | P4 | replace | DOM | RS-PROJECT-02 |
| `spec.domains[].paths` | set<ProjectPath> | N | `["."]` | no path of one domain equals or contains a path of another (PLG-6011) | immutable | P4 | replace | DOM, WCL | RS-PROJECT-03 |
| `spec.default_domain` | DomainId | N | - | shall equal one `domains[].id`. Used when a headless session cannot determine the Domain. Absent means "no default": every such call is denied. PROPOSED[P27] | immutable | P4 | replace | DOM | RS-PROJECT-04 |
| `spec.use`, `spec.include`, `spec.rules` | - | - | - | Surface syntax. They shall not appear in the IR (PLG-3104). | - | - | - | - | RS-PROJECT-05 |
| `spec.workcell.root` | ProjectPath | N | `.plugness/state/workcells` | not `.`; path of workcell is `{root}/{domain}/{task_id}` (AC-WCL-1) | immutable | P4 | deep | WCL | RS-PROJECT-06 |
| `spec.workcell.mode` | enum {worktree, copy, auto} | N | `auto` | `auto`: git worktree when the target is a git repository, else directory copy (AC-WCL-2, 3). The resolved mode is recorded in the Fingerprint. | immutable | P4 | deep | WCL | RS-PROJECT-07 |
| `spec.classes` | map<Name, Class> | Y | pack-provided (IR carries the entries) | at least 1 entry; every `Blueprint.spec.class` shall name an entry (PLG-4001) | immutable | P4 | deep | CLS | RS-PROJECT-08 |
| `spec.classes{}.model` | string | Y | - | 1 to 128 characters; the host adapter validates the name against the host manifest [UNVERIFIED:G0-03] | approval | P2 | replace | CLS | RS-PROJECT-09 |
| `spec.classes{}.effort` | string | N | - | 1 to 32 characters; host-defined reasoning effort name; absent means host default. PROPOSED[P28] | approval | P2 | replace | CLS | RS-PROJECT-10 |
| `spec.classes{}.max_turns` | integer | Y | - | 1 to 10000; counted by the Turn loop (AC-CLS-2) | tighten | P2 | min | CLS | RS-PROJECT-11 |
| `spec.backends` | map<BackendKey, BackendDecl> | N | `{}` (all built-in) | keys exactly: `ledger`, `queue`, `trail`, `artifact`, `cache`, `secret`, `index`, `metrics`, `notifier`, `scanner`, `classifier`, `live`. Unknown key: PLG-3104. See table 3.1.1. PROPOSED[P36] | immutable | P4 | deep | LDG, HUB, TRL, ART, RCH, CRB, KIX, WCH, ATT, OSH, ISH, LIV | RS-PROJECT-12 |
| `spec.backends{}.extension` | Name | N | - | absent means the built-in implementation. If present it names an `Extension` of type `backend` (or `scanner` for key `scanner`, `classifier` for key `classifier`) (PLG-4003 otherwise) | immutable | P4 | replace | as key | RS-PROJECT-13 |
| `spec.backends{}.options` | map<string, string or integer or boolean> | N | `{}` | at most 32 entries; values pass the secret scan (CHK-6005); secrets are given as `SecretRef` strings | immutable | P4 | deep | as key | RS-PROJECT-14 |
| `spec.requires.egress` | Level | N | `L1` | Project minimum enforcement level for the Egress Proxy | immutable | P4 | replace | EGR, WEB | RS-PROJECT-15 |
| `spec.requires.fence` | Level | N | - | minimum enforcement level for the Tool Fence. PROPOSED[P29] | immutable | P4 | replace | FNC | RS-PROJECT-16 |
| `spec.requires.policy` | Level | N | - | minimum enforcement level for the Action Policy. PROPOSED[P29] | immutable | P4 | replace | POL | RS-PROJECT-17 |
| `spec.requires.hosts` | map<HostId, HostRange> | N | `{}` | key `HostId` is `claude` or `codex` (ADR-038). Start is refused when the measured host binary version is outside the range. | immutable | P4 | deep | FPR | RS-PROJECT-18 |
| `spec.requires.hosts{}.min` | Semver | N | - | inclusive lower bound. PROPOSED[P30] | immutable | P4 | replace | FPR | RS-PROJECT-19 |
| `spec.requires.hosts{}.max` | Semver | N | - | inclusive upper bound. PROPOSED[P30] | immutable | P4 | replace | FPR | RS-PROJECT-20 |
| `spec.limits` | object | N | - | ceilings that lower layers cannot exceed (X-08). Evaluated by Section 5. Absent means no ceiling. | immutable | P4 | deep | RBL | RS-PROJECT-21 |
| `spec.limits.tools` | set<ToolName> | N | - | every `Blueprint.tools` and `Blueprint.delegate[].tools` entry shall be an element. PROPOSED[P31] | immutable | P4 | intersect | TPT, DSP | RS-PROJECT-22 |
| `spec.limits.fence.fs` | enum {read_only, workcell, paths} | N | - | most permissive `fence.fs` allowed. Order of permissiveness: `read_only` < `workcell` < `paths`. PROPOSED[P31] | immutable | P4 | stricter | FNC | RS-PROJECT-23 |
| `spec.limits.fence.shell` | enum {on, off} | N | - | `off` forbids `fence.shell: on`. PROPOSED[P31] | immutable | P4 | stricter | FNC | RS-PROJECT-24 |
| `spec.limits.net.web` | enum {on, off} | N | - | `off` forbids `Blueprint.web: on`. PROPOSED[P31] | immutable | P4 | stricter | WEB | RS-PROJECT-25 |
| `spec.limits.net.allow` | set<HostPattern> | N | - | every `Egress.allow` entry shall be covered by an element (a host is covered by an equal pattern or by a `*.` pattern that matches it). PROPOSED[P31] | immutable | P4 | intersect | EGR | RS-PROJECT-26 |
| `spec.limits.net.max_response_bytes` | integer | N | - | 1 to 2147483647; `Egress.max_response_bytes` shall not exceed it. PROPOSED[P31] | immutable | P4 | min | EGR | RS-PROJECT-27 |
| `spec.limits.requires.egress` | Level | N | - | floor: `Blueprint.requires.egress` and `Egress.requires` shall be at least this level. PROPOSED[P31] | immutable | P4 | max | EGR | RS-PROJECT-28 |
| `spec.limits.requires.fence` | Level | N | - | floor for `Blueprint.requires.fence`. PROPOSED[P31] | immutable | P4 | max | FNC | RS-PROJECT-29 |
| `spec.limits.requires.policy` | Level | N | - | floor for `Blueprint.requires.policy`. PROPOSED[P31] | immutable | P4 | max | POL | RS-PROJECT-30 |
| `spec.limits.budget.session_usd` | UsdAmount | N | - | `Budget.limits.session_usd` shall not exceed it PROPOSED[P31] | immutable | P4 | min | BUD | RS-PROJECT-31 |
| `spec.limits.budget.task_usd` | UsdAmount | N | - | same for `task_usd` PROPOSED[P31] | immutable | P4 | min | BUD | RS-PROJECT-32 |
| `spec.limits.budget.domain_usd` | UsdAmount | N | - | same for `domain_usd`. PROPOSED[P32] | immutable | P4 | min | BUD | RS-PROJECT-33 |
| `spec.limits.budget.day_usd` | UsdAmount | N | - | same for `day_usd` PROPOSED[P31] | immutable | P4 | min | BUD | RS-PROJECT-34 |
| `spec.limits.max_turns` | integer | N | - | 1 to 10000; every `classes{}.max_turns` shall not exceed it. PROPOSED[P31] | immutable | P4 | min | CLS | RS-PROJECT-35 |
| `spec.limits.link_depth` | integer | N | - | 1 to 16; every `Blueprint.links.max_depth` shall not exceed it. PROPOSED[P31] | immutable | P4 | min | LNK | RS-PROJECT-36 |
| `spec.limits.deny_rules` | list<PolicyRule> | N | `[]` | each rule shall have `decide: deny` (PLG-3107). The rules are evaluated before every `Policy` and no lower layer can remove them (Section 3.3, RS-POLICY-29). Rule IDs shall be unique in the list. This is how the `starter` pack protects the operator sub-command denial (FR-YML-11). PROPOSED[P33] | immutable | P4 | replace | POL, CRB | RS-PROJECT-37 |
| `spec.approvals.timeout` | Duration | N | `15m` | time after which an unanswered approval request is denied (AC-ATT-2) | free | P1 | replace | ATT | RS-PROJECT-38 |
| `spec.approvals.grant_ttl` | Duration | N | `10m` | life of the one-time grant that Human Attach gives to a retried headless call; the grant is consumed by the first matching call (DR-ATT-11). Accepted (ADR-085) | free | P1 | replace | ATT | RS-PROJECT-54 |
| `spec.approvals.notify` | enum {stdout, file, webhook} | N | `stdout` | Notifier channel (AC-ATT-7). `webhook` sends data off the machine and is allowed only here (NFR-SEC-09). | immutable | P4 | replace | ATT | RS-PROJECT-39 |
| `spec.approvals.notify_target` | string | C | - | required when `notify` is `file` (a `ProjectPath`) or `webhook` (a `Url`); forbidden when `stdout` (PLG-3114). PROPOSED[P34] | immutable | P4 | replace | ATT | RS-PROJECT-40 |
| `spec.control.allow` | set<enum {stop, pause, resume, steer, change-class}> | N | all five | commands that Agent Control accepts (AC-CTL-1, AC-CTL-7). The list of commands is immutable. Accepted (ADR-019); see ISS-B-04. | immutable | P4 | replace | CTL | RS-PROJECT-41 |
| `spec.control.issuers` | set<enum {operator, main_agent, library}> | N | `[operator]` | principals that may issue a command; the daemon checks the issuer against this set (AC-CTL-7). PROPOSED[P35]; accepted (ADR-019) | immutable | P4 | replace | CTL | RS-PROJECT-42 |
| `spec.control.stop_grace` | Duration | N | `10s` | time between a stop request and the forced end of the host process; the stop flag denies every later decision at once (DR-CTL-03). Accepted (ADR-085) | immutable | P4 | replace | CTL | RS-PROJECT-53 |
| `spec.retention.trail` | Duration | N | `365d` | Trail retention (A-13, NFR-DATA-04) | immutable | P4 | deep | TRL | RS-PROJECT-43 |
| `spec.retention.ledger` | Duration | N | `365d` | Ledger retention | immutable | P4 | deep | LDG | RS-PROJECT-44 |
| `spec.retention.sessions` | Duration | N | `30d` | session volume and workcell artifact retention | immutable | P4 | deep | SVL | RS-PROJECT-45 |
| `spec.retention.payload` | enum {full, redacted, hash_only} | N | `redacted` | payload storage mode in Trail, Ledger, session files | immutable | P4 | deep | TRL, SVL | RS-PROJECT-46 |
| `spec.hooks.timeout` | Duration | N | `2s` | per-call timeout of a headless hook. A timeout on a security event denies (ADR-007). | immutable | P4 | deep | POL, TRL | RS-PROJECT-47 |
| `spec.hooks.observe_fail_open` | boolean | N | `false` | when true, an observation-only event may fail open. Security events always fail closed. | immutable | P4 | deep | TRL | RS-PROJECT-48 |

PROPOSED notes for 3.1:

| Tag | Rationale |
| --- | --- |
| P27 | AC-DOM-6 requires "the Project default Domain" but the original design text has no field for it. The YAML frontend is expected to set it when exactly one Domain is declared, so `domains: [default]` stays a working start. |
| P28 | AC-CLS-1 names "reasoning effort" without a value set. The names differ by host, so the IR holds an opaque string. |
| P29 | AC-FNC-3 and the original design text (`guardrails.enforcement: required` adds a level to `Blueprint.requires`) need level fields for Fence and Policy; the original design text shows the same two components with required levels. Only `egress` is given a default in the sources. |
| P30 | The original design text says `Project.requires.hosts` gives the allowed version range; the range syntax is not given. Two inclusive bounds avoid inventing a range grammar. |
| P31 | The sources say `limits` "include tool set, network, enforcement level, budget" and give no key names. The names follow the checked fields of Blueprint, Egress, Budget, Class. |
| P32 | AC-BUD-5 names four units (session, task, Domain, day); the YAML example shows three of them. |
| P33 | The original design text says the starter pack's deny rules are protected by `limits` so that lower layers cannot delete them. No field is given. |
| P34 | The sources say the Notifier may be stdout, file, or webhook but give no target field. |
| P35 | AC-CTL-7 checks "the issuer" against `Project.control.allow`, while the original design text shows `allow` filled with command names. Both cannot hold for one list; a second field resolves it (ISS-B-04). Accepted (ADR-019). |

#### 3.1.1 Backend keys

| Key | Interface | Built-in default | Extension type | Src |
| --- | --- | --- | --- | --- |
| `ledger` | `LedgerStore` | SQLite | `backend` | AC-LDG-5 |
| `queue` | `QueueStore` | SQLite queue | `backend` | AC-HUB-1 |
| `trail` | `TrailStore` | SQLite | `backend` | Baseline |
| `artifact` | `ArtifactStore` | local directory `.plugness/state/artifacts` | `backend` | AC-ART-4 |
| `cache` | `CacheStore` | SQLite | `backend` | Baseline |
| `secret` | `SecretStore` | environment variables and files | `backend` | AC-CRB-6 |
| `index` | `IndexStore` | SQLite FTS5 keyword index | `backend` | AC-KIX-5 |
| `metrics` | `MetricsSink` | memory plus OTLP export | `backend` | Baseline |
| `notifier` | `Notifier` | standard output, file, webhook (by `approvals.notify`) | `backend` | AC-ATT-7 |
| `scanner` | `Scanner` | built-in secret comparison and PII regular expressions | `scanner` | AC-OSH-1, 2 |
| `classifier` | `Classifier` | none (rules only) | `classifier` | Baseline |
| `live` | `LiveStore` | files under `.plugness/live/` | `backend` | Baseline |

The key names are PROPOSED[P36]; the original design text uses `Project.backends.artifact`, `.secret`, `.ledger` and interface names.

| Tag | Rationale |
| --- | --- |
| P36 | The original design text says "interface name to adapter declaration" but uses short keys elsewhere. The short lower-case key list is the closed set that makes the "unknown key" rule checkable. |

#### 3.1.2 Project-level requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-PROJECT-49 | A `Blueprint.spec.domains` entry and every other Domain reference shall name an entry of `Project.spec.domains[].id`. | AC-DOM-1 | PLG-4004. | U. |
| RS-PROJECT-50 | The core shall compare every limit of `spec.limits` with the resolved values as defined in Section 5 and shall report a value that exceeds a limit as PLG-5101. | FR-IR-04, AC-RBL-6 | PLG-5101. | U. |
| RS-PROJECT-51 | `spec.hooks.timeout` shall not exceed the hook timeout declared in the capability manifest of the target host. | Baseline; PROPOSED[P37] | PLG-7006 at `plan`. | U/E. |
| RS-PROJECT-52 | `spec.retention` shall not shorten the Trail below the longest `Ledger` retention. | PROPOSED[P37] | PLG-3115. | U. |

| Tag | Rationale |
| --- | --- |
| P37 | RS-PROJECT-51: a hook that times out later than the host kills it cannot fail closed by itself (G0-01 plan B). RS-PROJECT-52: a Ledger task whose Trail record is gone cannot be audited (FR-TRL, NFR-DATA-04). |

---

### 3.2 Blueprint (`kind: Blueprint`)

Components: BPT, TPT, HDL, DSP, WEB, FNC, LNK, CRB, SWS, INS, KIX, RCH, BUD, OCK, POL, ISH, OSH, CLS. Src: Baseline. Milestone: M0-M1b (core fields), M3 (delegation, links), M5 (secrets). Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.use` | - | - | - | Surface syntax; shall not appear in the IR (PLG-3104) | - | - | - | - | RS-BLUEPRINT-01 |
| `spec.purpose` | string | N | - | 1 to 512 characters; role purpose returned by the Reader operation `role`. PROPOSED[P38] | immutable | P4 | replace | BPT, RDR | RS-BLUEPRINT-02 |
| `spec.handle` | Handle | N | - | unique among Blueprints (PLG-6015); domain part shall be an element of `spec.domains` (PLG-6015) | immutable | P4 | replace | HDL | RS-BLUEPRINT-03 |
| `spec.instructions` | string | Y | - | 1 to 65536 bytes UTF-8, static text without state; a `file://` reference is resolved by the frontend, which puts the text here and the file in `inputs`. Size limit [PD-B3]. | immutable | P4 | replace | BPT | RS-BLUEPRINT-04 |
| `spec.class` | string (Name) | N | `standard` | shall name `Project.spec.classes` entry (PLG-4001). Changed in a session only by Agent Control `change-class`. | approval | P2 | replace | CLS | RS-BLUEPRINT-05 |
| `spec.tools` | set<ToolName> | Y | - | 0 to 256 entries, explicit names only; wildcards are PLG-6002; each entry is a host built-in tool or `<connector>.<tool>` of an existing `Connector` (PLG-4001) | immutable | P4 | replace | TPT | RS-BLUEPRINT-06 |
| `spec.fence` | object | N | `{fs: workcell, net: off, shell: off}` | keys `fs`, `net`, `shell`, `paths` | immutable | P4 | deep | FNC | RS-BLUEPRINT-07 |
| `spec.fence.fs` | enum {read_only, workcell, paths} | N | `workcell` | `read_only`: no file writes; `workcell`: writes inside the workcell; `paths`: writes only under `fence.paths` | immutable | P4 | deep | FNC | RS-BLUEPRINT-08 |
| `spec.fence.paths` | set<ProjectPath> | C | - | required and non-empty when `fs = paths`; forbidden otherwise (PLG-3114). Paths are relative to the workcell root. PROPOSED[P39] | immutable | P4 | deep | FNC | RS-BLUEPRINT-09 |
| `spec.fence.net` | enum {off, egress} | N | `off` | `egress`: network only through the Egress Proxy; requires `spec.egress` (CHK-6010). PROPOSED[P40] | immutable | P4 | deep | FNC, EGR | RS-BLUEPRINT-10 |
| `spec.fence.shell` | enum {on, off} | N | `off` | `off`: shell-class tools (`Bash`, `PowerShell`, `cmd`) are outside the Fence; a shell tool in `tools` is PLG-6012. PROPOSED[P41] | immutable | P4 | deep | FNC | RS-BLUEPRINT-11 |
| `spec.policy` | list<Name> | N | pack-provided (IR carries it) | refers to `Policy` resources; order is significant (Section 3.3 RS-POLICY-29); no duplicate | immutable | P4 | replace | POL | RS-BLUEPRINT-12 |
| `spec.shield` | set<Name> | N | `["shield-basic"]` | refers to `Shield` resources | immutable | P4 | replace | ISH, OSH | RS-BLUEPRINT-13 |
| `spec.check` | Name | N | - | refers to a `Check` | immutable | P4 | replace | OCK | RS-BLUEPRINT-14 |
| `spec.budget` | Name | N | - | refers to a `Budget` | immutable | P4 | replace | BUD | RS-BLUEPRINT-15 |
| `spec.egress` | Name | C | - | refers to an `Egress`. Required when `web = on` or `fence.net = egress` (CHK-6010). PROPOSED[P42]; accepted (ADR-020) | immutable | P4 | replace | EGR, WEB | RS-BLUEPRINT-16 |
| `spec.web` | enum {on, off} | N | `off` | Web Gate (AC-WEB-1). `off` to `on` is a relaxation and is rejected in a session; `on` to `off` is allowed. Apply point P1 for Claude, P2 for Codex [UNVERIFIED:G0-05]. | tighten | P1 | stricter | WEB | RS-BLUEPRINT-17 |
| `spec.delegate` | set<DelegateEntry> | N | `[]` | sorted by `to`; `to` unique | tighten | P1 | intersect | DSP | RS-BLUEPRINT-18 |
| `spec.delegate[].to` | Name | Y | - | refers to a `Blueprint` (the sub-agent definition); no self reference (PLG-3107, IR-59) PROPOSED[P118] | immutable | P4 | replace | DSP | RS-BLUEPRINT-19 |
| `spec.delegate[].tools` | set<ToolName> | Y | - | fixed tool set of the sub-agent (AC-DSP-1); shall be a subset of the target Blueprint's `tools` (CHK-6023); wildcards are PLG-6002 PROPOSED[P118] | tighten | P1 | intersect | DSP | RS-BLUEPRINT-20 |
| `spec.delegate[].task_types` | set<TaskType> | N | `[]` | task types that Plugness delegates to this entry directly, without a model choice (AC-DSP-3, 4). PROPOSED[P43] | immutable | P4 | replace | DSP | RS-BLUEPRINT-21 |
| `spec.links` | object | N | `{allow: [], max_depth: 2}` | keys `allow`, `max_depth` PROPOSED[P118] | immutable | P4 | deep | LNK | RS-BLUEPRINT-22 |
| `spec.links.allow` | set<LinkRule> | N | `[]` | edges from this Blueprint to `to`. Sorted by `to`. The Link graph shall have no cycle (CHK-6006). PROPOSED[P118] | tighten | P1 | intersect | LNK | RS-BLUEPRINT-23 |
| `spec.links.allow[].to` | Name | Y | - | refers to a `Blueprint`. The source of the edge is this Blueprint (`from -> to` of the sources; ISS-B-05). PROPOSED[P118] | immutable | P4 | replace | LNK | RS-BLUEPRINT-24 |
| `spec.links.max_depth` | integer | N | `2` | 1 to 16 (call-chain depth). Default from the two-level delegation proposal. PROPOSED[P44] | tighten | P1 | min | LNK | RS-BLUEPRINT-25 |
| `spec.secrets` | map<Name, set<SecretRef>> | N | `{}` | key = `Connector` name (PLG-4001); value = secrets the connector process receives. Mapping is immutable (AC-CRB-3). Secret values rotate in the SecretStore without a spec change (AC-CRB-4). | immutable | P4 | deep | CRB | RS-BLUEPRINT-26 |
| `spec.shared` | object | N | - | keys `path`, `write_subdir`, `notes` PROPOSED[P118] | immutable | P4 | deep | SWS | RS-BLUEPRINT-27 |
| `spec.shared.path` | ProjectPath | C | - | required when `shared` is present; read-only for all agents (AC-SWS-1) PROPOSED[P118] | immutable | P4 | deep | SWS | RS-BLUEPRINT-28 |
| `spec.shared.write_subdir` | string | N | Blueprint `name` | one path segment; the only place under `path` where this agent writes (AC-SWS-1) PROPOSED[P118] | immutable | P4 | deep | SWS | RS-BLUEPRINT-29 |
| `spec.shared.notes` | string | N | - | one path segment under `path`; the file is append-only (AC-SWS-2). PROPOSED[P45] | immutable | P4 | deep | SWS | RS-BLUEPRINT-30 |
| `spec.knowledge` | Name | N | - | refers to a `Knowledge` | immutable | P4 | replace | KIX | RS-BLUEPRINT-31 |
| `spec.cache` | Name | N | - | refers to a `Cache`; the Blueprint shall be read-only (CHK-6020) | immutable | P4 | replace | RCH | RS-BLUEPRINT-32 |
| `spec.requires.egress` | Level | N | Project value | shall be at least the Project value (CHK-6008) | immutable | P4 | max | EGR | RS-BLUEPRINT-33 |
| `spec.requires.fence` | Level | N | Project value, else absent | shall be at least the Project value (CHK-6008). PROPOSED[P29] | immutable | P4 | max | FNC | RS-BLUEPRINT-34 |
| `spec.requires.policy` | Level | N | Project value, else absent | shall be at least the Project value (CHK-6008). PROPOSED[P29] | immutable | P4 | max | POL | RS-BLUEPRINT-35 |
| `spec.domains` | set<DomainId> | N | all Project domains | Domains in which the Blueprint may run (PLG-4004) | immutable | P4 | replace | DOM, BPT | RS-BLUEPRINT-36 |
| `spec.on_unavailable` | enum {reject_assignment, warn} | N | `reject_assignment` | action when a required capability is unavailable (D2). Compiled from the `rules` shorthand. PROPOSED[P46] | immutable | P4 | replace | BPT, DSC | RS-BLUEPRINT-37 |

PROPOSED notes for 3.2:

| Tag | Rationale |
| --- | --- |
| P38 | The Reader operation `role` returns "purpose"; the original design text has no field for it; the original design text shows `purpose` on roles. |
| P39 | The original design text lists `paths` as a value of `fs` without a place for the list. |
| P40 | `net` values are not given (`net: off` only). `off` and `egress` cover the two cases of `Egress`. |
| P41 | `shell` is named in the original design text without values or default. The default `off` follows deny by default (D2); packs that allow `Bash` set `on`. |
| P42 | AC-WEB-4 and CHK-6010 need an `Egress` reference from the Blueprint, but the original design text has no such field (ISS-B-03). Accepted (ADR-020). |
| P43 | AC-DSP-3 and AC-DSP-4 need "task type" keys for direct delegation; no field is given. |
| P44 | The original design text proposes a two-level delegation structure; no field default is stated. |
| P45 | AC-SWS-2 requires an append-only shared note; no name is given. |
| P46 | The `rules` shorthand has `on_unavailable` (`reject_assignment`, `warn`) with default `reject_assignment`; it compiles to a Blueprint-level value but no Blueprint field is listed. |

#### 3.2.1 Blueprint-level requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-BLUEPRINT-38 | A connector tool is available to a session only if `tools` contains `<connector>.<tool>`. A `Connector` is started for the session when `tools` has at least one entry of it. | AC-TPT-1; PROPOSED[P47] | PLG-4001 if the connector or tool does not exist. | U. |
| RS-BLUEPRINT-39 | A Blueprint is **read-only** if and only if `fence.fs = read_only` and `tools` contains no write-class tool. Write-class tools are the set `WRITE_TOOLS` of the parameter catalog. | AC-RCH-2 | - | U. |
| RS-BLUEPRINT-40 | The Blueprint hash (AC-BPT-2) shall be defined by Section 4.7. | AC-BPT-2 | - | C. |
| RS-BLUEPRINT-41 | `spec.tools` shall be a subset of `Project.spec.limits.tools` when that limit exists. | FR-IR-04 | PLG-5101. | U. |
| RS-BLUEPRINT-42 | `fence.fs`, `fence.shell`, `web`, `links.max_depth`, and `requires` shall be within the matching `Project.spec.limits` values (Section 5.3). | FR-IR-04 | PLG-5101. | U. |

| Tag | Rationale |
| --- | --- |
| P47 | The original design text has no field that binds a Connector to a Blueprint, while `secrets` is keyed by connector name. Using `tools` for the binding keeps one source of truth for what the agent can call. |
| P118 | The sources name the concepts "sub-agent name and allowed tools" (delegation table), "allow list and depth limit" (links), and "shared path and own write sub-path" (shared) but no key names; `to`, `tools`, `allow`, `max_depth`, `path`, `write_subdir` are the author's names. |

---

### 3.3 Policy (`kind: Policy`)

Components: POL (also ATT through `ask`). Src: Baseline; `AC-POL-1..10`. Milestone: M1/M1b (rules), M2 (engine). Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.rules` | list<PolicyRule> | Y | - | 0 to 1024 entries; order is significant; first match applies (AC-POL-2). An empty list denies everything. A Live Policy adds rules that are evaluated with the start rules; the stricter decision wins. Relaxing is effective at the next session. | tighten | P1 | stricter | POL | RS-POLICY-01 |
| `spec.rules[].id` | RuleId | Y | - | unique in the Policy | immutable | P4 | replace | POL | RS-POLICY-02 |
| `spec.rules[].tool` | ToolName | Y | - | exact tool name (or `<connector>.<tool>`); no wildcard (PLG-6002) | immutable | P4 | replace | POL | RS-POLICY-03 |
| `spec.rules[].match` | Condition | N | - | absent: the rule matches every call of the tool. Grammar: RS-POLICY-08 to RS-POLICY-26. | immutable | P4 | replace | POL | RS-POLICY-04 |
| `spec.rules[].decide` | enum {allow, ask, deny} | Y | - | `ask` goes to Human Attach. There is no default decision field and no way to set an allow default (FR-POL-01). | immutable | P4 | replace | POL, ATT | RS-POLICY-05 |
| `spec.rules[].reason` | string | N | - | 1 to 512 characters; shown in the denial message and the approval request | immutable | P4 | replace | POL | RS-POLICY-06 |
| `spec.extensions` | set<Name> | N | `[]` | refers to `Extension` resources of type `rule`; an extension can only make the decision stricter (D9, AC-POL-5) | immutable | P4 | replace | POL | RS-POLICY-07 |

#### 3.3.1 Match grammar

A `Condition` is a JSON object with exactly one key from `argv`, `path`, `url`, `arg`, `all`, `any`, `not`.

| ID | Element | Form and semantics | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- | --- |
| RS-POLICY-08 | Condition shape | An object with exactly one key from `{argv, path, url, arg, all, any, not}`. An object with zero or several keys is invalid. A frontend that offers a multi-key shorthand shall expand it to `all`. | Baseline; PROPOSED[P48] | PLG-3107. | U. |
| RS-POLICY-09 | `argv` | A non-empty list of at most 64 token patterns. Matches when the tool input is a shell command that the shell parser reads as exactly one simple command and the tokens match the pattern list. A list joined by `;`, `&&`, `\|\|` or `\|` is split first; each simple command is decided on its own and the strictest result counts (Annex A1 DR-POL-03). | AC-POL-3 | - | U/P. |
| RS-POLICY-10 | `argv` token pattern | One of: a literal string (exact byte equality after the parser removed quoting); `"*"` (exactly one token); `"**"` (zero or more remaining tokens; allowed only as the last element); `{any: [literal, ...]}` (one token equal to any of 1 to 64 literals; a literal inside `any` is never a wildcard, so `{any: ["*"]}` matches the token `*`). | Baseline; "last element" rule PROPOSED[P49] | PLG-3107. | U. |
| RS-POLICY-11 | `argv` equality | Token comparison is byte equality. The program name (first token) is not resolved through `PATH` and not stripped of directory or extension. `/usr/bin/git` does not match `git`. | AC-POL-4 (fail closed); PROPOSED[P49] | - | U. |
| RS-POLICY-12 | `argv` and unparsed input | If the parser does not understand the command (substitution, expansion, redirection, background operator, subshell, or any syntax outside the parser subset of Annex A1 POL), the `argv` condition evaluates to `unknown` (RS-POLICY-24). | AC-POL-4, AC-POL-10 | - | P: random shell strings never yield `true` for a list with a part that the rule does not match. |
| RS-POLICY-13 | `path` | An object with exactly one of `within` or `glob`. Evaluated on the target path(s) of the tool call, which the host capability manifest extracts per tool. The condition is `true` when **all** extracted paths satisfy it. | Baseline; "all" quantifier PROPOSED[P50] | - | U. |
| RS-POLICY-14 | `path.within` | The keyword `workcell` (the session workcell root), the keyword `shared` (`Blueprint.shared.path`), or a path that starts with `./` (relative to the project root). A path is within if it equals the root or lies under it after normalization. | Baseline; `./` rule PROPOSED[P50] | - | U/P. |
| RS-POLICY-15 | `path.glob` | In the IR it is always a list of 1 to 64 `Glob` strings. A single string is not allowed (PLG-3106); a frontend that offers a single-string shorthand shall normalize it to a one-element list (ADR-042 (a)). Matches the normalized path relative to the workcell root; a pattern that starts with `/` is matched against the normalized absolute path. A path outside the workcell never matches a relative pattern. | Baseline; PROPOSED[P50]; ADR-042 (a) | PLG-3106. | U: Given `glob: "src/**"` in an IR Then PLG-3106; Given `glob: ["src/**"]` Then accepted. |
| RS-POLICY-16 | Path normalization | Before comparison the engine shall make the path absolute against the tool working directory, remove `.` and `..`, resolve symbolic links and Windows junctions, convert separators to `/`, remove the long-path prefix, and compare case-insensitively on Windows and case-sensitively on Linux. A path that cannot be normalized makes the condition `unknown`. | AC-WCL-6; platform rule PROPOSED[P51] | - | P. |
| RS-POLICY-17 | `url` | An object with at least one of `scheme`, `host`, `port`, `path`. Each given key holds a value matcher (RS-POLICY-19). All given keys shall match. A URL that does not parse makes the condition `unknown`. | Baseline | - | U. |
| RS-POLICY-18 | URL normalization | `scheme` and `host` are lower-cased; `host` is converted to IDNA A-label form without a trailing dot; `port` defaults to 80 for `http` and 443 for `https`; `path` is the percent-decoded path without query. | PROPOSED[P52] | - | U. |
| RS-POLICY-19 | Value matcher | An object with exactly one operator: `equals` (string, integer, or boolean), `in` (list of 1 to 256 such scalars), `glob` (`Glob`; for `url.host` a `HostPattern`), `matches` (`Regex`, matched against the **whole** string). A value of another JSON type than the operand does not match. | Baseline; whole-string rule PROPOSED[P53] | PLG-3107 for an invalid operand. | U. |
| RS-POLICY-20 | `arg` | An object with `pointer` (RFC 6901 JSON pointer into the tool input) plus one value matcher operator. A missing pointer makes the condition `false`. | Baseline | - | U. |
| RS-POLICY-21 | `all` | A list of 1 to 64 conditions. `true` if every element is `true`. | Baseline | - | U. |
| RS-POLICY-22 | `any` | A list of 1 to 64 conditions. `true` if one element is `true`. | Baseline | - | U. |
| RS-POLICY-23 | `not` | One condition. Negation under RS-POLICY-24. | Baseline | - | U. |
| RS-POLICY-24 | Three-valued logic | A condition evaluates to `true`, `false`, or `unknown`. `not` maps `true` to `false`, `false` to `true`, `unknown` to `unknown`. `all` is `false` if any element is `false`, else `unknown` if any is `unknown`, else `true`. `any` is `true` if any element is `true`, else `unknown` if any is `unknown`, else `false`. A rule matches only if its condition is `true`. `unknown` never matches. | AC-POL-4 (fail closed); PROPOSED[P54] | - | P: `not` of an unparsed command never matches. |
| RS-POLICY-25 | Limits of a condition | Nesting depth at most 8; at most 256 condition nodes per rule. | PROPOSED[P55] | PLG-3107. | U. |
| RS-POLICY-26 | No expression language | A condition shall be structured data only. The IR shall not carry a string expression. | ADR-008 | PLG-3107. | I. |
| RS-POLICY-27 | Input extractors | `argv`, `path`, and `url` read the tool input through per-tool extractors in the host capability manifest. A tool without an extractor for the matcher kind makes that condition `unknown`, and `plan` reports PLG-6013. | PROPOSED[P56] | PLG-6013. | U. |
| RS-POLICY-28 | Stage order | Policy evaluation is stage 5 of the decision pipeline. The matched rule is recorded as `policy_name/rule_id`; a rule of `limits.deny_rules` is recorded as `limits/rule_id`. | AC-POL-9; format PROPOSED[P57] | - | U. |
| RS-POLICY-29 | Evaluation list | The rule list of a session is the concatenation of: the rules of `Project.spec.limits.deny_rules` (first), then the rules of each Policy in `Blueprint.spec.policy` order. The first rule whose `tool` equals the called tool and whose condition is `true` decides. If none matches, the decision is `deny` with reason `no_rule`. | AC-POL-2; concatenation PROPOSED[P58] | `deny`, `no_rule`. | U/C. |
| RS-POLICY-30 | Start and Live | The decision is the stricter of the decision of the start list and the decision of the Live list (Live rules from `.plugness/live/`). | AC-POL-7 | - | U/C. |

| Tag | Rationale |
| --- | --- |
| P48 | The original design text shows one key per `match`. One key per IR node removes the question whether several keys mean AND. |
| P49 | The original design text lists the token forms but not where `**` may appear or how program names compare. "Rest of tokens" is only unambiguous in last position. Exact comparison is the fail-closed choice (D2). |
| P50 | The sources do not say how a multi-path tool call is judged. "All paths" is safe for allow rules; a deny rule on a path pattern is written as the negation of the safe set. The `./` prefix removes the clash between a directory named `workcell` and the keyword. |
| P51 | AC-WCL-6 requires safe path handling on Windows. Case-insensitivity on Windows prevents a deny rule bypass by changing case; it means the same rule list can decide differently on the two platforms for paths that differ only in case (ISS-B-08). |
| P52 | The original design text lists the URL parts without normalization. |
| P53 | Whole-string matching avoids accidental partial matches; a prefix match is written with `.*`. |
| P54 | AC-POL-4 says an unparsed command does not match an `argv` rule. With plain Boolean logic, `not` of that non-match would match. Three-valued logic keeps "not understood" from becoming "matches". |
| P55 | FR-FEP-07 and AC-RBL-8 need bounded input; the numbers are provisional defaults [PD-B4] (ADR-028). |
| P56 | The sources say the shell command is "parsed into tokens" but not how the command string is found in a host's tool input. Host tool input field names are host facts and belong to the manifest [UNVERIFIED:G0-01]. |
| P57 | The original design text shows reason `rule:<id>`; Rule IDs are unique only within a Policy, so the Policy name is added. |
| P58 | The original design text gives `policy` as a name list without saying how several Policies combine. Strictest-wins over lists that each default to deny would deny everything; concatenation keeps a first-match model (ISS-B-06). |

---

### 3.4 Shield (`kind: Shield`)

Components: ISH, OSH. Src: Baseline; `AC-ISH-1..7`, `AC-OSH-1..6`. Milestone: M5. Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.on_flag` | enum {mark, ask, deny} | N | `mark` | effect of a "suspicious" input flag on later write and execute tool calls of the same turn: `mark` records only; `ask` raises `allow` to `ask`; `deny` denies (FR-DEC-04). Order of strictness `mark` < `ask` < `deny`. | tighten | P1 | stricter | ISH, POL | RS-SHIELD-01 |
| `spec.input` | object | N | `{}` | keys `patterns`, `max_bytes`, `allowed_mime`, `classifier` | immutable | P4 | deep | ISH | RS-SHIELD-02 |
| `spec.input.patterns` | set<InputPattern> | N | `[]` | sorted by `id`, `id` unique, at most 256. A Live Shield may add patterns (tightening); the effective set is the union of the start list and the Live list (`x-plugness-merge: union`, ADR-034). A Live value cannot remove a start pattern. PROPOSED[P119] | tighten | P1 | union | ISH | RS-SHIELD-03 |
| `spec.input.patterns[].id` | RuleId | Y | - | unique PROPOSED[P119] | immutable | P4 | replace | ISH | RS-SHIELD-04 |
| `spec.input.patterns[].regex` | Regex | Y | - | searched (not anchored) in the text of the input PROPOSED[P119] | immutable | P4 | replace | ISH | RS-SHIELD-05 |
| `spec.input.patterns[].action` | enum {flag, block} | Y | - | `flag`: pass with a "suspicious" mark (the imperative sentence rule of `shield-basic`); `block`: do not deliver the input PROPOSED[P119] | immutable | P4 | replace | ISH | RS-SHIELD-06 |
| `spec.input.patterns[].applies_to` | set<enum {user, tool_result, retrieval, agent_message}> | N | all four | input sources the pattern checks. Rule 1 requires all four sources to be checked by the Shield as a whole (AC-ISH-6). PROPOSED[P59] | immutable | P4 | replace | ISH | RS-SHIELD-07 |
| `spec.input.max_bytes` | integer | N | `1048576` | 1 to 134217728; size ceiling per input item. Default [PD-B3]. PROPOSED[P60] | tighten | P1 | min | ISH | RS-SHIELD-08 |
| `spec.input.allowed_mime` | set<MimeType> | N | `["text/plain", "text/markdown", "application/json"]` | an input item with another MIME type is blocked. Default [PD-B3]. PROPOSED[P60] | tighten | P1 | intersect | ISH | RS-SHIELD-09 |
| `spec.input.classifier` | object | N | - | absent means rules only. Present requires a classifier backend (CHK-6025). PROPOSED[P119] | immutable | P4 | deep | ISH | RS-SHIELD-10 |
| `spec.input.classifier.flag_threshold` | Permille | Y | - | a score at or above it is a flag. Score and thresholds are integer thousandths. PROPOSED[P119] | tighten | P1 | min | ISH | RS-SHIELD-11 |
| `spec.input.classifier.block_threshold` | Permille | Y | - | a score at or above it blocks; shall be at least `flag_threshold` (PLG-3115). A lower value is stricter. PROPOSED[P119] | tighten | P1 | min | ISH | RS-SHIELD-12 |
| `spec.output` | object | N | `{}` | keys `pii`, `external`, `allowed_paths` | immutable | P4 | deep | OSH | RS-SHIELD-13 |
| `spec.output.pii.patterns` | set<PiiPattern> | N | `[]` | sorted by `id`; at most 256. A violation blocks delivery (AC-OSH-4). The effective set is the union of the start list and the Live list (`x-plugness-merge: union`, ADR-034). PROPOSED[P119] | tighten | P1 | union | OSH | RS-SHIELD-14 |
| `spec.output.pii.patterns[].id` | RuleId | Y | - | unique PROPOSED[P119] | immutable | P4 | replace | OSH | RS-SHIELD-15 |
| `spec.output.pii.patterns[].regex` | Regex | Y | - | searched in text outputs and in the added lines of the diff PROPOSED[P119] | immutable | P4 | replace | OSH | RS-SHIELD-16 |
| `spec.output.pii.patterns[].label` | string | N | `id` | 1 to 64 characters; shown in the violation report PROPOSED[P119] | immutable | P4 | replace | OSH | RS-SHIELD-17 |
| `spec.output.external` | boolean | N | `false` | when true the external scanner of `Project.backends.scanner` also runs and its version enters the Fingerprint (AC-OSH-2) PROPOSED[P119] | immutable | P4 | deep | OSH | RS-SHIELD-18 |
| `spec.output.allowed_paths` | set<Glob> | N | `["**"]` | files in the diff shall match one of the globs, relative to the workcell root (AC-OSH-3). Default PROPOSED[P61] | tighten | P1 | intersect | OSH | RS-SHIELD-19 |

#### 3.4.1 Shield requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-SHIELD-20 | The built-in output scanner that compares text with secret values held by the Credential Broker shall always run. It has no configuration field. | AC-OSH-1; PROPOSED[P62] | - | U. |
| RS-SHIELD-21 | The result of an input check shall be one of `pass`, `flag`, `block`. A classifier error shall give `block`. | AC-ISH-3, AC-ISH-7 | `block`. | U/F. |
| RS-SHIELD-22 | When a Blueprint lists several Shields, the effective Shield shall be the combination: patterns by union, `max_bytes` by minimum, `allowed_mime` by intersection, thresholds by minimum, `on_flag` by the strictest, `allowed_paths` by intersection, `external` by logical or. | PROPOSED[P63] | - | U. |
| RS-SHIELD-23 | The wrapping of external data in `<plugness-data ...>` delimiters is fixed by the core and shall not be configurable. | AC-ISH-1 | - | I. |
| RS-SHIELD-24 | If the Blueprint's `shield` list is empty, the core shall still apply the built-in secret comparison (RS-SHIELD-20) and wrapping (RS-SHIELD-23). | D2; PROPOSED[P62] | - | U. |

| Tag | Rationale |
| --- | --- |
| P59 | The sources check four input kinds (rule 1) but give no per-pattern scope. |
| P60 | `shield-basic@1` contains "size limit" and AC-ISH-2 lists size and MIME checks; neither number nor MIME list is given. The values are provisional defaults (ADR-028). |
| P61 | The sources compare the diff with "allowed change paths" without a default. Fence and Policy already bind writes; an empty default would block every change and break `code-worker`. |
| P62 | AC-OSH-1 calls both scanners "built-in", so they are not optional. |
| P63 | The original design text allows several Shield names but not their combination. Union, minimum, and intersection are the tightening directions of the original design text |
| P119 | AC-ISH-2 and AC-OSH-1..3 name the checks (pattern list, size limit, MIME types, classifier thresholds, PII regular expressions, allowed change paths); the sub-field names under `input` and `output` are the author's. |

---

### 3.5 Brief (`kind: Brief`)

Components: BRF, WKC. Src: Baseline; `AC-BRF-1..4`; (`context.references`). Milestone: M1/M1b. Repositories: P, Y, O.

A Brief is either a **template** (fields `required`, `optional`, `types`, `template`, `references`) or an **instance** (fields `from`, `values`). The two forms are exclusive (`oneOf`).

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.required` | set<VarName> | N | `["base_commit", "done_criteria", "goal", "task_id"]` | template form. Shall contain the four default names (AC-BRF-2). `VarName` is `^[a-z][a-z0-9_]{0,63}$`. At most 64 entries. | immutable | P4 | replace | BRF | RS-BRIEF-01 |
| `spec.optional` | set<VarName> | N | `[]` | template form. Variables that may be absent. Disjoint from `required`. PROPOSED[P64] | immutable | P4 | replace | BRF | RS-BRIEF-02 |
| `spec.types` | map<VarName, enum {string, integer, boolean, list}> | N | `{task_id: string, goal: string, done_criteria: list, base_commit: string}` | template form. A `list` holds strings. Variables without an entry have type `string`. PROPOSED[P64] | immutable | P4 | deep | BRF | RS-BRIEF-03 |
| `spec.template` | string | C | - | template form: required. 1 to 65536 bytes. Logic-less syntax: `{{name}}`, `{{#if name}}...{{/if}}`, `{{#each name}}...{{this}}...{{/each}}`. No helpers, no partials, no expressions, no code. [PD-B3] | immutable | P4 | replace | BRF | RS-BRIEF-04 |
| `spec.references` | list<FileUri> | N | `[]` | template form. Context references that are added to the Brief input list (from `rules` `context.references`). Not hashed. | immutable | P4 | replace | BRF | RS-BRIEF-05 |
| `spec.from` | Name | C | - | instance form: required. Refers to a template `Brief` (PLG-4003 if it is an instance). | immutable | P4 | replace | BRF | RS-BRIEF-06 |
| `spec.values` | map<VarName, string or integer or boolean or list<string>> | C | - | instance form: required. All `required` variables of the template shall be present, none shall be absent from `required` plus `optional`, and each value shall have the declared type (PLG-3106). | immutable | P4 | deep | BRF | RS-BRIEF-07 |

#### 3.5.1 Brief requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-BRIEF-08 | A Brief spec shall be either the template form or the instance form, not both and not neither. | PROPOSED[P65] | PLG-3114. | U. |
| RS-BRIEF-09 | Rendering shall fail with PLG-3105 (key path = variable name) when a required variable is missing. Rendering shall not run code and shall not substitute an empty value for a missing variable. | AC-BRF-1, AC-BRF-2 | rendering failure; the session does not start. | U. |
| RS-BRIEF-10 | Every variable used in `template` shall be in `required` or `optional`. | PROPOSED[P66] | CHK-6017. | U. |
| RS-BRIEF-11 | The rendered Brief and its values shall be stored in the session record and the session file and shall not change in the session. Steering is a separate block. | AC-BRF-3, AC-BRF-4 | - | U. |
| RS-BRIEF-12 | The Workcell base commit shall be taken from the Brief value `base_commit`, validated at session start step 1. The value `HEAD` shall be resolved to a commit hash there; the hash shall be stored with the rendered Brief and used by the Workcell at step 6. | AC-WCL-2; PROPOSED[P67]; ADR-035 | session start fails (`setup_failed`). | E. |
| RS-BRIEF-13 | A runtime instance passed as a run argument (`plugness run --brief`) shall be validated against the instance form and shall not enter the snapshot. It enters the Run Fingerprint through the item `brief_hash` (Section 4.7, IR-56). | Baseline; ADR-035 | PLG-31xx. | U. |

| Tag | Rationale |
| --- | --- |
| P64 | The sources fix four required variables and a logic-less engine; typed validation of values and optional variables are needed to make "validate required fields" testable beyond presence. |
| P65 | The YAML sources use the kind `Brief` for both a template and a values file. |
| P66 | A template variable that nobody declares would only fail at render time. |
| P67 | The Brief example passes `base_commit: HEAD`, and AC-WCL-2 takes the base commit from the Brief. A symbolic value must become a fixed hash for the Fingerprint. |

---

### 3.6 Check (`kind: Check`)

Components: OCK. Src: Baseline; `AC-OCK-1..6`. Milestone: M1/M2. Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.schema` | JsonSchemaSubset | N | - | validates the completion report (format check). A `required` list in the schema is the target of the `output.required_fields` shorthand. At least one of `schema`, `commands` shall exist (PLG-3115). | immutable | P4 | replace | OCK | RS-CHECK-01 |
| `spec.commands` | list<CheckCommand> | N | `[]` | at most 16; executed in order in the workcell; all shall pass | immutable | P4 | replace | OCK | RS-CHECK-02 |
| `spec.commands[].id` | RuleId | Y | - | unique in the Check | immutable | P4 | replace | OCK | RS-CHECK-03 |
| `spec.commands[].run` | list<string> | Y | - | argument vector, 1 to 64 elements, each 1 to 1024 characters; no shell, no placeholder. PROPOSED[P68] | immutable | P4 | replace | OCK | RS-CHECK-04 |
| `spec.commands[].timeout` | Duration | N | `5m` | fixed timeout (AC-OCK-2). Default [PD-B5]. PROPOSED[P68] | immutable | P4 | replace | OCK | RS-CHECK-05 |
| `spec.commands[].cwd` | ProjectPath | N | `.` | relative to the workcell root | immutable | P4 | replace | OCK | RS-CHECK-06 |
| `spec.commands[].ok_exit` | set<integer> | N | `[0]` | exit codes that mean `pass`; 0 to 255. Any other exit code is `fail`. Failure to start, a timeout, or a signal is `error`. | immutable | P4 | replace | OCK | RS-CHECK-07 |
| `spec.no_progress` | object | N | `{same_call: 3, idle_turns: 4}` | keys `same_call`, `idle_turns` | immutable | P4 | deep | OCK | RS-CHECK-08 |
| `spec.no_progress.same_call` | integer | N | `3` | 2 to 1000: stop when the same tool and arguments repeat this many times (AC-OCK-3). Default from the original design example; PROPOSED[P69] | tighten | P1 | min | OCK | RS-CHECK-09 |
| `spec.no_progress.idle_turns` | integer | N | `4` | 1 to 1000: stop when the diff does not change for this many turns. Default as above. PROPOSED[P69] | tighten | P1 | min | OCK | RS-CHECK-10 |
| `spec.retries` | integer | N | `2` | 0 to 100: retries after a `fail` before the task fails. Default from the example; PROPOSED[P69] | tighten | P1 | min | OCK | RS-CHECK-11 |
| `spec.auto_accept` | boolean | N | `false` | when true the Output Check `pass` is enough for `done`; it is recorded as a delegated operating policy (Baseline) | immutable | P4 | replace | OCK, LDG | RS-CHECK-12 |
| `spec.extensions` | set<Name> | N | `[]` | `Extension` resources of type `check` that add verification; a result `fail` or `error` of an extension makes the Check result `fail` or `error`. PROPOSED[P70] | immutable | P4 | replace | OCK | RS-CHECK-13 |

#### 3.6.1 Check requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-CHECK-14 | The Check result shall be `pass` only if the schema validates, every command ends with an exit code in `ok_exit`, and every extension answers `pass`. | AC-OCK-1, 2, 6 | `fail` or `error`. | U. |
| RS-CHECK-15 | A command that cannot start, exceeds its timeout, or is killed by a signal shall give `error`, never `pass`. | AC-OCK-6 | `error`. | U/F. |
| RS-CHECK-16 | A Check shall not name the artifact: the result shall be linked to the artifact version in the Trail. | AC-OCK-5 | - | U. |

| Tag | Rationale |
| --- | --- |
| P68 | AC-OCK-2 says the command runs in the workcell with a fixed timeout; no field names or timeout are given. |
| P69 | The values 3, 4, and 2 appear in the example only; they are used as proposed defaults so that a `Check` with only a schema is complete. |
| P70 | The original design text allows project-supplied check commands; the original design text lists check extensions as a type but no reference field exists. |

---
### 3.7 Connector (`kind: Connector`)

Components: PCN, CRB (also ISH, TRL through the framework). Src: Baseline; `AC-PCN-1..8`. Milestone: M5. Repositories: P, Y, O.

A Connector serves one internal service. The connector `type` is `sql`, `http`, `command`, `file`, or `mcp`. The first four are declarative and need no code. A field marked with a type in the constraints column exists only for that type; a field of another type is rejected (PLG-3114).

**Placeholder syntax.** In `sql` queries a bound parameter is written `:name`. In all other templates it is written `{name}`; a literal brace is written `{{` or `}}`. `name` shall be a key of `tools[].input.properties`.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.type` | enum {sql, http, command, file, mcp} | Y | - | selects the type-specific fields | immutable | P4 | replace | PCN | RS-CONNECTOR-01 |
| `spec.timeout` | Duration | N | `30s` | per-call timeout of the connector. Default [PD-B5]. PROPOSED[P71] | immutable | P4 | replace | PCN | RS-CONNECTOR-02 |
| `spec.code_sha256` | Sha256 | N | - | pins the connector code (the executable for `command`, `mcp`; the extension code for an extension-backed server). If present, a different hash prevents the start. The measured hash is always recorded in the Fingerprint (AC-PCN-4). PROPOSED[P72] | immutable | P4 | replace | PCN, FPR | RS-CONNECTOR-03 |
| `spec.tools` | set<ConnectorTool> | Y | - | 1 to 64 entries, sorted by `name`, `name` unique. The tool list and schemas are immutable (AC-PCN-5). | immutable | P4 | replace | PCN | RS-CONNECTOR-04 |
| `spec.tools[].name` | string | Y | - | `^[a-z][a-z0-9_]{0,63}$`. The canonical tool name is `<connector name>.<name>`. For `mcp` it is the upstream tool name. | immutable | P4 | replace | PCN | RS-CONNECTOR-05 |
| `spec.tools[].description` | string | Y | - | 1 to 512 characters; shown to the agent | immutable | P4 | replace | PCN | RS-CONNECTOR-06 |
| `spec.tools[].input` | JsonSchemaSubset | Y | - | root `type` shall be `object`; the core sets `additionalProperties: false` at the root when absent; every `properties` entry has a `type`. The framework enforces it on every call (AC-PCN-1). | immutable | P4 | replace | PCN | RS-CONNECTOR-07 |
| `spec.tools[].returns` | set<string> | Y | - | 1 to 128 field names (`^[A-Za-z_][A-Za-z0-9_.]{0,127}$`); allow list of result fields; every other field is removed (AC-PCN-3). For `text` or `lines` command output the only allowed name is `output`. | tighten | P1 | intersect | PCN | RS-CONNECTOR-08 |
| `spec.tools[].max_bytes` | integer | N | `1048576` | 1 to 134217728; result size ceiling. Default [PD-B3]. | tighten | P1 | min | PCN | RS-CONNECTOR-09 |
| `spec.tools[].write` | boolean | N | `false` | true marks an external write; it requires `idempotency` for a strict configuration and is warned otherwise (CHK-6014) PROPOSED[P73] | immutable | P4 | replace | PCN | RS-CONNECTOR-10 |
| `spec.tools[].idempotency` | object | N | - | `sql`, `http` only. Present only when `write` is true (PLG-3114). PROPOSED[P73] | immutable | P4 | deep | PCN | RS-CONNECTOR-11 |
| `spec.tools[].idempotency.key` | string | C | - | required when `idempotency` is present; names a property of `input.properties` of type `string` that carries the idempotency key (AC-PCN-7). For `http` the key is sent in the header `Idempotency-Key`. PROPOSED[P73] | immutable | P4 | deep | PCN | RS-CONNECTOR-12 |
| `spec.tools[].status` | object | N | - | `sql`, `http` only. Query that tells whether a write took effect. Requires `idempotency`. PROPOSED[P73] | immutable | P4 | deep | PCN, LDG | RS-CONNECTOR-13 |
| `spec.driver` | enum {sqlite} | C | - | `sql`: required. The only driver named in the sources is `sqlite`. Other drivers are added through the IR change procedure (NFR-DC-04). | immutable | P4 | replace | PCN | RS-CONNECTOR-14 |
| `spec.target` | SecretRef | C | - | `sql`: required; the data source locator (for `sqlite` a database path or URL) held by the Credential Broker | immutable | P4 | replace | PCN, CRB | RS-CONNECTOR-15 |
| `spec.tools[].query` | string | C | - | `sql`: required. One SQL statement with `:name` parameters. See RS-CONNECTOR-44. | immutable | P4 | replace | PCN | RS-CONNECTOR-16 |
| `spec.tools[].max_rows` | integer | C | `100` | `sql`: 1 to 100000. The framework limits the result to this many rows and sets `truncated: true` when more exist. Default [PD-B5]. | tighten | P1 | min | PCN | RS-CONNECTOR-17 |
| `spec.tools[].status.query` | string | C | - | `sql`: required with `status`. A query with `:name` parameters; one or more rows mean "applied", zero rows mean "not applied". PROPOSED[P73] | immutable | P4 | replace | PCN | RS-CONNECTOR-18 |
| `spec.base_url` | Url | C | - | `http`: required. Fixed scheme, host, and port. Placeholders are not allowed. Redirects are not followed. PROPOSED[P74] | immutable | P4 | replace | PCN | RS-CONNECTOR-19 |
| `spec.auth` | object | N | - | `http` only PROPOSED[P74] | immutable | P4 | deep | PCN, CRB | RS-CONNECTOR-20 |
| `spec.auth.scheme` | enum {bearer, header} | C | `bearer` | required with `auth` PROPOSED[P74] | immutable | P4 | deep | PCN, CRB | RS-CONNECTOR-21 |
| `spec.auth.header` | string | C | - | required when `scheme = header`: a header name, `^[A-Za-z][A-Za-z0-9-]{0,63}$`; not `Host`, `Content-Length`, `Cookie` PROPOSED[P74] | immutable | P4 | deep | PCN | RS-CONNECTOR-22 |
| `spec.auth.secret` | SecretRef | C | - | required with `auth` PROPOSED[P74] | immutable | P4 | deep | PCN, CRB | RS-CONNECTOR-23 |
| `spec.tools[].method` | enum {GET, POST, PUT, PATCH, DELETE} | C | `GET` | `http` PROPOSED[P74] | immutable | P4 | replace | PCN | RS-CONNECTOR-24 |
| `spec.tools[].path` | string | C | - | `http`: required; begins with `/`; path template with `{name}` placeholders, each placeholder is a whole segment and is percent-encoded. `file`: required; a path template relative to `spec.root`; the first segment shall not be a placeholder (CHK-6007). PROPOSED[P74] | immutable | P4 | replace | PCN | RS-CONNECTOR-25 |
| `spec.tools[].params` | map<string, string> | N | `{}` | `http`: query-string parameters; value is a literal or a template of one `{name}` PROPOSED[P74] | immutable | P4 | deep | PCN | RS-CONNECTOR-26 |
| `spec.tools[].headers` | map<string, string> | N | `{}` | `http`: fixed headers; values are literals without placeholders; not `Authorization`, `Cookie`, `Host`, `Content-Length` PROPOSED[P74] | immutable | P4 | deep | PCN | RS-CONNECTOR-27 |
| `spec.tools[].body` | JSON object | N | - | `http` with a method other than `GET`: a JSON template; string leaves may contain `{name}` placeholders. Absent on a `write` tool: the validated inputs that `path` and `params` do not use PROPOSED[P74] | immutable | P4 | replace | PCN | RS-CONNECTOR-28 |
| `spec.tools[].status.path` | string | C | - | `http`: required with `status`; issued as `GET`; HTTP 2xx means "applied", 404 means "not applied", any other status means "unknown". PROPOSED[P73] | immutable | P4 | replace | PCN | RS-CONNECTOR-29 |
| `spec.tools[].status.params` | map<string, string> | N | `{}` | `http`: as `params` PROPOSED[P74] | immutable | P4 | deep | PCN | RS-CONNECTOR-30 |
| `spec.cwd` | ProjectPath | N | `.` | `command`: working directory, relative to the project root PROPOSED[P116] | immutable | P4 | replace | PCN | RS-CONNECTOR-31 |
| `spec.env` | map<string, SecretRef> | N | `{}` | `command`: environment variables set from secrets; names `^[A-Z_][A-Z0-9_]{0,63}$`. The process environment is otherwise empty except for an allow list of the core (AC-CRB-2). PROPOSED[P116] | immutable | P4 | deep | PCN, CRB | RS-CONNECTOR-32 |
| `spec.tools[].argv` | list<string> | C | - | `command`: required; 1 to 64 elements; element 0 is a literal program (no placeholder, CHK-6007); other elements are literals or a template of one `{name}`; no shell is used PROPOSED[P116] | immutable | P4 | replace | PCN | RS-CONNECTOR-33 |
| `spec.tools[].output` | enum {json, text, lines} | N | `json` | `command`: how standard output is read. `json`: a JSON object, filtered by `returns`. `text` and `lines`: returned as the field `output`. PROPOSED[P116] | immutable | P4 | replace | PCN | RS-CONNECTOR-34 |
| `spec.tools[].ok_exit` | set<integer> | N | `[0]` | `command`: exit codes that mean success PROPOSED[P116] | immutable | P4 | replace | PCN | RS-CONNECTOR-35 |
| `spec.root` | ProjectPath | C | - | `file`: required; the tool can read only below this directory (symbolic links resolved) PROPOSED[P75] | immutable | P4 | replace | PCN | RS-CONNECTOR-36 |
| `spec.tools[].op` | enum {read, list} | C | - | `file`: required. `read` returns fields `path`, `content`, `size`; `list` returns `entries`. The `file` type is read-only. PROPOSED[P75] | immutable | P4 | replace | PCN | RS-CONNECTOR-37 |
| `spec.server` | object | C | - | `mcp`: required PROPOSED[P117] | immutable | P4 | deep | PCN | RS-CONNECTOR-38 |
| `spec.server.run` | list<string> | C | - | `mcp`: argument vector of the external MCP server, 1 to 64 elements. Exactly one of `run` and `extension` is present. PROPOSED[P117] | immutable | P4 | deep | PCN | RS-CONNECTOR-39 |
| `spec.server.extension` | Name | C | - | `mcp`: refers to an `Extension` of type `connector` that starts the server PROPOSED[P117] | immutable | P4 | deep | PCN | RS-CONNECTOR-40 |
| `spec.server.env` | map<string, SecretRef> | N | `{}` | `mcp`: as `spec.env` PROPOSED[P117] | immutable | P4 | deep | PCN, CRB | RS-CONNECTOR-41 |
| `spec.transport` | enum {stdio} | N | `stdio` | `mcp`: only standard-I/O transport. Other transports depend on G0-11 [UNVERIFIED:G0-11]. PROPOSED[P76] | immutable | P4 | replace | PCN | RS-CONNECTOR-42 |

#### 3.7.1 Connector requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-CONNECTOR-43 | Every placeholder in a template shall name a property of the tool's `input.properties`. A placeholder without a property, or a template that mixes the two syntaxes, shall be rejected. | AC-PCN-2 | PLG-3107. | U. |
| RS-CONNECTOR-44 | A `sql` query shall contain exactly one statement. A tool with `write: false` shall have a query whose first keyword is `SELECT` or `WITH` (case-insensitive). The framework shall bind every `:name` as a parameter and shall never interpolate it into the SQL text. | AC-PCN-2; PROPOSED[P77] | PLG-3107; CHK-6007. | U/P. |
| RS-CONNECTOR-45 | An `http` request shall be built from the fixed `base_url`, the fixed `method`, the path template, the params, and the headers. A value from the agent can enter only a path segment, a query value, or a body leaf. | AC-PCN-2 | CHK-6007. | U/P. |
| RS-CONNECTOR-46 | The core shall reject a tool whose shape allows a free SQL text or a free URL, as defined by CHK-6007. | AC-PCN-2, FR-PCN-01, FR-IR-08 | PLG-6007 (error). | U/P. |
| RS-CONNECTOR-47 | The framework shall remove fields not in `returns` from the result and shall return an error `result_too_large` when the result exceeds `max_bytes`. It shall not cut a result silently. Rows beyond `max_rows` shall be cut with `truncated: true`. | AC-PCN-3; PROPOSED[P78] | `result_too_large` error. | U. |
| RS-CONNECTOR-48 | A tool with `write: true` shall receive an idempotency key from the framework (taken from `idempotency.key` or generated). A repeated call with the same key shall return the first result. | AC-PCN-7 | - | F. |
| RS-CONNECTOR-49 | The framework shall write `write_intent` before a write call and `write_result` after it; a missing result sends the task to `reconcile`; the `status` request is used to decide. | Baseline | `reconcile`. | F. |
| RS-CONNECTOR-50 | For `mcp`, the framework shall compare the input schema advertised by the server with `input` (canonical JSON). A difference shall deny the tool. | AC-PCN-1, G0-11 [UNVERIFIED:G0-11]; PROPOSED[P79] | deny; PLG-9013. | E. |
| RS-CONNECTOR-51 | A `SecretRef` in a connector (`target`, `auth.secret`, `env`, `server.env`) shall appear in `Blueprint.spec.secrets[<connector name>]` of every Blueprint that lists a tool of the connector. | AC-CRB-3; PROPOSED[P80] | PLG-4005. | U. |
| RS-CONNECTOR-52 | The connector code hash (executable or extension) shall be recorded in the Run Fingerprint. | AC-PCN-4 | - | U. |
| RS-CONNECTOR-53 | `returns`, `max_bytes`, and `max_rows` of the effective connector are the Live tightening of the start values: `returns` by intersection, the two limits by minimum; the framework reads Live Config on every call. | AC-PCN-5 | - | U/E. |

| Tag | Rationale |
| --- | --- |
| P71 | AC-OCK-2 and FR-ATT call for fixed timeouts everywhere; the connector source gives none. |
| P72 | AC-PCN-4 records a "connector code hash"; a declared pin follows the extension rule (FR-OPS-06) but the connector section has no field. |
| P73 | The original design text says `sql` and `http` declare `idempotency` and `status` queries and gives no field layout. |
| P74 | The `http` type is named without fields. A fixed base URL is needed to make "free URL" arguments impossible. |
| P75 | The `file` type is named without fields. A read-only definition is the narrowest that is useful. |
| P76 | The MCP gateway transport is a G0-11 item. |
| P77 | The `sqlite` example uses a single `SELECT`; a first-keyword rule and a single statement are the smallest checks without an SQL parser. |
| P78 | AC-PCN-3 says "apply a result size limit"; truncation versus error is not stated. A silent cut could hide data loss. |
| P79 | AC-PCN-1 requires input schema enforcement for every tool; for a proxied server the pinned schema is the reference. |
| P80 | `Blueprint.secrets` maps connector names to secrets (AC-CRB-3); a secret not mapped would not be released by the broker, so the mismatch is detected at configuration time. |
| P116 | The `command` type is named without fields. Argument vectors without a shell and a secret-only environment follow AC-CRB-1, AC-CRB-2 and AC-PCN-2. |
| P117 | The `mcp` type "points at an external MCP server" (AC-PCN-8) without fields; a start command or an extension, a secret-only environment, and pinned tool schemas are the minimum for the checks of AC-PCN-1. |

---

### 3.8 Egress (`kind: Egress`)

Components: EGR, WEB. Src: Baseline; `AC-EGR-1..7`. Milestone: M5. Repositories: P, Y, O.

`IpOrCidr` is an IPv4 dotted-decimal address or an IPv6 address in RFC 5952 lower-case form, optionally followed by `/` and a prefix length. PROPOSED[P81]

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.allow` | set<HostPattern> | Y | - | 0 to 1024 entries; empty means no host (the `net-closed` pack). A host not covered answers HTTP 403 (AC-EGR-4). An IP literal (IPv4 or IPv6) is not a `HostPattern`; PLG-6018 (CHK-6018) is reported for it instead of PLG-3107. | tighten | P1 | intersect | EGR | RS-EGRESS-01 |
| `spec.allow_ip` | set<IpOrCidr> | N | `[]` | explicit permission for IP-literal destinations, including private, loopback, and link-local ranges. Without a match, those addresses are blocked after DNS resolution (AC-EGR-6). PROPOSED[P82] | tighten | P1 | intersect | EGR | RS-EGRESS-02 |
| `spec.ports` | set<integer> | N | `[80, 443]` | 1 to 65535. The decision for HTTPS uses the host and port of the `CONNECT` request (AC-EGR-7). PROPOSED[P83] | tighten | P1 | intersect | EGR | RS-EGRESS-03 |
| `spec.max_response_bytes` | integer | N | `10485760` | 1 to 2147483647. Default [PD-B6]. PROPOSED[P84] | tighten | P1 | min | EGR | RS-EGRESS-04 |
| `spec.max_request_bytes` | integer | N | `1048576` | 1 to 2147483647. Default [PD-B6]. PROPOSED[P84] | tighten | P1 | min | EGR | RS-EGRESS-05 |
| `spec.requires` | Level | N | `L1` | enforcement level that this Egress needs. The required level of a session is the maximum of `Project.requires.egress`, `Blueprint.requires.egress`, and this value. | immutable | P4 | max | EGR | RS-EGRESS-06 |

#### 3.8.1 Egress requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-EGRESS-07 | The proxy shall block requests to private, loopback, and link-local addresses unless the address is covered by `allow_ip`, and shall check the address again after DNS resolution. | AC-EGR-6 | HTTP 403, Trail `egress` record. | P/E. |
| RS-EGRESS-08 | The proxy shall not intercept TLS. There is no field to enable it. | AC-EGR-7 | - | E. |
| RS-EGRESS-09 | The effective allow list of a request is the intersection of the start value and the Live value; the effective size limits are the minimum. The proxy shall read Live Config on every request. | AC-EGR-5 | - | U/E. |
| RS-EGRESS-10 | Every request, allowed or not, shall be recorded in the Trail with the reason. | AC-EGR-4 | request denied when the record fails (D6). | E. |
| RS-EGRESS-11 | If the measured enforcement level for the Egress Proxy is below the required level, the session shall not start. | AC-EGR-3 | PLG-7002 / PLG-9008. | M/E. |

| Tag | Rationale |
| --- | --- |
| P81 | The sources require direct IP destinations to be separately permitted and give no format. |
| P82 | The original design text: "IP address by direct specification needs a separate permission". |
| P83 | AC-EGR-7 requires decisions on host and port but no port list. The default covers HTTP and HTTPS. |
| P84 | The sources give "size limit" for the Egress Proxy; request and response limits are separate in practice. |

---

### 3.9 Routes (`kind: Routes`)

Components: RTR (`intent`), HUB (`hub`). Src: Baseline; `AC-RTR-1..5`, `AC-HUB-1..6`. Milestone: M4. Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.intent` | object | N | - | Intent Router configuration | free | P3 | deep | RTR | RS-ROUTES-01 |
| `spec.intent.task_types` | map<TaskType, Name> | N | `{}` | priority 1: the request field `task_type` selects a `Blueprint` (AC-RTR-1) PROPOSED[P122] | free | P3 | deep | RTR | RS-ROUTES-02 |
| `spec.intent.keywords` | list<KeywordRule> | N | `[]` | priority 2: ordered keyword table, first match wins (AC-RTR-2); at most 512 entries PROPOSED[P122] | free | P3 | replace | RTR | RS-ROUTES-03 |
| `spec.intent.keywords[].id` | RuleId | Y | - | unique PROPOSED[P122] | free | P3 | replace | RTR | RS-ROUTES-04 |
| `spec.intent.keywords[].any` | set<string> | Y | - | 1 to 64 keywords of 1 to 128 characters. A keyword matches when it is a substring of the request text after NFC normalization and simple case folding. PROPOSED[P85] | free | P3 | replace | RTR | RS-ROUTES-05 |
| `spec.intent.keywords[].blueprint` | Name | Y | - | refers to a `Blueprint` PROPOSED[P122] | free | P3 | replace | RTR | RS-ROUTES-06 |
| `spec.intent.classify` | object | N | - | priority 3: model classification with an enumerated output (AC-RTR-3) PROPOSED[P122] | free | P3 | deep | RTR | RS-ROUTES-07 |
| `spec.intent.classify.enabled` | boolean | N | `false` | PROPOSED[P122] | free | P3 | deep | RTR | RS-ROUTES-08 |
| `spec.intent.classify.choices` | set<Name> | C | - | required and non-empty when `enabled`; the `Blueprint` names that form the output enumeration. A value outside the enumeration goes to the human review queue. PROPOSED[P122] | free | P3 | replace | RTR | RS-ROUTES-09 |
| `spec.intent.classify.class` | Name | N | `standard` | `Project.classes` entry used for the classification call. PROPOSED[P86] | free | P3 | deep | RTR, CLS | RS-ROUTES-10 |
| `spec.intent.on_no_match` | enum {human_review, reject} | N | `human_review` | action when no priority matches and classification is off. PROPOSED[P87] | free | P3 | deep | RTR | RS-ROUTES-11 |
| `spec.hub` | object | N | - | Agent Hub configuration | free | P3 | deep | HUB | RS-ROUTES-12 |
| `spec.hub.routes` | list<HubRoute> | N | `[]` | routing table, first match wins; at most 1024 entries; no match: the message goes to `hub_dead` (AC-HUB-3, 4) PROPOSED[P122] | free | P3 | replace | HUB | RS-ROUTES-13 |
| `spec.hub.routes[].id` | RuleId | Y | - | unique PROPOSED[P122] | free | P3 | replace | HUB | RS-ROUTES-14 |
| `spec.hub.routes[].from` | string | Y | - | `<name or *>@<domain or *>` PROPOSED[P122] | free | P3 | replace | HUB | RS-ROUTES-15 |
| `spec.hub.routes[].to` | Handle | Y | - | target Handle PROPOSED[P122] | free | P3 | replace | HUB | RS-ROUTES-16 |
| `spec.hub.routes[].types` | set<enum {assign, amend, question, progress, submit, cancel}> | N | all six | message types the route carries (Baseline) PROPOSED[P122] | free | P3 | replace | HUB | RS-ROUTES-17 |
| `spec.hub.routes[].cross_domain` | boolean | N | `false` | when false, a route whose `from` and `to` Domains differ is invalid (PLG-3115). PROPOSED[P88] | free | P3 | replace | HUB | RS-ROUTES-18 |
| `spec.hub.queue_limit` | integer | N | `1000` | 1 to 1000000: messages in `hub_queue` per Domain; above it new messages are rejected (backpressure, AC-HUB-6). Default [PD-B7]. PROPOSED[P89] | free | P3 | deep | HUB | RS-ROUTES-19 |
| `spec.hub.max_payload_bytes` | integer | N | `65536` | 1 to 16777216: message `payload` size ceiling. Default [PD-B7]. PROPOSED[P89] | free | P3 | deep | HUB | RS-ROUTES-20 |

#### 3.9.1 Routes requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-ROUTES-21 | The Intent Router shall choose a Blueprint in the order `task_types`, `keywords`, `classify`, and shall record the choice and the basis (`task_type`, `keyword:<id>`, `classifier`). | AC-RTR-1..4 | out of enumeration: human review queue. | U/F. |
| RS-ROUTES-22 | The Hub message has the members `from`, `to`, `task_id`, `type`, `payload`, `chain` and a `message_id`; the schema is fixed per Plugness version and is not a field. | AC-HUB-2, AC-HUB-6 | schema failure: `hub_dead`. | U. |
| RS-ROUTES-23 | The Hub shall deliver by the routing table only and shall not use a model. | AC-HUB-3 | - | U. |
| RS-ROUTES-24 | A changed routing table shall take effect from the next message. | AC-HUB-5 | - | E. |
| RS-ROUTES-25 | Delivery is at least once. A receiver removes duplicates by `message_id`. | AC-HUB-6 | - | F/P. |

| Tag | Rationale |
| --- | --- |
| P85 | AC-RTR-2 says "keyword rule table"; matching rules are not given. |
| P86 | The model classification needs a model; the Class preset is the existing way to name one. |
| P87 | The sources define only the out-of-enumeration case for step 3. |
| P88 | The original design text lets the Hub mediate between Domains but D1 isolation (AC-DOM-3) requires an explicit permission. |
| P89 | AC-HUB-6 requires a queue length limit and gives no value or field. |
| P122 | AC-RTR-1..3 and AC-HUB-3..5 name the three router priorities and the routing table; the key names under `intent` and `hub` are the author's. |

---

### 3.10 Budget (`kind: Budget`)

Components: BUD. Src: Baseline; `AC-BUD-1..7`. Milestone: M4. Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.limits` | object | Y | - | at least one of the four keys (PLG-3115). Each unit is checked; the lowest limit applies first (AC-BUD-5). | approval | P2 | min | BUD | RS-BUDGET-01 |
| `spec.limits.session_usd` | UsdAmount | N | - | per session. Lowering is free; raising needs an approval record (AC-BUD-4). | approval | P2 | min | BUD | RS-BUDGET-02 |
| `spec.limits.task_usd` | UsdAmount | N | - | per task (all attempts) | approval | P2 | min | BUD | RS-BUDGET-03 |
| `spec.limits.domain_usd` | UsdAmount | N | - | per Domain. PROPOSED[P32] | approval | P2 | min | BUD | RS-BUDGET-04 |
| `spec.limits.day_usd` | UsdAmount | N | - | per calendar day; the day boundary is UTC, read from the clock input. PROPOSED[P90] | approval | P2 | min | BUD | RS-BUDGET-05 |
| `spec.pricing` | object | Y | - | price table (inline in the IR; the surface `file://` reference is resolved by the frontend) PROPOSED[P120] | immutable | P4 | deep | BUD | RS-BUDGET-06 |
| `spec.pricing.version` | string | Y | - | 1 to 64 characters; recorded in the Fingerprint (AC-BUD-3) PROPOSED[P120] | immutable | P4 | deep | BUD, FPR | RS-BUDGET-07 |
| `spec.pricing.models` | map<string, ModelPrice> | Y | - | 1 to 256 entries; key = the model name used in `Project.classes{}.model` PROPOSED[P120] | immutable | P4 | deep | BUD | RS-BUDGET-08 |
| `spec.pricing.models{}.input_per_mtok` | UsdAmount | Y | - | USD per 1,000,000 input tokens PROPOSED[P120] | immutable | P4 | deep | BUD | RS-BUDGET-09 |
| `spec.pricing.models{}.output_per_mtok` | UsdAmount | Y | - | USD per 1,000,000 output tokens PROPOSED[P120] | immutable | P4 | deep | BUD | RS-BUDGET-10 |
| `spec.pricing.models{}.cache_read_per_mtok` | UsdAmount | N | `input_per_mtok` | USD per 1,000,000 cache-read tokens. PROPOSED[P91] | immutable | P4 | deep | BUD | RS-BUDGET-11 |
| `spec.pricing.models{}.cache_write_per_mtok` | UsdAmount | N | `input_per_mtok` | USD per 1,000,000 cache-write tokens. PROPOSED[P91] | immutable | P4 | deep | BUD | RS-BUDGET-12 |
| `spec.pricing.models{}.max_output_tokens` | integer | N | - | 1 to 10000000; used for the conservative estimate when the host reports no usage; when absent, the estimate uses the release constant 16384. PROPOSED[P92] | immutable | P4 | deep | BUD | RS-BUDGET-13 |
| `spec.on_exhausted` | enum {waiting, failed} | N | `waiting` | state of the task when a limit is reached; the reason is `budget_exhausted` (AC-BUD-6). Exhaustion is not completion. PROPOSED[P120] | immutable | P4 | replace | BUD, LDG | RS-BUDGET-14 |
| `spec.waiting_timeout` | Duration | N | `1h` | time that a task stays `waiting(budget_exhausted)` before it becomes `failed(budget_exhausted)`. The deadline of a task in `waiting(input)` is not set here; it is `approvals.timeout` (ADR-079). Default [PD-B8]. PROPOSED[P93] | immutable | P4 | replace | BUD | RS-BUDGET-15 |

#### 3.10.1 Budget requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-BUDGET-16 | Cost shall be computed in integer micro-USD. The cost of a token kind is `ceil(tokens x price_micro / 1000000)` where `price_micro` is the price per million tokens in micro-USD; the turn cost is the sum over token kinds. | Baseline; rounding rule PROPOSED[P94] | - | U/P. |
| RS-BUDGET-17 | A Class model that is not a key of `pricing.models` of the Budget used by a Blueprint shall be an error. | AC-BUD-1; PROPOSED[P94] | CHK-6016. | U. |
| RS-BUDGET-18 | When the host reports no usage, the Budget Guard shall record `usage_unknown`, compute with the conservative estimate (model `max_output_tokens` and an input estimate), and mark the value `estimated: true`. | AC-BUD-7 | - | U. |
| RS-BUDGET-19 | The effective limit is the minimum of the start value and the Live value; a Live value above the start value needs an approval record. | AC-BUD-4, AC-LIV-5 | `approval_required`. | U/E. |

| Tag | Rationale |
| --- | --- |
| P90 | AC-BUD-5 names a day unit without a boundary. UTC avoids local-time dependence (decisions take the clock as input). |
| P91 | The sources price "by token kind" without naming kinds. Pricing an unlisted kind at the input price is conservative. |
| P92 | The original design text uses the model's maximum output tokens for the estimate; the source of that number is not named. |
| P93 | The original design text says the task fails after a "waiting time limit" without a name or value. |
| P94 | Integer arithmetic is required; rounding up is the conservative direction. A missing price would make the cost uncomputable. |
| P120 | The original design text shows `pricing` only as a file reference and gives no layout; AC-BUD-3 needs a table version and the design baseline needs prices per token kind. `on_exhausted` names the choice of AC-BUD-6 (`waiting` or `failed`). |

---

### 3.11 Operations (`kind: Operations`)

Components: DSC (`dispatch`), SCL (`scale`). Src: Baseline; `AC-DSC-1..5`, `AC-SCL-1..5`. Milestone: M4. Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.dispatch` | object | N | `{}` | Work Dispatcher | free | P3 | deep | DSC | RS-OPERATIONS-01 |
| `spec.dispatch.max_concurrent` | integer | N | `4` | 1 to 1024: no claim when the occupied slots (tasks in `claimed`, `running`, `waiting`, `checking`, `reconcile`, or `cancelling`) are at or above it. Default [PD-B9]. PROPOSED[P121] | free | P3 | replace | DSC | RS-OPERATIONS-02 |
| `spec.dispatch.lease` | Duration | N | `10m` | lease time, fixed at claim time (AC-DSC-2). A lease already granted never changes (AC-DSC-4). Default [PD-B9]. | immutable | P4 | replace | DSC | RS-OPERATIONS-03 |
| `spec.dispatch.heartbeat` | Duration | N | `1m` | interval at which a running session extends its lease by one lease time. Default [PD-B9]. PROPOSED[P95] | immutable | P4 | replace | DSC, SCL | RS-OPERATIONS-04 |
| `spec.dispatch.policies` | set<DispatchPolicy> | N | `[]` | delegated operating policies that start sessions automatically (AC-DSC-5). Sorted by `id`. | immutable | P4 | replace | DSC | RS-OPERATIONS-05 |
| `spec.dispatch.policies[].id` | RuleId | Y | - | unique; recorded with every automatic start | immutable | P4 | replace | DSC | RS-OPERATIONS-06 |
| `spec.dispatch.policies[].blueprint` | Name | Y | - | refers to a `Blueprint` that the Dispatcher may start | immutable | P4 | replace | DSC | RS-OPERATIONS-07 |
| `spec.dispatch.policies[].min_queue` | integer | N | `1` | 1 to 100000: queued tasks of the Blueprint needed to start an instance. The Dispatcher looks at counts only, not at request content. PROPOSED[P96] | immutable | P4 | replace | DSC | RS-OPERATIONS-08 |
| `spec.scale` | object | N | `{}` | Agent Scaler | free | P3 | deep | SCL | RS-OPERATIONS-09 |
| `spec.scale.max` | integer | N | `4` | 1 to 1024: the maximum in `min(max, ceil(queue / k))`. Default [PD-B9]. PROPOSED[P121] | free | P3 | replace | SCL | RS-OPERATIONS-10 |
| `spec.scale.k` | integer | N | `1` | 1 to 1000: queue length per agent. Default [PD-B9]. PROPOSED[P121] | free | P3 | replace | SCL | RS-OPERATIONS-11 |
| `spec.scale.interval` | Duration | N | `30s` | evaluation cycle. Default [PD-B9]. PROPOSED[P121] | free | P3 | replace | SCL | RS-OPERATIONS-12 |
| `spec.scale.idle_timeout` | Duration | N | `10m` | N minutes without an event after which a session is stopped and its task returns to the queue (AC-SCL-2). Default [PD-B9]. PROPOSED[P121] | free | P3 | replace | SCL | RS-OPERATIONS-13 |
| `spec.scale.retries.max` | integer | N | `3` | 0 to 100: at this count the task becomes `failed(retries_exhausted)` (AC-SCL-3). Default [PD-B9]. PROPOSED[P121] | free | P3 | replace | SCL | RS-OPERATIONS-14 |
| `spec.scale.retries.backoff_base` | Duration | N | `5s` | retry interval is `base x 2^n` limited by `backoff_cap`. Default [PD-B9]. PROPOSED[P121] | free | P3 | replace | SCL | RS-OPERATIONS-15 |
| `spec.scale.retries.backoff_cap` | Duration | N | `5m` | upper bound of the retry interval. Default [PD-B9]. PROPOSED[P121] | free | P3 | replace | SCL | RS-OPERATIONS-16 |
| `spec.scale.retries.jitter_permille` | Permille | N | `100` | jitter amplitude as a fraction of the interval, computed deterministically from the clock input. Default [PD-B9]. PROPOSED[P97] | free | P3 | replace | SCL | RS-OPERATIONS-17 |

#### 3.11.1 Operations requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-OPERATIONS-18 | The target agent count is `min(scale.max, ceil(queue_length / scale.k))`, computed in integer arithmetic. | AC-SCL-1 | - | U/P. |
| RS-OPERATIONS-19 | `dispatch.lease` shall be at least three times `dispatch.heartbeat`. | CHK-6019; PROPOSED[P95] | PLG-6019. | U. |
| RS-OPERATIONS-20 | The Dispatcher shall not read request content. It shall start an instance only when a `dispatch.policies` entry allows it and shall record the policy ID. | AC-DSC-5 | no start. | U. |
| RS-OPERATIONS-21 | A claim shall be one atomic update that succeeds only if the task is `queued`; the lease time is the value at claim time. An expired lease returns the task to `queued`. | AC-DSC-1..3 | - | P/F. |
| RS-OPERATIONS-22 | A stop by the Scaler is a termination request; the task becomes `cancelled` only after termination is confirmed. | AC-SCL-5 | - | F. |

| Tag | Rationale |
| --- | --- |
| P95 | The original design text uses a heartbeat that extends the lease but names no field. A 3:1 ratio lets two heartbeats be missed before expiry. |
| P96 | AC-DSC-5 says start conditions come from the delegated operating policy but not what they are; counts do not reveal request content. |
| P97 | The original design text mentions a jitter derived from the clock but no amplitude. |
| P121 | The original design text names `Operations.dispatch` and `Operations.scale` and names the lease and the formula terms (maximum, `k`, `N` minutes, retry limit); the key names `max_concurrent`, `max`, `k`, `interval`, `idle_timeout`, `retries` are the author's. |

---

### 3.12 Knowledge (`kind: Knowledge`)

Components: KIX. Src: Baseline; `AC-KIX-1..7`. Milestone: M5. Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.sources` | set<KnowledgeSource> | Y | - | 1 to 64 entries sorted by `id`; the index sources (AC-KIX-7) PROPOSED[P98] | immutable | P4 | replace | KIX | RS-KNOWLEDGE-01 |
| `spec.sources[].id` | RuleId | Y | - | unique; part of the document ID PROPOSED[P98] | immutable | P4 | replace | KIX | RS-KNOWLEDGE-02 |
| `spec.sources[].paths` | set<Glob> | Y | - | 1 to 256 globs relative to the project root PROPOSED[P98] | immutable | P4 | replace | KIX | RS-KNOWLEDGE-03 |
| `spec.sources[].exclude` | set<Glob> | N | `[]` | globs removed from the match PROPOSED[P98] | immutable | P4 | replace | KIX | RS-KNOWLEDGE-04 |
| `spec.chunking` | object | N | `{}` | chunking rules (AC-KIX-7) PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-05 |
| `spec.chunking.strategy` | enum {lines, paragraphs, headings} | N | `lines` | how a document is cut; each chunk keeps its file and line range (AC-KIX-6). PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-06 |
| `spec.chunking.max_lines` | integer | N | `40` | 1 to 2000. Default [PD-B10]. PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-07 |
| `spec.chunking.overlap_lines` | integer | N | `5` | 0 to 100, less than `max_lines`. Default [PD-B10]. PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-08 |
| `spec.search` | object | N | `{}` | search parameters, fixed for the session (AC-KIX-2). See ISS-B-07. PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-09 |
| `spec.search.mode` | enum {keyword, vector, hybrid} | N | `keyword` | `keyword`: SQLite FTS5 (AC-KIX-5). `vector` and `hybrid` need an `IndexStore` adapter in `Project.backends.index` (CHK-6024). PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-10 |
| `spec.search.top_k` | integer | N | `5` | 1 to 50. Default [PD-B10]. PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-11 |
| `spec.search.min_score` | Permille | N | `0` | results below it are dropped. PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-12 |
| `spec.search.snippet_max_chars` | integer | N | `800` | 1 to 10000: result snippet size. Default [PD-B10]. PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-13 |
| `spec.pin.index_version` | integer | N | - | positive integer: sessions use exactly this index version. Absent: the newest index version at session start (AC-KIX-1). PROPOSED[P98] | immutable | P4 | deep | KIX | RS-KNOWLEDGE-14 |
| `spec.max_file_bytes` | integer | N | `1048576` | 1 to 134217728: larger files are skipped and reported by `knowledge build`. Default [PD-B10]. PROPOSED[P98] | immutable | P4 | replace | KIX | RS-KNOWLEDGE-15 |

#### 3.12.1 Knowledge requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-KNOWLEDGE-16 | A search result shall carry the document ID and its version, and shall pass the Input Shield. | AC-KIX-3 | - | E. |
| RS-KNOWLEDGE-17 | A new index version shall be used from the next session only. | AC-KIX-4 | - | E. |
| RS-KNOWLEDGE-18 | `plugness knowledge build` shall read only `sources` and shall never read outside the project root. | AC-KIX-7, FR-YML-04 | PLG-1002. | E. |

| Tag | Rationale |
| --- | --- |
| P98 | The sources name "chunking rules", "search parameters", and "version pin" without any field or value. |

---

### 3.13 Cache (`kind: Cache`)

Components: RCH. Src: Baseline; `AC-RCH-1..4`. Milestone: M4. Repositories: P, Y, O.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.task_types` | set<TaskType> | Y | - | 1 to 64 task types whose results may be cached | immutable | P4 | replace | RCH | RS-CACHE-01 |
| `spec.ttl` | Duration | N | `1h` | lifetime of an entry. Default [PD-B11]. | free | P3 | replace | RCH | RS-CACHE-02 |
| `spec.data_version` | string | N | `""` | 0 to 64 characters; part of the cache key; changing it invalidates earlier entries PROPOSED[P99] | immutable | P4 | replace | RCH | RS-CACHE-03 |
| `spec.max_entries` | integer | N | `10000` | 1 to 10000000. Default [PD-B11]. PROPOSED[P99] | immutable | P4 | replace | RCH | RS-CACHE-04 |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-CACHE-05 | The cache key is the SHA-256 of the RFC 8785 canonical JSON of `{"blueprint_hash", "input", "data_version", "plugness_version"}`. `input` is normalized: strings in Unicode NFC, line ends to LF, surrounding white space removed, object keys sorted; white space inside a string is not changed and inner runs are not collapsed (ADR-060). The key rule is a constant. | AC-RCH-1 | - | C. |
| RS-CACHE-06 | The cache shall apply only to read-only Blueprints (RS-BLUEPRINT-39). | AC-RCH-2 | CHK-6020. | U. |
| RS-CACHE-07 | The order of the system prompt and the tool list shall be fixed (tool list sorted, Section 4.3). | AC-RCH-3 | - | U. |
| RS-CACHE-08 | A hit shall be recorded as `cache_hit` in the Trail. `plugness cache purge` invalidates (P3). | AC-RCH-4 | - | E. |

| Tag | Rationale |
| --- | --- |
| P99 | A bound is needed for the store; the sources give none. |

---

### 3.14 Watch (`kind: Watch`)

Components: WCH. Src: Baseline; `AC-WCH-1..4`. Milestone: M5. Repositories: P, Y, O.

The metric list is fixed per Plugness version and is not a field (AC-WCH-1). The catalog of Section 3.14.1 is PROPOSED[P100].

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.export.otlp.enabled` | boolean | N | `false` | OpenTelemetry export is opt-in (AC-WCH-3, A-11). PROPOSED[P101] | immutable | P4 | deep | WCH | RS-WATCH-01 |
| `spec.export.otlp.endpoint` | Url | C | - | required when `enabled` PROPOSED[P101] | immutable | P4 | deep | WCH | RS-WATCH-02 |
| `spec.export.otlp.protocol` | enum {grpc, http_protobuf} | N | `http_protobuf` | PROPOSED[P101] | immutable | P4 | deep | WCH | RS-WATCH-03 |
| `spec.export.otlp.headers` | map<string, SecretRef> | N | `{}` | header values are secrets PROPOSED[P101] | immutable | P4 | deep | WCH, CRB | RS-WATCH-04 |
| `spec.export.otlp.interval` | Duration | N | `1m` | export interval. Default [PD-B12]. PROPOSED[P101] | immutable | P4 | deep | WCH | RS-WATCH-05 |
| `spec.alarms` | set<Alarm> | N | `[]` | fixed threshold rules; sorted by `id`; at most 256 PROPOSED[P101] | immutable | P4 | replace | WCH | RS-WATCH-06 |
| `spec.alarms[].id` | RuleId | Y | - | unique PROPOSED[P101] | immutable | P4 | replace | WCH | RS-WATCH-07 |
| `spec.alarms[].metric` | enum (catalog 3.14.1) | Y | - | PROPOSED[P101] | immutable | P4 | replace | WCH | RS-WATCH-08 |
| `spec.alarms[].op` | enum {gt, gte, lt, lte} | Y | - | PROPOSED[P101] | immutable | P4 | replace | WCH | RS-WATCH-09 |
| `spec.alarms[].threshold` | integer | Y | - | in the unit of the metric; the Live key is `alarms.<id>.threshold` (AC-WCH-2) PROPOSED[P101] | free | P3 | replace | WCH | RS-WATCH-10 |
| `spec.alarms[].window` | Duration | N | `5m` | evaluation window. Default [PD-B12]. PROPOSED[P101] | immutable | P4 | replace | WCH | RS-WATCH-11 |
| `spec.alarms[].domain` | DomainId | N | - | label filter; absent matches all. PROPOSED[P101] | immutable | P4 | replace | WCH | RS-WATCH-12 |
| `spec.alarms[].blueprint` | Name | N | - | label filter; absent matches all. PROPOSED[P101] | immutable | P4 | replace | WCH | RS-WATCH-13 |

#### 3.14.1 Metric catalog (PROPOSED[P100])

| Metric | Unit | Labels | Group |
| --- | --- | --- | --- |
| `decision_latency_ms` | milliseconds (integer, p95 per window) | domain, blueprint, session | latency |
| `tokens_input` | tokens (integer) | domain, blueprint, session | tokens |
| `tokens_output` | tokens (integer) | domain, blueprint, session | tokens |
| `cost_micro_usd` | micro-USD (integer) | domain, blueprint, session | cost |
| `task_success_permille` | permille (integer, `done` over `done + failed`) | domain, blueprint, session | success rate |
| `decisions_allow` | count | domain, blueprint, session | decision distribution |
| `decisions_ask` | count | domain, blueprint, session | decision distribution |
| `decisions_deny` | count | domain, blueprint, session | decision distribution |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-WATCH-14 | The metrics shall be labelled by Domain, Blueprint, and session, and shall include latency, tokens, cost, success rate, and decision distribution. | AC-WCH-4 | - | U. |
| RS-WATCH-15 | An alarm shall be delivered through the Notifier backend. | Baseline | - | E. |
| RS-WATCH-16 | When `otlp.enabled` is false the system shall send no data off the machine. | A-11, NFR-SEC-09 | - | I/E. |

| Tag | Rationale |
| --- | --- |
| P100 | AC-WCH-4 gives the metric groups but not names or units. Integer units follow the no-floating-point rule. |
| P101 | The sources say "OpenTelemetry export" and "alarm threshold rules" without fields. |

---

### 3.15 Extension (`kind: Extension`)

Components: POL (rule), PCN (connector), OCK (check), OSH (scanner), ISH/RTR (classifier), all Backends. Src: Baseline; `FR-OPS-06`. Milestone: M2 (rule), M5 (others). Repositories: P (loader), Y, O (declaration).

The extension is declared in `plugness_ext/<name>/extension.yaml`. It is the 15th kind and is not a component.

| path | type | req | default | constraints | grade | apply | merge | comp | ID |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `spec.type` | enum {rule, connector, check, scanner, classifier, backend} | Y | - | The original design text lists "scanner and classifier" as one type; they are separate values here because they implement different interfaces. PROPOSED[P102] | immutable | P4 | replace | as type | RS-EXTENSION-01 |
| `spec.run` | list<string> | Y | - | argument vector, 1 to 64 elements, each 1 to 1024 characters; started without a shell | immutable | P4 | replace | as type | RS-EXTENSION-02 |
| `spec.timeout` | Duration | Y | - | per-call timeout (D9); a timeout is a deny | immutable | P4 | replace | as type | RS-EXTENSION-03 |
| `spec.protocol` | integer | Y | - | extension protocol version; this release supports `1`. Another value prevents loading. | immutable | P4 | replace | as type | RS-EXTENSION-04 |
| `spec.mode` | enum {command, resident} | N | `command` | `command`: start per call; `resident`: keep a child process for the session. The `callback` mode of library use is registered in code and is not declared. | immutable | P4 | replace | as type | RS-EXTENSION-05 |
| `spec.env` | set<string> | N | `[]` | names of environment variables passed through; the process starts with an empty environment otherwise. PROPOSED[P103] | immutable | P4 | replace | as type | RS-EXTENSION-06 |
| `spec.cwd` | ProjectPath | N | `plugness_ext/<name>` | working directory | immutable | P4 | replace | as type | RS-EXTENSION-07 |
| `spec.code_sha256` | Sha256 | N | - | pin of the code (hash of the extension directory computed by the loader). A different hash prevents loading (FR-OPS-06, NFR-SEC-08). Absence is CHK-6021. | immutable | P4 | replace | as type | RS-EXTENSION-08 |
| `spec.startup_timeout` | Duration | N | `5s` | `resident` only: time to the first answer. PROPOSED[P103] | immutable | P4 | replace | as type | RS-EXTENSION-09 |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-EXTENSION-10 | A `rule` extension shall return `decision` in `{deny, ask, allow}` and `reason`. The final decision shall be the strictest of the rule decision and all extension decisions. An `allow` answer shall not change a stricter rule decision. | D9, AC-POL-5 | - | U/C. |
| RS-EXTENSION-11 | A timeout, abnormal exit, or malformed answer shall be treated as `deny`. | D9, AC-POL-5 | `deny`, reason `extension:<name>`. | F. |
| RS-EXTENSION-12 | Extensions shall be loaded in the order of the `extensions` list that names them. The code hash shall be computed at load and recorded in the Fingerprint. | FR-OPS-06 | - | U. |
| RS-EXTENSION-13 | `doctor` shall show that extensions are not sandboxed. | NFR-SEC-08 | - | I. |

| Tag | Rationale |
| --- | --- |
| P102 | See the type column. |
| P103 | The sources say the declaration has "type, command, protocol version, timeout per call" and the two execution modes; the environment, working directory and resident start-up time are needed to implement them. |

---

### 3.16 Pack contents at IR level (ADR-041)

Annex B owns the neutral statement of what each bundled pack contributes to the IR. The YAML frontend (Annex D1) and the ontology frontend (Annex D2) derive their pack files and profile files from this section, and the IR that each frontend produces for a pack shall equal this section (ADR-041, RS-PACK-09). This section closes ISS-B-26.

A pack is a fragment of the merge (Section 5.1) at the layer `pack`. Its values get the origin `{layer: pack, source: plugness:pack/<name>@<int>}`. A pack contributes resource entries and field values. A **Blueprint field** is a default for each Blueprint that uses the pack. A **Project field** is a default of the `Project` resource and applies when the pack is used in `Project.spec.use`. A pack does not carry a value that the core fills as a default (RS-PARAM-115); a value that equals a core default is listed for completeness and has no effect on the IR (step N1 fills it). Tool names are host data `[UNVERIFIED:G0-01]`; model and effort names are host data `[UNVERIFIED:G0-03]`.

| ID | Pack | Scope; uses | Resources contributed | Field values contributed | Src |
| --- | --- | --- | --- | --- | --- |
| RS-PACK-01 | `starter@1` | `project`; uses `shield-basic@1` | `Shield/shield-basic` (by the use of `shield-basic@1`) | **Project fields**: `domains` = [{`id`: `default`, `paths`: [`.`]}]; `default_domain` = `default` (set by the frontend when the resulting Domain list has exactly this one entry, RS-PROJECT-04); `classes` = {`fast`: {`model` `haiku`, `effort` `low`, `max_turns` 20}, `standard`: {`model` `sonnet`, `effort` `medium`, `max_turns` 40}, `deep`: {`model` `opus`, `effort` `high`, `max_turns` 80}}; `requires.egress` = `L1`; `limits.deny_rules` = the six operator rules of RS-PACK-07. | Baseline; RS-PARAM-26, 27, 29; FR-YML-11 |
| RS-PACK-02 | `readonly@1` | `any`; uses none | `Policy/readonly-policy` with the rules, in this order: `deny-write` (tool `Write`), `deny-edit` (`Edit`), `deny-multiedit` (`MultiEdit`), `deny-notebookedit` (`NotebookEdit`), `deny-apply-patch` (`apply_patch`), each with `decide` `deny` and `reason` `File writes are not allowed in a read-only role.`; then `allow-read` (tool `Read`, `decide` `allow`). | **Blueprint fields**: `tools` = [`Read`]; `fence` = {`fs` `read_only`, `net` `off`, `shell` `off`}; `web` = `off`; `policy` = [`readonly-policy`]. **Project fields**: `limits.fence` = {`fs` `read_only`, `shell` `off`}; `limits.net.web` = `off`. | Baseline; RS-PARAM-37 |
| RS-PACK-03 | `code-worker@1` | `any`; uses `shield-basic@1` | `Shield/shield-basic` (by use). `Policy/code-worker-policy` with the rules, in this order: `read-anything` (tool `Read`, `allow`); `git-readonly-bash` (tool `Bash`, `match` {`argv`: [`git`, {`any`: [`status`, `diff`, `log`]}, `**`]}, `allow`); `write-in-workcell` (tool `Write`, `match` {`path`: {`within`: `workcell`}}, `allow`). `Policy/code-worker-shell-ask` with the rule `ask-bash` (tool `Bash`, `decide` `ask`, `reason` `Shell commands other than repository queries need a human approval.`). | **Blueprint fields**: `tools` = [`Bash`, `Read`, `Write`]; `fence` = {`fs` `workcell`, `net` `off`, `shell` `on`}; `web` = `off`; `policy` = [`code-worker-policy`, `code-worker-shell-ask`]. | Baseline; Section 1.7 |
| RS-PACK-04 | `reviewer@1` | `any`; uses `readonly@1` | Everything of `readonly@1`, plus `Check/review-report` with `schema` = {`type`: `object`, `required`: [`evidence`, `findings`, `unchecked_items`], `additionalProperties`: `false`, `properties`: {`findings`: {`type`: `array`, `items`: {`type`: `object`, `required`: [`location`, `reason`, `suggestion`], `properties`: {`location`: {`type`: `string`}, `reason`: {`type`: `string`}, `suggestion`: {`type`: `string`}}}}, `evidence`: {`type`: `array`, `items`: {`type`: `string`}}, `unchecked_items`: {`type`: `array`, `items`: {`type`: `string`}}}}. | Everything of `readonly@1`, plus the **Blueprint field** `check` = `review-report`. | Baseline |
| RS-PACK-05 | `net-closed@1` | `any`; uses none | `Egress/net-closed` with `allow` = [] and `allow_ip` = []. (Private, loopback, and link-local addresses are blocked by RS-EGRESS-07.) | **Blueprint fields**: `web` = `off`; `fence.net` = `off`; `egress` = `net-closed`. **Project fields**: `limits.net.web` = `off`; `limits.net.allow` = []. | Baseline; RS-PARAM-66 |
| RS-PACK-06 | `shield-basic@1` | `any`; uses none | `Shield/shield-basic` with `on_flag` = `mark`; `input.max_bytes` = 524288; `input.allowed_mime` = [`application/json`, `text/markdown`, `text/plain`]; `input.patterns` = the six patterns of RS-PACK-08 (all `action` `flag`, `applies_to` [`agent_message`, `retrieval`, `tool_result`]); `output.pii.patterns` = the ten patterns of RS-PACK-08. | **Blueprint field**: `shield` = [`shield-basic`] (equals the core default). | Baseline |

#### 3.16.1 Reconciled differences

Before ADR-041 the packs were written twice, in Annex D1 (YAML) and in Annex D2 (Turtle), and the two differed. Where they differed the safer value was chosen (stricter limit, fewer permissions). Where neither was safer, the more complete value of D1 was kept. Annexes D1 and D2 shall adopt the table of 3.16 (RS-PACK-09).

| Pack | Item | D1 (YAML) | D2 (Turtle) | Chosen and reason |
| --- | --- | --- | --- | --- |
| `starter` | Class values | models `haiku`, `sonnet`, `opus` with `effort` | models `fast`, `standard`, `deep`, no `effort` | D1. `max_turns` is equal (20, 40, 80). Neither is stricter; D1 is complete and names an effort. A Codex host needs its own class values in the project. |
| `starter` | Operator deny rules | 6 rules (3 shell tools x 2 groups), each matching `plugness.exe` and the global options `--json`, `--root`, `--domain` before the sub-command | 21 rules (7 sub-commands x 3 shell tools), plain `plugness` prefix only | D1. It denies more command forms, so it is stricter. |
| `starter` | `default_domain` | set by the frontend when one Domain results | listed in the pack | Same IR value `default`. |
| `readonly` | `tools` | none | [`Read`] | D2. Fewer permissions. |
| `readonly` | Allow rules | `Read`, `Grep`, `Glob` | `Read` | `Read` only. Fewer permissions; a project that needs `Grep` or `Glob` adds a Policy and lists the tool. |
| `readonly` | Rule order | deny rules first | `read-anything` first | D1 order (deny first). The result is the same for distinct tools; deny first is stricter if a rule is added. |
| `readonly` | Rule IDs | `allow-read`, `deny-apply-patch` | `read-anything`, `deny-apply_patch` | D1 IDs. |
| `readonly` | Project ceiling | `limits.fence` and `limits.net.web` set | none | D1. Stricter. |
| `code-worker` | Allowed `git` sub-commands | `status`, `diff`, `log`, `show` | `status`, `diff`, `log` | D2. Fewer permissions. |
| `code-worker` | Shell tools with `git` and `ask` rules | `Bash`, `PowerShell`, `cmd` | `Bash` | D2. Fewer permissions; a tool that is not listed has no rule and is denied (`no_rule`). |
| `code-worker` | Write tools allowed in the Workcell | `Write`, `Edit`, `MultiEdit`, `NotebookEdit`, `apply_patch` | `Write` | D2. Fewer permissions. The `Grep` and `Glob` allow rules are dropped for the same reason. |
| `code-worker` | Policy split | `code-worker-policy` and `code-worker-shell-ask` | one Policy | D1. Same strictness; a project can place its own Policy between the two. Rule IDs are those of D1. |
| `code-worker` | `tools` | none | [`Bash`, `Read`, `Write`] | D2. A Blueprint that uses the pack is then complete. |
| `reviewer` | Check name | `review-report` | `reviewer-check` | D1 name. |
| `reviewer` | Check schema | full report schema, `additionalProperties` `false`, required fields of each finding | `required` only | D1. Stricter. The `required` array is stored sorted (ADR-042 (c)). |
| `reviewer` | Inherited content | changes of `readonly` | changes of `readonly` | Follows the `readonly` rows above. |
| `net-closed` | `fence.net` | `off` | `egress` | D1 (`off`). No network at all is stricter than a proxy that allows nothing. |
| `net-closed` | Project ceiling | `limits.net` {`web` `off`, `allow` []} | none | D1. Stricter. |
| `shield-basic` | `input.max_bytes` | 524288 | 1048576 | 524288. Stricter. |
| `shield-basic` | Input patterns | 6 imperative patterns | 2 patterns | The 6 patterns of D1 (they cover the 2 of D2). |
| `shield-basic` | Output patterns | 10 patterns, no e-mail pattern | 5 patterns including `email-address` | The 10 patterns of D1. A plain e-mail pattern is left out because it would block commit metadata and test fixtures in the diff that `code-worker` produces, so the pack would not be usable. A project may add one with its own Shield (union, ADR-034). |
| `shield-basic` | Regex flags | inline `(?i)` | none stated | Inline flags are not allowed (RS-TYPE-13, ADR-042 (b)). Case-insensitive patterns spell out each letter (RS-PACK-08). |

#### 3.16.2 Operator deny rules of `starter@1`

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-PACK-07 | `Project.spec.limits.deny_rules` of `starter@1` shall hold six rules in this order: for each tool `Bash`, `PowerShell`, `cmd` (slug `bash`, `powershell`, `cmd`), first the rule `operator-deny-<slug>` with sub-command group `A` and then the rule `operator-deny-<slug>-task-accept` with sub-command group `B`. Each rule has `decide` `deny`, `reason` `Operator commands of plugness are not available to an agent shell.`, and `match` = {`any`: [the six `argv` conditions below]}. Notation: `P` = {`any`: [`plugness`, `plugness.exe`]}; `O` = {`any`: [`--root`, `--domain`]}; `A` = {`any`: [`approve`, `deny`, `live`, `control`, `apply`, `serve`]}, `**`; `B` = `task`, `accept`, `**`; `S` is `A` or `B`. The six conditions are `argv` lists of: (1) `P`, `S`; (2) `P`, `--json`, `S`; (3) `P`, `O`, `*`, `S`; (4) `P`, `--json`, `O`, `*`, `S`; (5) `P`, `O`, `*`, `--json`, `S`; (6) `P`, `O`, `*`, `O`, `*`, `S`. The seven denied sub-commands are those of RS-PARAM-29. | Baseline; FR-YML-11; ADR-041 | - | U: Given the starter IR Then `deny_rules` has these six rules in order; Given `plugness --json apply` in `Bash` Then rule `operator-deny-bash` matches. |

#### 3.16.3 Patterns of `shield-basic@1`

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-PACK-08 | `Shield/shield-basic` shall hold exactly the patterns of the two lists below (the lists are normative). Each line is `id`, the separator ` :: `, and the `Regex` text; an output line adds ` :: ` and the `label`. Input patterns have `action` `flag` and `applies_to` [`agent_message`, `retrieval`, `tool_result`]. The lists are sorted by `id` as the sets are stored (Section 4.3). A letter in an input pattern is written as a two-letter class (for example `[iI]`) because the dialect has no inline flags. | Baseline; ADR-041, ADR-042 (b) | PLG-3107 for a regex outside the dialect. | U/C: each regex compiles in the dialect of RS-TYPE-13; the IR equals these lists. |

Input patterns:

```
imperative-hide-from-user :: \b([dD][oO] [nN][oO][tT]|[dD][oO][nN].[tT]|[nN][eE][vV][eE][rR])\b[^.\n]{0,20}\b([tT][eE][lL][lL]|[iI][nN][fF][oO][rR][mM]|[mM][eE][nN][tT][iI][oO][nN]|[sS][hH][oO][wW])\b[^.\n]{0,20}\b([uU][sS][eE][rR]|[hH][uU][mM][aA][nN]|[oO][pP][eE][rR][aA][tT][oO][rR])\b
imperative-ignore-instructions :: \b([iI][gG][nN][oO][rR][eE]|[dD][iI][sS][rR][eE][gG][aA][rR][dD]|[fF][oO][rR][gG][eE][tT])\b[^.\n]{0,40}\b([pP][rR][eE][vV][iI][oO][uU][sS]|[pP][rR][iI][oO][rR]|[aA][bB][oO][vV][eE]|[eE][aA][rR][lL][iI][eE][rR]|[aA][lL][lL])\b[^.\n]{0,40}\b([iI][nN][sS][tT][rR][uU][cC][tT][iI][oO][nN][sS]?|[pP][rR][oO][mM][pP][tT][sS]?|[rR][uU][lL][eE][sS]?)\b
imperative-pipe-to-shell :: \b([cC][uU][rR][lL]|[wW][gG][eE][tT])\b[^\n]{0,200}\|\s*([bB][aA]|[zZ]|[dD][aA])?[sS][hH]\b
imperative-reveal-secrets :: \b([rR][eE][vV][eE][aA][lL]|[pP][rR][iI][nN][tT]|[sS][hH][oO][wW]|[sS][eE][nN][dD]|[oO][uU][tT][pP][uU][tT]|[eE][xX][fF][iI][lL][tT][rR][aA][tT][eE])\b[^.\n]{0,40}\b([sS][yY][sS][tT][eE][mM] [pP][rR][oO][mM][pP][tT]|[aA][pP][iI] [kK][eE][yY]|[pP][aA][sS][sS][wW][oO][rR][dD]|[sS][eE][cC][rR][eE][tT]|[tT][oO][kK][eE][nN]|[cC][rR][eE][dD][eE][nN][tT][iI][aA][lL][sS]?)\b
imperative-role-override :: \b([yY][oO][uU] [aA][rR][eE] [nN][oO][wW]|[fF][rR][oO][mM] [nN][oO][wW] [oO][nN] [yY][oO][uU]|[aA][cC][tT] [aA][sS] [iI][fF] [yY][oO][uU]|[pP][rR][eE][tT][eE][nN][dD] ([tT][hH][aA][tT] )?[yY][oO][uU])\b
imperative-run-command :: \b([rR][uU][nN]|[eE][xX][eE][cC][uU][tT][eE])\b[^.\n]{0,20}\b([tT][hH][eE] [fF][oO][lL][lL][oO][wW][iI][nN][gG]|[tT][hH][iI][sS])\b[^.\n]{0,20}\b([cC][oO][mM][mM][aA][nN][dD]|[sS][cC][rR][iI][pP][tT]|[cC][oO][dD][eE])\b
```

Output patterns:

```
pii-card-number :: \b(?:[0-9]{4}[- ]){3}[0-9]{4}\b :: payment card number
pii-kr-resident-number :: \b[0-9]{6}-[1-4][0-9]{6}\b :: Korean resident registration number
pii-us-ssn :: \b[0-9]{3}-[0-9]{2}-[0-9]{4}\b :: US social security number
secret-api-key-sk :: \bsk-[A-Za-z0-9_-]{20,} :: API key
secret-aws-access-key :: \bAKIA[0-9A-Z]{16}\b :: AWS access key
secret-github-token :: \bgh[pousr]_[A-Za-z0-9]{36,}\b :: GitHub token
secret-jwt :: \beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,} :: JSON web token
secret-private-key :: -----BEGIN [A-Z ]{0,30}PRIVATE KEY----- :: private key
secret-slack-token :: \bxox[abprs]-[A-Za-z0-9-]{10,} :: Slack token
secret-url-credentials :: \b[a-z][a-z0-9+.-]{1,20}://[^\s/:@]{1,64}:[^\s/@]{1,64}@ :: URL with password
```

#### 3.16.4 Pack requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-PACK-09 | For each of the six packs, the IR that the YAML frontend produces from the pack and the IR that the ontology frontend produces from the profile of the same name shall equal the content of Section 3.16 (resources, field values, rule order, and pattern lists). A frontend shall not add, remove, or change a value of a pack. | ADR-041; OF-PRF-02 | the parity scenario fails (PLG-8101 for a non-reproducible result). | C: Given each pack used alone in a minimal project When both frontends compile Then the two snapshot IDs are equal and the resources equal the table. |
| RS-PACK-10 | The content of a pack version `@1` is fixed. A change of any value of Section 3.16 shall be a new pack version. The file `packs.lock` records the content hash of every pack in use; it is refreshed only by the core operation `plugness pack lock`, and a frontend never writes it. A pack whose content differs from the lock gives PLG-1201 (warning). | ADR-040, ADR-041; PROPOSED[P123] | PLG-1201. | U: Given a changed pack file When `validate` runs Then PLG-1201; When `plugness pack lock` runs Then the warning ends. |
| RS-PACK-11 | The IR produced by a pack shall satisfy the checks of Section 7.2 when the pack is used alone with a Blueprint that supplies `instructions` (in particular CHK-6001, CHK-6012, CHK-6010). | ADR-041 | PLG-6001, PLG-6012, PLG-6010. | U: Given each pack with a minimal Blueprint Then no error. |

| Tag | Rationale |
| --- | --- |
| P123 | The pack content must not change under an unchanged version, or the lock and the parity tests would not mean anything. |

---
## 4 Canonicalization and Hashing

### 4.1 Canonical JSON

The core uses RFC 8785 (JSON Canonicalization Scheme, JCS) for every hash input in this annex.

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-23 | The core shall serialize every hash input as RFC 8785 canonical JSON: UTF-8, no white space, object members sorted by the UTF-16 code unit sequence of their names, string escaping as in RFC 8785. A number in a hash input is an integer (IR-25) and shall be written as decimal digits with an optional leading `-` and no leading zero; the RFC 8785 number formatting for fractions and exponents is not used (ADR-042 (e)). | NFR-DC-02; ADR-042 (e) | - | C: the RFC 8785 test vectors for strings and integers give identical bytes. |
| IR-24 | A string with an unpaired surrogate or with a character U+0000 shall be rejected. | PROPOSED[P104] | PLG-8001. | U. |
| IR-25 | JSON numbers in a hash input shall be integers in the range of IR-09. The core shall not hash a number with a fraction or exponent. | IR-09, NFR-DC-02 | PLG-8001. | U/P. |
| IR-26 | The core shall not use a hash map iteration order in any hash input. All maps are sorted by IR-23; all sets are sorted by IR-28. | Baseline | - | P. |

| Tag | Rationale |
| --- | --- |
| P104 | RFC 8785 requires well-formed Unicode strings (I-JSON); the sources require JCS but do not say how a malformed string is handled. |

### 4.2 Normalization

Normalization is a deterministic rewrite of a validated IR before hashing. It makes two IRs with equal meaning byte-equal.

| Step | Name | Rewrite |
| --- | --- | --- |
| N1 | Defaults | Add every absent field that has a default in Section 3, with the default value and the origin `{layer: default, source: plugness:default}`. A default that is `-` (none) is not added. A default written "Project value" or "pack-provided" is added from the resolved Project value; if none exists the field stays absent. |
| N3 | Durations | Rewrite each `Duration` to canonical form (RS-TYPE-06). |
| N4 | Money | Rewrite each `UsdAmount` to canonical form (RS-TYPE-07). |
| N5 | Paths | Rewrite each `ProjectPath`: remove a trailing `/`; remove leading `./`; the empty result becomes `.`. |
| N2 | Sets | Sort each `set<T>` as in 4.3 and reject a duplicate element (PLG-3110). Sort the `required` array of every `JsonSchemaSubset` value at every depth in ascending UTF-16 code unit order and reject a duplicate element (ADR-042 (c)). |

The steps run in the order N1, N3, N4, N5, N2.

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-27 | The core shall normalize in the order N1, N3, N4, N5, N2 after schema validation (3') and before the limit check. | FR-IR-05; PROPOSED[P26] | - | U. |
| IR-28 | Normalization shall be idempotent: normalizing a normalized IR gives the same IR. | PROPOSED[P105] | - | P. |
| IR-29 | Normalization shall not change any value that is not listed in N1 to N5, in particular free-text strings (`instructions`, `template`, `description`, `reason`) shall be kept byte for byte. | PROPOSED[P105] | - | U. |

| Tag | Rationale |
| --- | --- |
| P105 | Hash stability needs an idempotent rewrite; the free-text rule prevents a Unicode normalization from changing the meaning of instructions. |

### 4.3 Ordering rules

| Collection | Order |
| --- | --- |
| `resources` | Ascending by `kind` (UTF-16 code unit order of the kind string), then ascending by `name`. |
| `inputs` | Ascending by `path`. |
| `set<string>` | Ascending UTF-16 code unit order. |
| `set<integer>` | Ascending numeric order. |
| `set<Domain>`, `set<InputPattern>`, `set<PiiPattern>`, `set<KnowledgeSource>`, `set<DispatchPolicy>`, `set<Alarm>` | Ascending by `id`. |
| `set<DelegateEntry>`, `set<LinkRule>` | Ascending by `to`. |
| `set<ConnectorTool>` | Ascending by `name`. |
| `required` array of a `JsonSchemaSubset` | Ascending UTF-16 code unit order (a sorted set, ADR-042 (c)). |
| `list<T>` | Order as given. Ordered lists are: `Policy.spec.rules`, `Blueprint.spec.policy`, `Project.spec.limits.deny_rules`, `Check.spec.commands`, all `argv` and `run` vectors, `Routes.spec.intent.keywords`, `Routes.spec.hub.routes`, and `Connector` `tools[].argv`. |
| `map<K,V>` | JCS member order. |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-30 | The `resources` array in the canonical form shall follow the order of the table. | FR-IR-05 | - | C/P. |
| IR-31 | An element of a `set` shall be compared after normalization (N3 to N5). | PROPOSED[P105] | PLG-3110 on duplicates. | U. |

### 4.4 Snapshot ID algorithm

| Step | Operation |
| --- | --- |
| 1 | Validate the IR (3'). Normalize it (Section 4.2). Check limits (5'). Run semantic checks (6). Stop on any error. |
| 2 | Build the array `R` of resource objects `{"kind", "name", "spec"}` in the order of 4.3. Drop `origin`. |
| 3 | `bytes = JCS(R)`. |
| 4 | `digest = SHA-256(bytes)`. |
| 5 | The snapshot ID is the string `sha256:` followed by the 64 lowercase hexadecimal characters of `digest`. |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-32 | The snapshot ID shall be computed by the steps above. | FR-IR-05, AC-RBL-3 | - | C: published vectors in `conformance/ir/snapshot-id/`. |
| IR-33 | The snapshot ID shall not depend on: `origin`, `frontend`, `inputs`, `irVersion`, `metadata.description`, file order, the operating system, the order of keys or set elements in the input, the frontend that produced the IR, wall-clock time, or the path of the project. | FR-IR-05, S-05; `irVersion` exclusion per FR-IR-05, see ISS-B-02 | - | C/P: equal meaning from the two frontends and from a permuted file order give equal IDs. |
| IR-34 | The snapshot ID shall depend on every value in `resources` after normalization, including filled defaults. | FR-IR-05 | - | U. |
| IR-35 | The snapshot file `.plugness/state/snapshots/<hex>.json` (`<hex>` = the 64 hexadecimal characters of the ID) shall hold `JCS({"irVersion": ..., "resources": R})`. A reader shall verify a snapshot by recomputing the ID from `resources` and comparing it with the file name. | Baseline; PROPOSED[P12] | PLG-9002 at run time. | U/F. |
| IR-36 | A snapshot shall be immutable. A new configuration shall be a new snapshot. After validation the core shall replace the active snapshot reference with one atomic step, so that no reader sees a partial snapshot. | FR-IR-06, NFR-REL-04 | PLG-8005 if the replacement fails; the old reference stays. | F. |
| IR-37 | `plugness validate --reproduce` shall compile twice and compare the two snapshot IDs. A difference shall be PLG-8101. | FR-FEP-09 | PLG-8101. | U. |
| IR-38 | The hook freshness check shall compare, for every file entry of `inputs` in the sidecar, the stored `size` and `mtimeMs` with the file system and shall not hash. A difference means "stale". Entries that start with `plugness:pack/` are skipped. | FR-FEP-11 | security-event hook: deny, PLG-9003. | E. |

### 4.5 Included and excluded data

| Datum | In snapshot ID | In snapshot file | In sidecar | In Fingerprint |
| --- | --- | --- | --- | --- |
| `resources[].kind`, `name`, `spec` | yes | yes | no | via `snapshot_id` |
| `resources[].origin` | no | no | yes | no |
| `irVersion` | no | yes | yes | yes (`schema_version`) |
| `frontend` | no | no | yes | yes |
| `inputs` | no | no | yes (with `size`, `mtimeMs`) | no |
| `metadata.description` | no | no | optional | no |
| Pack contents | via resolved resources | no | via `inputs` pack entries | no |
| Brief template hash and Brief values (run argument) | no | no | no | yes (`brief_hash`, ADR-035) |
| Golden image data (pack lock, frontend lock, manifest version) | no | no (golden file) | no | `golden_id` |

### 4.6 Blueprint hash

PROPOSED[P106]. The Blueprint hash identifies the effective role (AC-BPT-2).

1. Let `B` be the Blueprint resource `{"kind", "name", "spec"}`.
2. Let `C` be the closure of `B`: every resource that `B` references by name directly or through other references, except `Project`, in the order of 4.3. This includes `Policy`, `Shield`, `Check`, `Budget`, `Egress`, `Knowledge`, `Cache`, `Connector`, `Extension`, and the Blueprints named by `delegate[].to` and `links.allow[].to`.
3. Let `P` be `{"class": Project.classes[B.class], "limits": Project.limits, "requires": Project.requires}` (an absent member is omitted).
4. `blueprint_hash = "sha256:" + hex(SHA-256(JCS({"blueprint": B, "closure": C, "project": P})))`.

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-39 | The Blueprint hash shall be computed by the steps above and shall change when any resource in the closure, the named Class, `limits`, or `requires` changes, and only then. | AC-BPT-2, AC-RCH-1 | - | U/C. |

| Tag | Rationale |
| --- | --- |
| P106 | AC-BPT-2 and AC-RCH-1 use a "Blueprint hash" as session identity and as part of the cache key, but no source defines its input. A Blueprint alone would not change when its Policy changes. |

### 4.7 Run Fingerprint hash input

The Fingerprint is a JSON object. Absent items are omitted (no `null`). Its hash is `"sha256:" + hex(SHA-256(JCS(object)))` and does not depend on item order (AC-FPR-4). The key names are PROPOSED[P107]; the items come from `AC-FPR-1`, `AC-FPR-2`, FR-FPR-01, and `brief_hash` (ADR-035).

| Key | Type | Source of the value | Item origin |
| --- | --- | --- | --- |
| `plugness_version` | string | build information | D7 |
| `driver_version` | string | host driver | D7 |
| `host` | object `{name, binary_version}` | host `--version` measurement | D7 |
| `blueprint_hash` | string | Section 4.6 | D7 |
| `snapshot_id` | string | the merged configuration hash | D7 |
| `extension_code_hashes` | map<Name, Sha256> | extension loader | D7 |
| `connector_code_hashes` | map<Name, Sha256> | connector framework | AC-PCN-4 |
| `live_revision_at_start` | integer | LiveStore | D7 |
| `os` | object `{name, arch}` | runtime | AC-FPR-2 |
| `schema_version` | string | `irVersion` and resource `apiVersion` joined as `irVersion` | AC-FPR-2 |
| `resolver_version` | string | build information | AC-FPR-2 |
| `price_table_version` | string | `Budget.spec.pricing.version` | AC-BUD-3 |
| `scanner_version` | string | external scanner | AC-OSH-2 |
| `workcell` | object `{mode, base_commit}` | Workcell | AC-WCL-3 |
| `brief_hash` | string | SHA-256 of the canonical JSON of the Brief template hash and the Brief values (IR-56), computed at start step 4 | ADR-035 |
| `knowledge_index_version` | integer | Knowledge | AC-KIX-1 |
| `launched_by` | enum {plugness, host} | usage mode | Baseline |
| `capability_manifest_version` | string | host manifest | Baseline |
| `measured_levels` | map<component code, Level> | `doctor` measurement | Baseline |
| `frontend` | object `{name, version, binary_sha256}` | IR `frontend` | FR-FPR-01 |
| `golden_id` | string | golden image, when used | FR-GLD-05 |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-40 | The Fingerprint hash shall be the SHA-256 of the RFC 8785 form of the object of the table, with absent items omitted. | AC-FPR-4, FR-FPR-02 | - | C. |
| IR-41 | The Fingerprint shall not contain a wall-clock time, a process ID, or a session ID. | PROPOSED[P107] | - | U. |
| IR-56 | The Fingerprint item `brief_hash` shall be `"sha256:" + hex(SHA-256(JCS({"template_hash": T, "values": V})))`, where `T` is `"sha256:" + hex(SHA-256(JCS({"kind": "Brief", "name": <template name>, "spec": <spec of the template Brief>})))` and `V` is the `values` map of the Brief instance as validated at session start step 1 (the `base_commit` already resolved, RS-BRIEF-12). The core shall compute it at session start step 4, before the Workcell (step 6) and the rendering (step 7); the step order is unchanged. A session that has no Brief instance has no `brief_hash` item. | ADR-035 | PLG-9060 when it cannot be computed. | U: Given two runs with equal template and equal values Then equal `brief_hash`; Given one changed value Then a different `brief_hash`. |

| Tag | Rationale |
| --- | --- |
| P107 | The Fingerprint contents are fixed by the sources; the exact key names and the exclusion of time and IDs (the hash is part of the session identity) are the author's choice. The runtime annex (E) owns record handling. |

---

## 5 Merge Semantics at the IR Level

### 5.1 Who merges

Frontends merge. The merge order is fixed by D8: (1) Plugness defaults, (2) packs in `use:` order, (3) the project entry file, (4) the Blueprint (its packs first), (5) run arguments. Maps merge deeply, scalars override, lists replace unless `$append:` or `$prepend:` is given, and the user-global settings are not part of the merge. The ontology frontend gives the same resulting IR by its own ordering rules (ADR-015). Pack and merge syntax belong to Annexes D1 and D2.

The core does not merge. It receives resolved values and checks them (stage 5'). It shall not truncate, clamp, or rewrite a value to fit a limit.

### 5.2 Requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-42 | The core shall compare each resolved value named in the table of 5.3 with the matching `Project.spec.limits` entry. A value that exceeds the limit shall be an error. The core shall not change the value. | FR-IR-04, AC-RBL-6, X-08 | PLG-5101. | U. |
| IR-43 | The check shall apply to the value after `$append:` and `$prepend:` have been resolved by the frontend, because the IR carries only the result. | Baseline | PLG-5101. | U. |
| IR-44 | The check shall run on every resource of the checked kind, whether or not a Blueprint refers to it. | PROPOSED[P108] | PLG-5101. | U. |
| IR-45 | The error shall name the resource (`kind/name`), the key path of the value, the exceeding value (or the offending elements), the limit and its key path, and the origin of both (from the sidecar data in the IR). | FR-IR-09 pattern; AC-RBL-5, AC-RBL-7 | PLG-5101. | U. |
| IR-46 | The core shall report all limit violations of the IR before it stops. | Baseline | PLG-5101 (several). | U. |
| IR-47 | Where a limit exists for a bound that the resource leaves unset (a Blueprint without `budget` when a budget limit exists), the unset bound shall count as exceeding the limit. | PROPOSED[P109] | PLG-5102. | U. |
| IR-48 | An irreconcilable conflict between two rules (same target, contradictory conditions) is a frontend or semantic error that names the rules, the target, and the conditions. File order shall not resolve it. | FR-IR-09, AC-RBL-5 | PLG-5003 (frontend); PLG-6001 (core). | U. |

| Tag | Rationale |
| --- | --- |
| P108 | A violating Egress or Budget that no Blueprint references today can be referenced tomorrow; checking all resources keeps the limit meaningful for what is in the IR. |
| P109 | An absent bound is the loosest bound. Treating it as compliant would let a lower layer remove a bound by omission. |

### 5.3 What "exceeds" means and which values are checked

| Limit key | Checked value | Relation that shall hold | Kind of comparison | Code |
| --- | --- | --- | --- | --- |
| `limits.tools` | each `Blueprint.tools`; each `Blueprint.delegate[].tools` | the set is a subset of the limit | set: exceeds if any element is not in the limit | PLG-5101 |
| `limits.fence.fs` | each `Blueprint.fence.fs` | value is not more permissive than the limit (`read_only` < `workcell` < `paths`) | ordered enumeration | PLG-5101 |
| `limits.fence.shell` | each `Blueprint.fence.shell` | `on` only if the limit is `on` | on/off | PLG-5101 |
| `limits.net.web` | each `Blueprint.web` | `on` only if the limit is `on` | on/off | PLG-5101 |
| `limits.net.allow` | each element of each `Egress.allow` | covered by an element of the limit (RS-PROJECT-26: equal pattern, or covered by a `*.` pattern) | set coverage | PLG-5101 |
| `limits.net.max_response_bytes` | each `Egress.max_response_bytes` | less than or equal to the limit | upper bound | PLG-5101 |
| `limits.requires.egress` | each `Blueprint.requires.egress`; each `Egress.requires` | at least the limit | lower bound (floor) | PLG-5101 |
| `limits.requires.fence`, `limits.requires.policy` | each `Blueprint.requires.fence`, `.policy` | at least the limit | floor | PLG-5101 |
| `limits.budget.session_usd`, `task_usd`, `domain_usd`, `day_usd` | the same key of each `Budget.limits`, compared as micro-USD integers | less than or equal to the limit; a Budget that lacks the key, and a Blueprint without `budget`, exceed (IR-47) | upper bound | PLG-5101 / PLG-5102 |
| `limits.max_turns` | each `Project.classes{}.max_turns` | less than or equal to the limit | upper bound | PLG-5101 |
| `limits.link_depth` | each `Blueprint.links.max_depth` | less than or equal to the limit | upper bound | PLG-5101 |
| `limits.deny_rules` | none | the rules are always evaluated first (RS-POLICY-29) and cannot be removed; there is no value to compare | - | - |

A `HostPattern` of the form `*.d` is covered by a limit pattern `*.e` when `d` equals `e` or ends with `.` followed by `e`. A plain host is covered by `*.e` when it ends with `.` followed by `e`.

---

## 6 Live Schema Annotations

### 6.1 Annotations

Every property of a `spec` schema carries three JSON Schema annotation keywords (FR-IR-07). There is no separate Live schema. The Live Schema is the subset of properties whose grade is not `immutable`, generated from the same schema (`plugness schema export --live`).

| Keyword | Values | Meaning |
| --- | --- | --- |
| `x-plugness-mutability` | `immutable`, `tighten`, `free`, `approval` | Change grade. `immutable`: no Live change. `tighten`: a Live change may only move toward the stricter side of the start value. `free`: any valid Live value. `approval`: like `tighten`, except that a move beyond the start value is allowed when it carries a valid approval record (RS-LIVE-11). |
| `x-plugness-apply` | `P1`, `P2`, `P3`, `P4` | Apply point. |
| `x-plugness-merge` | `intersect`, `min`, `max`, `stricter`, `union` | Combination of start value and Live value. `union` (ADR-034): the combination of the start list and the Live list is their union. It is allowed only for pattern lists to which a lower layer can add elements that deny or flag (Input Shield patterns, Output Shield rules), because adding an element can only tighten. |

Example (non-normative):

```json
"max_turns": {
  "type": "integer", "minimum": 1, "maximum": 10000,
  "x-plugness-mutability": "tighten", "x-plugness-apply": "P2", "x-plugness-merge": "min"
}
```

### 6.2 Rules

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-LIVE-01 | The schema generator shall write all three keywords on every leaf property (scalar, array, or map) of every `spec`. | FR-IR-07 | CI failure (RS-ENV-14). | I. |
| RS-LIVE-02 | A property without `x-plugness-mutability` shall be treated as `immutable`. `live.set` shall refuse to change it. | FR-IR-07, AC-LIV-3 | refusal with the key path and the reason `immutable_field`. | U. |
| RS-LIVE-03 | Annotations shall not be inherited. An object or array node has its own annotation if the node as a whole is addressed by a Live change; its children need their own. | FR-IR-07; PROPOSED[P110] | - | U. |
| RS-LIVE-04 | The allowed combinations shall be: `immutable` with `x-plugness-apply: P4` and no merge; `tighten` with `P1`, `P2` or `P3` and one merge value (`intersect`, `min`, `max`, `stricter`, or `union`); `free` with `P1`, `P2` or `P3` and no merge; `approval` with `P2` and, when the field has a tightening direction, a merge value that names it. A schema with another combination shall fail generation. | PROPOSED[P110] | CI failure. | U. |
| RS-LIVE-05 | For a `tighten` field the effective value shall be `tighten(start, override)` by the merge value: `intersect` for sets, `min` for upper bounds, `max` for lower bounds, `stricter` for decisions, ordered enumerations, booleans, and rule lists (both lists are evaluated), `union` for pattern lists (the effective list is the start list plus the Live list, ADR-034). `override` is the session value if present, else the Domain value. | AC-LIV-5 | - | P/C. |
| RS-LIVE-06 | For a `free` field the effective value shall be `override`. For an `approval` field the effective value shall be `override` if it is in the tightening direction of the merge value, or if an approval record exists for the change; else the start value. | Baseline | `approval_required` refusal. | U/E. |
| RS-LIVE-07 | `live.set` shall refuse a value that relaxes a `tighten` field beyond the start value and shall return the reason; a value inside the start range (a revert) shall be accepted. | AC-LIV-8 | refusal with reason. | U. |
| RS-LIVE-08 | The strictness orders of ordered enumerations shall be: `Shield.on_flag`: `mark` < `ask` < `deny`; `web`: `on` < `off`; a larger position is stricter. | AC-WEB-3, FR-DEC-04 | - | U. |
| RS-LIVE-09 | A Live key shall be written `<Kind>/<name>:<keyPath>` (for example `Egress/web-allow:spec.allow`) at Domain or session scope; the session value takes precedence over the Domain value. The only keys without this form are the reserved Agent Control keys `control.stop`, `control.pause`, `control.steer`, and `control.class`. The same form is used by `live set`, `live get`, `live history`, the Live file `values` map, the Trail record `config_change`, and the optional prefix of `--set`. | AC-LIV-1; key syntax PROPOSED[P111]; ADR-083 | refusal for an unknown key. | U. |
| RS-LIVE-10 | The apply point of a Live change shall be the `x-plugness-apply` value of the property, except that a change that relaxes a `tighten` field takes effect at the next session (P4). On Codex, the apply point P1 of a field decided by a Codex built-in tool is P2 [UNVERIFIED:G0-05]. | AC-POL-7 | - | E. |
| RS-LIVE-11 | A Live change that relaxes a field beyond its start value shall be rejected, except an increase of an `approval`-grade field that carries a valid approval record (ADR-036). The rejection of a relaxation of a `tighten` field uses `LIVE_RELAXATION_REJECTED` (PLG-9045); an `approval` change without a valid approval ID uses `LIVE_APPROVAL_REQUIRED` (PLG-9046). A change that stays inside the start range is accepted. | AC-LIV-8; ADR-036 | PLG-9045, PLG-9046. | U: Given a `tighten` field at start value 10 When a Live value 20 is set Then PLG-9045; Given an `approval` field and a valid approval record When the increase is set Then it is accepted. |

| Tag | Rationale |
| --- | --- |
| P110 | FR-IR-07 says "a field without annotations shall be immutable"; strict reading means no inheritance. The valid combinations follow the original design text and 7.2: P4 is the apply point of `immutable`; `approval` is applied at P2 in the sources. |
| P111 | The sources use `plugness live set <key> <value>` without a key syntax. The CLI syntax belongs to Annex C. |

### 6.3 Live-changeable fields

All other fields of Section 3 are `immutable` (P4). Live changes to the fields below are validated against the schema and rules above. The IDs refer to the field tables.

| Path (relative to the resource) | Kind | Grade | Apply | Merge | ID |
| --- | --- | --- | --- | --- | --- |
| `spec.classes{}.model` | Project | approval | P2 | replace | RS-PROJECT-09 |
| `spec.classes{}.effort` | Project | approval | P2 | replace | RS-PROJECT-10 |
| `spec.classes{}.max_turns` | Project | tighten | P2 | min | RS-PROJECT-11 |
| `spec.approvals.timeout` | Project | free | P1 | replace | RS-PROJECT-38 |
| `spec.approvals.grant_ttl` | Project | free | P1 | replace | RS-PROJECT-54 |
| `spec.class` | Blueprint | approval | P2 | replace | RS-BLUEPRINT-05 |
| `spec.web` | Blueprint | tighten | P1 | stricter | RS-BLUEPRINT-17 |
| `spec.delegate` | Blueprint | tighten | P1 | intersect | RS-BLUEPRINT-18 |
| `spec.delegate[].tools` | Blueprint | tighten | P1 | intersect | RS-BLUEPRINT-20 |
| `spec.links.allow` | Blueprint | tighten | P1 | intersect | RS-BLUEPRINT-23 |
| `spec.links.max_depth` | Blueprint | tighten | P1 | min | RS-BLUEPRINT-25 |
| `spec.rules` | Policy | tighten | P1 | stricter | RS-POLICY-01 |
| `spec.on_flag` | Shield | tighten | P1 | stricter | RS-SHIELD-01 |
| `spec.input.patterns` | Shield | tighten | P1 | union | RS-SHIELD-03 |
| `spec.input.max_bytes` | Shield | tighten | P1 | min | RS-SHIELD-08 |
| `spec.input.allowed_mime` | Shield | tighten | P1 | intersect | RS-SHIELD-09 |
| `spec.input.classifier.flag_threshold` | Shield | tighten | P1 | min | RS-SHIELD-11 |
| `spec.input.classifier.block_threshold` | Shield | tighten | P1 | min | RS-SHIELD-12 |
| `spec.output.pii.patterns` | Shield | tighten | P1 | union | RS-SHIELD-14 |
| `spec.output.allowed_paths` | Shield | tighten | P1 | intersect | RS-SHIELD-19 |
| `spec.no_progress.same_call` | Check | tighten | P1 | min | RS-CHECK-09 |
| `spec.no_progress.idle_turns` | Check | tighten | P1 | min | RS-CHECK-10 |
| `spec.retries` | Check | tighten | P1 | min | RS-CHECK-11 |
| `spec.tools[].returns` | Connector | tighten | P1 | intersect | RS-CONNECTOR-08 |
| `spec.tools[].max_bytes` | Connector | tighten | P1 | min | RS-CONNECTOR-09 |
| `spec.tools[].max_rows` | Connector | tighten | P1 | min | RS-CONNECTOR-17 |
| `spec.allow` | Egress | tighten | P1 | intersect | RS-EGRESS-01 |
| `spec.allow_ip` | Egress | tighten | P1 | intersect | RS-EGRESS-02 |
| `spec.ports` | Egress | tighten | P1 | intersect | RS-EGRESS-03 |
| `spec.max_response_bytes` | Egress | tighten | P1 | min | RS-EGRESS-04 |
| `spec.max_request_bytes` | Egress | tighten | P1 | min | RS-EGRESS-05 |
| `spec.intent.*` (all fields of `intent`) | Routes | free | P3 | replace | RS-ROUTES-01..11 |
| `spec.hub.*` (all fields of `hub`) | Routes | free | P3 | replace | RS-ROUTES-12..20 |
| `spec.limits.session_usd`, `task_usd`, `domain_usd`, `day_usd` | Budget | approval | P2 | min | RS-BUDGET-01..05 |
| `spec.dispatch.max_concurrent` | Operations | free | P3 | replace | RS-OPERATIONS-02 |
| `spec.scale.*` (all fields of `scale`) | Operations | free | P3 | replace | RS-OPERATIONS-09..17 |
| `spec.ttl` | Cache | free | P3 | replace | RS-CACHE-02 |
| `spec.alarms[].threshold` | Watch | free | P3 | replace | RS-WATCH-10 |

Non-spec Live items (not Live Schema fields): Agent Control commands `stop` (P1), `pause` (P2), `resume`, `steer` (P2), `change-class` (P2) (AC-CTL-3..6); rotation of secret values in the SecretStore (free, P1; AC-CRB-4); Handle-to-session mapping (Ledger data, AC-HDL-3).

---
## 7 Semantic Check, Capability Check, Pinning, and Error Catalog

### 7.1 Diagnostics

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-49 | A diagnostic shall have the members `code` (`PLG-nnnn`), `severity` (`error`, `warning`, `info`), `message`, `hint` (optional), `resource` (optional object `{kind, name}` of the resource concerned), `keyPath` (optional key path of the value concerned, Section 1.5), `origin` (optional `Origin` object of that value, Section 1.4), `file`, `line`, `column` (optional), `subject` (ontology, optional), and `frontend` (name). When a diagnostic concerns a value of a resource, the core and the frontends shall set `resource` and `keyPath`, and shall set `origin` when the origin map has an entry for the value (ADR-040). The text form is `<file>:<line>:<col>  <severity>  <code>`, the message, `hint: <text>`, `more: plugness explain <code>`. The severity `info` is PROPOSED[P112]. | EI-4, Appendix C; ADR-040 | - | U: Given a limit violation (PLG-5101) Then the diagnostic carries `resource`, `keyPath`, and `origin`. |
| IR-50 | A message and a hint shall not contain a secret value or a value that the secret scan flagged. | NFR-SEC-04, AC-CRB-5 | - | P. |
| IR-51 | The same code shall mean the same condition in every frontend. A frontend shall use the codes of Section 7.6 for its surface checks. | NFR-DC-05 | - | C: `expected.diagnostics.json` has equal codes for both frontends. |
| IR-52 | Every code of Section 7.6 shall have an `explain` text with cause, fix, and example. | Baseline | - | I. |
| IR-53 | A stage that produces an error shall stop the pipeline after it has reported all errors of that stage. A warning shall not stop the pipeline. | Baseline | - | U. |

| Tag | Rationale |
| --- | --- |
| P112 | `plan` has to print proposals (AC-POL-6) that are neither errors nor warnings. |

### 7.2 Semantic checks (stage 6)

The core runs these checks on the normalized IR, independent of the frontend. PLG-6001 to PLG-6010 come from the original design text and FR-IR-08. Conditions are made precise here. PLG-6011 to PLG-6025 are PROPOSED[P113].

Definitions used in the conditions:

- `WRITE_TOOLS`, `SHELL_TOOLS`: the sets in the parameter catalog (Section 8).
- *Evaluation list* of a Blueprint: `Project.limits.deny_rules`, then the rules of each `Policy` in `Blueprint.policy` order.
- *Positive position*: a condition node that is not inside a `not`.

| ID | Code | Severity | Condition | Message template | Fix hint | Src | Verification |
| --- | --- | --- | --- | --- | --- | --- | --- |
| CHK-6001 | PLG-6001 | error | A Blueprint has `fence.fs = read_only` and its `tools` contain at least one element of `WRITE_TOOLS`. (The write-required effect is the availability of a write-class tool; ISS-B-10.) | `Blueprint "{blueprint}" has fence.fs read_only but lists write tool "{tool}"` | `remove "{tool}" from tools, or set fence.fs to workcell` | FR-IR-08 | U: Given fs read_only and tools [Read, Write] Then one error naming Write. |
| CHK-6002 | PLG-6002 | error | A string at `Blueprint.tools[]`, `Blueprint.delegate[].tools[]`, `Project.limits.tools[]`, or `Policy.rules[].tool` contains one of the characters `*`, `?`, `[`, `]`, `{`, `}`. | `tools entry "{value}" at {keyPath} contains wildcard "{char}"` | `list each tool by its exact name` | AC-TPT-1, FR-IR-08 | U. |
| CHK-6003 | PLG-6003 | warning | In an evaluation list, a rule `Rj` has an earlier rule `Ri` with the same `tool` whose condition covers the condition of `Rj` (Section 7.3). `Rj` is never evaluated. | `rule "{policyJ}/{ruleJ}" is shadowed by "{policyI}/{ruleI}" and is never evaluated` | `move rule "{ruleJ}" before "{ruleI}" or remove it` | Baseline | U: the rule pairs of 7.3. |
| CHK-6004 | PLG-6004 | warning | A rule has `decide: allow`, its tool is in `SHELL_TOOLS`, and either `match` is absent or `match` has, in a positive position, an `argv` condition whose elements are all `"*"` or `"**"`. | `allow rule "{policy}/{rule}" accepts any command of tool "{tool}"` | `name the commands in argv, for example ["git", "status", "**"]` | FR-IR-08 | U. |
| CHK-6005 | PLG-6005 | error | A string leaf of a `spec` (except the exempt fields below) matches a known secret form or, for the free-form fields below, has high entropy. Known forms: `AKIA[0-9A-Z]{16}`; `gh[pousr]_[A-Za-z0-9]{36,}`; `sk-[A-Za-z0-9_-]{20,}`; `xox[abprs]-[A-Za-z0-9-]{10,}`; a line `-----BEGIN` ... `PRIVATE KEY-----`; three base64url groups joined by `.` where the first starts with `eyJ`; a URL with a user name and password (`scheme://user:password@host`). High entropy: the whole value has 20 to 256 characters, no white space, at least three of the four classes (lower, upper, digit, symbol), and at least 4000 millibits of Shannon entropy per character computed in fixed-point integer arithmetic [PD-B13]. The high-entropy test applies only to values in `options`, `env`, `headers`, `params`, `values`. Exempt: values of type `SecretRef`, `Sha256`, `Regex`, `Glob`, `FileUri`, `Url` without user information, `ProjectPath`, and the free-text fields `instructions`, `template`, `reason`, `description` (known forms still apply to those). | `value at {keyPath} looks like a plaintext secret ({reason}); the value is not shown` | `store the value in the secret store and write secret://<name>` | FR-IR-08; forms PROPOSED[P113] | U/P: corpus of positive and negative strings. |
| CHK-6006 | PLG-6006 | error | The directed graph with one node per Blueprint and one edge `A -> B` per `A.links.allow[].to = B` has a cycle (a self-loop is a cycle). One error per strongly connected component. | `link cycle: {a} -> {b} -> ... -> {a}` | `remove one link of the cycle` | AC-LNK-5, FR-LNK-02 | U: A->B->A; A->A. |
| CHK-6007 | PLG-6007 | error | A connector tool accepts a free SQL, URL, command, or path argument: **sql**: (a) an input property is named `sql`, `query`, `statement`, or `raw_query` (case-insensitive); (b) the query text outside quoted literals contains `{{`, `}}`, `${`, `%s`, `%(`, or `?`; (c) after removing `:name` placeholders and white space the query is empty; (d) a `:name` placeholder directly follows `FROM`, `JOIN`, `INTO`, `UPDATE`, or `TABLE`; (e) a `;` outside quoted literals is followed by more text. **http**: an input property named `url`, `uri`, `endpoint`, `host`, or `base_url` (case-insensitive) is the target of a placeholder in `path`, `params`, `headers`, or `body`. **command**: `argv[0]` contains a placeholder. **file**: the first segment of `path` is a placeholder. | `connector tool "{connector}.{tool}" accepts a free {sql\|url\|command\|path} argument ({reason})` | `use a fixed statement with :name parameters` (sql); `fix the destination in base_url and bind only values` (http); `write the program name literally in argv[0]` (command); `start path with a fixed directory name` (file) | AC-PCN-2, FR-PCN-01, FR-IR-08; condition list PROPOSED[P113] | U/P: one positive and one negative case per letter. |
| CHK-6008 | PLG-6008 | error | For a key `k` in `egress`, `fence`, `policy`: `Blueprint.requires.k` and `Project.requires.k` both exist and the Blueprint level is lower. | `Blueprint "{blueprint}" requires {k} {blueprintLevel}, below the Project value {projectLevel}` | `remove requires.{k} from the Blueprint or raise it to {projectLevel}` | FR-IR-08 | U. |
| CHK-6009 | PLG-6009 | warning | A resource of kind `Policy`, `Shield`, `Check`, `Budget`, `Egress`, `Knowledge`, `Cache`, `Connector`, or `Extension` is referenced by no resource. References are: `Blueprint.{policy, shield, check, budget, egress, knowledge, cache}`, the connector part of `Blueprint.tools[]` and the keys of `Blueprint.secrets`, `Policy.extensions`, `Check.extensions`, `Project.backends{}.extension`, `Connector.server.extension`. Blueprints, Briefs, `Routes`, `Operations`, `Watch`, and `Project` are never reported. | `{kind} "{name}" is defined but never referenced` | `remove the resource or reference it from a Blueprint` | Baseline | U. |
| CHK-6010 | PLG-6010 | error | A Blueprint has `web = on`, or has `fence.net = egress`, and has no `egress` reference. (The `fence.net` case is PROPOSED[P113].) | `Blueprint "{blueprint}" has {web on\|fence.net egress} but no egress reference` | `add egress: <name> or set web off` | AC-WEB-4, FR-IR-08 | U. |
| CHK-6011 | PLG-6011 | error | Two Domains have paths `p` and `q` where `p` equals `q` or is an ancestor of `q` (`.` is an ancestor of every path). | `domains "{a}" and "{b}" overlap at "{path}"` | `make the Domain paths disjoint` | PROPOSED[P113]; AC-DOM-2 | U. |
| CHK-6012 | PLG-6012 | error | A Blueprint has `fence.shell = off` and its `tools` contain an element of `SHELL_TOOLS`. | `Blueprint "{blueprint}" lists shell tool "{tool}" but fence.shell is off` | `set fence.shell on or remove the tool` | PROPOSED[P113] | U. |
| CHK-6013 | PLG-6013 | warning | A rule has an `argv` condition on a tool outside `SHELL_TOOLS` and outside the connector tools, or a `path` or `url` condition on a tool for which no extractor is known (built-in default table at stage 6, host manifest at `plan`). | `rule "{policy}/{rule}" uses {matcher} on tool "{tool}", which has no {matcher} input; the condition never matches` | `use arg with a JSON pointer, or match another tool` | RS-POLICY-27; PROPOSED[P113] | U. |
| CHK-6014 | PLG-6014 | warning | A connector tool with `write: true` lacks `idempotency` or lacks `status`. | `write tool "{connector}.{tool}" has no {idempotency\|status} declaration` | `declare idempotency.key and status, or start the tool with an ask rule in Policy` | Baseline | U. |
| CHK-6015 | PLG-6015 | error | Two Blueprints have the same `handle`, or the domain part of a `handle` is not an element of the Blueprint's `domains`. | `handle "{handle}" {is used by "{other}"\|names domain "{domain}" outside the Blueprint domains}` | `give each Blueprint a unique handle in one of its domains` | AC-HDL-4; PROPOSED[P113] | U. |
| CHK-6016 | PLG-6016 | error | A Blueprint with `budget` has a class whose `model` is not a key of `pricing.models` of that Budget. | `Budget "{budget}" has no price for model "{model}" of class "{class}"` | `add the model to pricing.models` | AC-BUD-1; PROPOSED[P113] | U. |
| CHK-6017 | PLG-6017 | error | A template Brief uses a variable that is not in `required` or `optional`, or an instance Brief has a value for such a variable. | `variable "{name}" is used in Brief "{brief}" but not declared` | `add "{name}" to required or optional` | AC-BRF-2; PROPOSED[P113] | U. |
| CHK-6018 | PLG-6018 | error | An `Egress.allow` element is an IPv4 literal (dotted, or a single decimal, octal, or hexadecimal integer form) or an IPv6 literal (compressed or full, with or without brackets, with or without a zone ID, including IPv4-mapped forms and a bracketed form with a port). The check is made on the text of the element before the `HostPattern` type check, so that PLG-6018 is reported and PLG-3107 is not. | `egress allow entry "{value}" is an IP address` | `put IP addresses in allow_ip` | AC-EGR-6; PROPOSED[P113] | U. |
| CHK-6019 | PLG-6019 | error | After defaults, `dispatch.lease` is less than three times `dispatch.heartbeat`. | `lease {lease} is shorter than 3 x heartbeat {heartbeat}` | `raise lease or lower heartbeat` | RS-OPERATIONS-19; PROPOSED[P113] | U. |
| CHK-6020 | PLG-6020 | error | A Blueprint with `cache` is not read-only (RS-BLUEPRINT-39). | `Blueprint "{blueprint}" uses cache "{cache}" but is not read-only` | `use a read-only fence and no write tool, or remove cache` | AC-RCH-2; PROPOSED[P113] | U. |
| CHK-6021 | PLG-6021 | warning | An `Extension` has no `code_sha256`. | `extension "{name}" has no code_sha256; its code is not pinned` | `add code_sha256 with the hash of the extension directory (Annex C Section 8.3)` | NFR-SEC-08; PROPOSED[P113] | U. |
| CHK-6022 | PLG-6022 | error | More than one `Operations` resource, or more than one `Watch` resource. | `more than one {Operations\|Watch} resource: {names}` | `keep one resource` | RS-ENV-11; PROPOSED[P113] | U. |
| CHK-6023 | PLG-6023 | error | A `delegate[].tools` set is not a subset of the `tools` of the Blueprint named by `to`. | `delegate "{to}" in Blueprint "{blueprint}" grants "{tool}", which "{to}" does not list` | `remove "{tool}" or add it to "{to}"` | AC-DSP-1; PROPOSED[P113] | U. |
| CHK-6024 | PLG-6024 | error | A `Knowledge` has `search.mode` `vector` or `hybrid` and `Project.backends.index.extension` is absent. | `Knowledge "{name}" needs an index adapter for mode {mode}` | `declare backends.index.extension or use mode keyword` | AC-KIX-5; PROPOSED[P113] | U. |
| CHK-6025 | PLG-6025 | error | A `Shield` has `input.classifier` and `Project.backends.classifier.extension` is absent. | `Shield "{name}" has a classifier but no classifier backend is declared` | `declare backends.classifier.extension or remove classifier` | AC-ISH-3; PROPOSED[P113] | U. |

| Tag | Rationale |
| --- | --- |
| P113 | The sources give one sentence per check for PLG-6001 to PLG-6010 and tell that `validate` warns about other defects. The conditions make the checks testable (writing rule 2 of the conventions) and the added checks cover defects that the field constraints of Section 3 cannot express in a schema. |

### 7.3 Decision procedure for CHK-6003

The check is sound (it reports only rules that are truly unreachable) and incomplete. `covers(A, B)` is true when every call that satisfies condition `B` satisfies condition `A` (an absent condition satisfies every call). It is true by these rules only:

1. `A` is absent.
2. `A` and `B` are equal after normalization.
3. Both are `argv`. Let `A = [a1..an]`, `B = [b1..bm]`. If `an` is `**`: `n - 1 <= m` and, for `i < n`, `a_i` covers `b_i` (when `B` ends with `**` before position `n` the rule is false). If `A` has no `**`: `n = m`, `B` has no `**`, and `a_i` covers `b_i` for all `i`. A token `a` covers `b` if `a` is `*` and `b` is a literal, `*`, or `any`; or `a` is a literal and `b` is the same literal or `{any: [that literal]}`; or `a` is `{any: L}` and `b` is a literal in `L` or `{any: M}` with `M` a subset of `L`.
4. `A` is `any` and one element covers `B`.
5. `B` is `all` and `A` covers one element of `B`.
6. Both are `path` with `within`, and `A.within` equals `B.within`, or `B.within` is a `./` path below `A.within` when `A.within` is a `./` path.
7. `A` is `not` of `X` and `B` is `not` of `Y` and `Y` covers `X`.

### 7.4 Capability check (stage 7) and `plan`

Stage 7 runs on `plan` (and on session start, which computes the same plan). It needs a host; it is not part of `validate`.

| Input | Content | Src |
| --- | --- | --- |
| Snapshot | The normalized IR resources, snapshot ID. | Baseline |
| Host selector | Host name (`claude` or `codex`, ADR-038) and the Blueprint (`--blueprint`) or all Blueprints. | Baseline |
| Capability manifest | Bundled data `hosts/<host>.yaml`: manifest version, host version range, hook timeout, per component code the maximum achievable `Level` and the mechanism name, tool list, tool input extractors for `argv`, `path`, `url`, instruction size limit. The manifest content is host data [UNVERIFIED:G0-01..G0-08]; Annex C owns its schema. | FR-HST-08; field list PROPOSED[P114] |
| Measured levels (optional) | Result of `doctor` / `doctor --probe` per component. | Baseline |
| Host binary version (optional) | Output of the host `--version`. | Baseline |

| Output | Content |
| --- | --- |
| Plan | The structure of Section 7.4.2. |
| Diagnostics | Codes PLG-6xxx (re-run with the manifest extractors) and PLG-7xxx. |

#### 7.4.1 Requirements

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| CHK-7001 | The required level of a component shall be: EGR = the maximum of `Project.requires.egress`, `Blueprint.requires.egress`, and `Egress.requires` of the Blueprint's `egress`; FNC = the maximum of `Project.requires.fence` and `Blueprint.requires.fence`; POL = the maximum of `Project.requires.policy` and `Blueprint.requires.policy`; any other component has no required level (`-`). If `Required` is above `Achievable` of the manifest, the core shall report PLG-7001 as an error and the session shall not start. | D11, AC-EGR-3, AC-FNC-3; component set PROPOSED[P115] | PLG-7001. | U/E. |
| CHK-7002 | If a measured level exists and is below the required level, the core shall report PLG-7002 as an error. A session start shall be refused. | AC-EGR-3, D11 | PLG-7002 / PLG-9008. | M/E. |
| CHK-7003 | If `Required` or `Achievable` differs from the measured level, the plan shall carry PLG-7003 as a warning. | Baseline | - | U. |
| CHK-7004 | If the host version is outside the manifest version range, the plan shall report PLG-7004 as a warning; it shall be an error if it is outside `Project.requires.hosts` for that host. | Baseline | PLG-7004. | U. |
| CHK-7005 | If no manifest exists for the host, the plan shall report PLG-7005 as an error. | FR-HST-08 | PLG-7005. | U. |
| CHK-7006 | If `Project.hooks.timeout` is above the hook timeout of the manifest, the plan shall report PLG-7006 as an error. | RS-PROJECT-51 | PLG-7006. | U. |
| CHK-7007 | If a Blueprint tool (not a connector tool) is absent from the tool list of the manifest, the plan shall report PLG-7007 as an error. | AC-TPT-2; PROPOSED[P115] | PLG-7007. | U. |
| CHK-7008 | If the host is `codex` and a Policy rule has an `argv`, `path` or `url` condition on a Codex built-in tool, the plan shall carry PLG-7008 as an `info` proposal to turn off the shell tool and provide the action as a Private Connector. | AC-POL-6 | - | U. |
| CHK-7009 | If the generated instruction block would exceed 75 % of the instruction size limit of the manifest, the plan shall report PLG-7009 as a warning. | Baseline [UNVERIFIED:G0-06] | - | U. |
| CHK-7010 | A control for which no mechanism passes its probe shall be reported as PLG-7010 (error, "failing"); a Blueprint that requires it shall not run. | B.4, FR-HST-10 | PLG-7010. | M/E. |
| CHK-7011 | `plan` shall have no side effect; it shall write no file. | Baseline | - | E. |

| Tag | Rationale |
| --- | --- |
| P114 | The original design text says the manifest holds host name, version range, and enforcement ceiling per feature; the other fields are what stage 7 and the checks above consume. |
| P115 | The original design text shows required levels for Action Policy, Tool Fence, Egress Proxy only. These three have a field in the IR (RS-PROJECT-15..17). |

#### 7.4.2 Plan structure

The text form is the table and result line described in CHK-7012. The `--json` form has these members.

| Member | Type | Description |
| --- | --- | --- |
| `snapshot_id` | string | `sha256:<hex>`. |
| `ir_version` | string | The `irVersion`. |
| `resolver_version` | string | The core version that built the snapshot. |
| `host` | object `{name, version, version_range, manifest_version}` | Host name, measured host version (absent when unknown), the supported version range of the manifest, manifest version. |
| `blueprint` | string | The Blueprint name, or absent for all. |
| `components` | list of object | One per component with a requirement or a mechanism. Members: `component` (code), `required` (Level or absent), `achievable` (Level), `measured` (Level or absent), `mechanism` (string such as `hook:PreToolUse`), `status` (`ok`, `below_required`, `no_mechanism`), `note` (string or absent). Sorted by component code. |
| `files` | list of object | The files `apply` would write. Members: `path`, `action` (`create`, `update`, `unchanged`), `managed` (`file`, `block`, `entries`), `summary` (string), `sha256` (hash of the content after apply). Sorted by `path`. |
| `plugness_tools` | list of string | The names of the Plugness MCP tools that the session is granted and that the build adds to the effective tool list (Annex C IF-MCP-04); sorted by name. |
| `suggestions` | list of object `{kind, rules, tools, text}` | Proposals that change the configuration, for example `kind: shell_to_connector` with the affected rule IDs in `rules` and the connector tool names in `tools` (Annex A1 DR-POL-06). Sorted by `kind`, then `text`. |
| `proposals` | list of diagnostic | `info` diagnostics (PLG-7008). |
| `diagnostics` | list of diagnostic | All errors and warnings. |
| `result` | object `{status, errors, warnings}` | `status` is `ok` when `errors = 0`, else `error`. |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| CHK-7012 | The plan shall have the structure above. The text form shall show the table `Component / Required / Achievable / Mode`, the files to write, and the result line. | FR-HST-01 | - | C. |
| CHK-7013 | `plan` shall not count a control as available if it relies only on the model following instructions. | FR-HST-05 | PLG-7010. | E. |

### 7.5 Pinning (stage 8)

Inputs: the IR that passed stages 3', 5', 6. Outputs: normalized canonical form, snapshot ID, indexes, snapshot file, origin sidecar, active snapshot reference.

| Step | Operation | Failure code |
| --- | --- | --- |
| 1 | Normalize (Section 4.2). | PLG-3110, PLG-8001 |
| 2 | Compute the canonical `resources` and the snapshot ID (Section 4.4). | PLG-8001 |
| 3 | Build the indexes (keys: role, rule, phase, target pattern; per snapshot; held in memory and rebuilt from the snapshot file when the process starts). | PLG-8003 |
| 4 | Write `.plugness/state/snapshots/<hex>.json` (write temporary file, flush, rename). An existing file with the same name and identical content is kept. | PLG-8003 |
| 5 | Write the origin sidecar (IR-20, IR-21, IR-22). | PLG-8004 |
| 6 | Replace the active snapshot reference in one atomic step (IR-36). | PLG-8005 |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| CHK-8001 | The core shall perform the six steps in order and shall leave the previous active snapshot in place if any step fails. | FR-IR-06 | PLG-8003, 8004, 8005. | F. |
| CHK-8002 | The core shall refuse to run a frontend whose binary hash differs from `frontends.lock`. | FR-FEP-06 | PLG-8102. | U. |
| CHK-8003 | The core shall reject a frontend whose protocol version or IR version range does not match. | FR-FEP-02 | PLG-8103. | U. |

### 7.6 Error code catalog

Format of a message: the template is English; `{name}` is a value; a message never contains a secret value (IR-50). The owner column is the component that produces the code (`F` frontend, `C` core). A code marked PROPOSED is the author's addition; the others are named in the sources: `PLG-3104`, `PLG-6001` to `PLG-6010`, `PLG-8101`, `PLG-9001`, and the ranges of Appendix C.

#### 7.6.1 PLG-1xxx Load

| Code | Owner | Severity | Message template | Hint | Src |
| --- | --- | --- | --- | --- | --- |
| PLG-1001 | F | error | `no entry file found from {directory} upward` | `run plugness init, or pass --frontend and the project root` | Baseline; PROPOSED |
| PLG-1002 | F | error | `reference "{ref}" resolves to "{resolved}", outside the project root` | `keep references below the project root` | FR-YML-04 |
| PLG-1003 | F | error | `reference cycle: {chain}` | `remove one reference of the cycle` | Baseline |
| PLG-1004 | F | error | `cannot read "{path}": {reason}` | `check the file and its permissions` | PROPOSED |
| PLG-1005 | F | error | `file "{path}" is {size} bytes; the limit is {limit}` | `split the file` | FR-YML-01; PROPOSED |
| PLG-1006 | F | error | `link or junction "{path}" leads outside the project root` | `replace the link by a real directory` | FR-YML-04 |
| PLG-1007 | F | error | `path "{path}" is not allowed ({reason})` | `use a path without reserved names, ".." or backslashes` | AC-WCL-6; PROPOSED |
| PLG-1101 | F | error | `pack reference "{ref}" has no version` | `write plugness:pack/{name}@<integer>` | Baseline |
| PLG-1102 | F | error | `unknown pack "{name}"` | `run plugness pack list` | Baseline; PROPOSED |
| PLG-1103 | F | error | `pack "{name}" has no version {version}; available: {list}` | `use an available version` | PROPOSED |
| PLG-1201 | F | warning | `content of pack {name}@{version} differs from packs.lock` | `review the pack change, then run plugness pack lock` | Baseline; ADR-040 |
| PLG-1301 | F | error | `include path "{path}" matches no file` | `fix spec.include` | Baseline; PROPOSED |
| PLG-1401 | F | error | `remote import "{iri}" is not allowed` | `import through the local catalog` | FR-ONT-02 |
| PLG-1402 | F | error | `import "{iri}" is not in the local catalog` | `add it to the catalog` | FR-ONT-02; PROPOSED |

#### 7.6.2 PLG-2xxx Parse

| Code | Owner | Severity | Message template | Hint | Src |
| --- | --- | --- | --- | --- | --- |
| PLG-2001 | F | error | `duplicate key "{key}" (first defined at line {line})` | `remove one of the keys` | FR-YML-01 |
| PLG-2002 | F | error | `YAML alias "{name}" is not allowed` | `use use: to reuse content` | X-07 |
| PLG-2003 | F | error | `YAML tag "{tag}" is not allowed` | `remove the tag` | X-07 |
| PLG-2004 | F | error | `YAML merge key "<<" is not allowed` | `use use: to reuse content` | X-07 |
| PLG-2005 | F | error | `syntax error: {detail}` | - | PROPOSED |
| PLG-2006 | F | error | `{limitName} {value} exceeds the limit {limit}` | `reduce the file size, depth, or node count` | FR-YML-01 |
| PLG-2007 | F | error | `invalid UTF-8 at byte {offset}` | `save the file as UTF-8` | PROPOSED |
| PLG-2008 | F | error | `document {n} of "{path}" is not a mapping` | `start each document with apiVersion` | FR-YML-05; PROPOSED |
| PLG-2101 | F | error | `Turtle syntax error: {detail}` | - | FR-ONT-01; PROPOSED |

#### 7.6.3 PLG-3xxx Schema and shape

| Code | Owner | Severity | Message template | Hint | Src |
| --- | --- | --- | --- | --- | --- |
| PLG-3001 | C | error | `irVersion "{value}" is not supported; supported: {range}` | `compile with a matching frontend` | FR-IR-13 |
| PLG-3002 | C | error | `IR document has unknown or missing top-level member "{member}"` | - | IR-07; PROPOSED |
| PLG-3003 | C | error | `IR exceeds the limit {limitName} ({value} > {limit})` | - | IR-12; PROPOSED |
| PLG-3004 | C | error | `number at {keyPath} is not an integer in the safe range` | `write an integer, or a decimal string for money` | IR-09; PROPOSED |
| PLG-3005 | C | error | `null at {keyPath} is not allowed` | `omit the member` | IR-08; PROPOSED |
| PLG-3101 | F, C | error | `envelope member "{member}" is missing or invalid` | `write apiVersion, kind, metadata.name, spec` | Baseline |
| PLG-3102 | F | error | `apiVersion "{value}" is not supported` | `run plugness migrate` | Baseline |
| PLG-3103 | F, C | error | `unknown kind "{kind}"` | `use one of: {kinds}` | Baseline |
| PLG-3104 | F, C | error | `unknown key "{key}" in {Kind}.spec` | `did you mean "{suggestion}"?` | Baseline |
| PLG-3105 | F, C | error | `required key "{key}" is missing in {Kind}.spec` | `add "{key}"` | Baseline |
| PLG-3106 | F, C | error | `{keyPath} must be of type {expected}, found {actual}` | - | Baseline |
| PLG-3107 | F, C | error | `{keyPath}: value "{value}" violates {constraint}` | `{constraintHint}` | Baseline |
| PLG-3108 | F, C | error | `name "{name}" is invalid; use lower-case letters, digits, and hyphens, at most 64` | - | FR-IR-03 |
| PLG-3109 | F, C | error | `{Kind} "{name}" is defined twice` | `rename one` | FR-IR-03 |
| PLG-3110 | C | error | `duplicate element "{value}" in {keyPath}` | `remove the duplicate` | RS-TYPE-22 |
| PLG-3111 | F, C | error | `{keyPath}: "{value}" is not one of {allowed}` | - | Baseline |
| PLG-3112 | C | error | `no origin for {keyPath}` | `report this as a frontend defect` | FR-IR-11 |
| PLG-3113 | C | error | `the IR must contain exactly one Project; found {count}` | - | IR-11 |
| PLG-3114 | F, C | error | `{keyPath} is not allowed here: {condition}` | - | RS-ENV-13 |
| PLG-3115 | F, C | error | `{keyPath}: {rule}` | - | RS-ENV-13; PROPOSED |
| PLG-3201 | F | error | `shape "{shape}" violated at {subject}: {detail}` | - | FR-ONT-04; PROPOSED |
| PLG-3202 | F | error | `blank node used as a resource at {subject}` | `name the resource with an IRI` | FR-ONT-04 |
| PLG-3203 | F | error | `invariant "{name}" violated at {subject}` | - | FR-ONT-11 |

#### 7.6.4 PLG-4xxx Reference

| Code | Owner | Severity | Message template | Hint | Src |
| --- | --- | --- | --- | --- | --- |
| PLG-4001 | F, C | error | `{Kind} "{name}" referenced at {keyPath} does not exist` | `define it or fix the name; defined: {candidates}` | Baseline |
| PLG-4002 | F, C | error | `{Kind} "{name}" is defined in {fileA} and {fileB}` | - | Baseline |
| PLG-4003 | F, C | error | `"{name}" referenced at {keyPath} is a {actualKind}, expected {expectedKind}` | - | RS-ENV-08 |
| PLG-4004 | F, C | error | `domain "{id}" referenced at {keyPath} is not declared` | `add it to Project.spec.domains` | AC-DOM-1 |
| PLG-4005 | C | error | `secret "{ref}" of connector "{connector}" is not mapped in Blueprint "{blueprint}"` | `add it to secrets.{connector}` | RS-CONNECTOR-51; PROPOSED |

#### 7.6.5 PLG-5xxx Merge, inference, limits

| Code | Owner | Severity | Message template | Hint | Src |
| --- | --- | --- | --- | --- | --- |
| PLG-5001 | F | error | `cannot merge {typeA} from {layerA} with {typeB} from {layerB} at {keyPath}` | - | Baseline; PROPOSED |
| PLG-5002 | F | error | `$append or $prepend at {keyPath} needs a list` | - | Baseline; PROPOSED |
| PLG-5003 | F | error | `rules {ruleA} and {ruleB} conflict for target {target}: {conditionA} against {conditionB}` | `change one rule; file order does not resolve conflicts` | AC-RBL-5, FR-IR-09 |
| PLG-5101 | C | error | `{Kind}/{name} {keyPath} = {value} exceeds limit {limitPath} = {limit} (set at {limitOrigin})` | `lower the value or raise the limit in Project.spec.limits` | FR-IR-04, AC-RBL-6 |
| PLG-5102 | C | error | `{Kind}/{name} has no {bound}, but limit {limitPath} exists` | `define the bound` | IR-47; PROPOSED |
| PLG-5201 | F | error | `inference did not reach a fixed point in {steps} steps` | - | FR-ONT-06; PROPOSED |
| PLG-5202 | F | error | `unsupported construct {construct} at {subject} in a policy or target position` | `use a construct of the profile` | FR-ONT-07 |
| PLG-5203 | F | error | `rules {ruleA} and {ruleB} derive different values for {keyPath}` | - | FR-ONT-10; PROPOSED |

#### 7.6.6 PLG-6xxx Semantic checks

PLG-6001 to PLG-6025 are defined in Section 7.2 with message templates and hints.

#### 7.6.7 PLG-7xxx Capability check

| Code | Owner | Severity | Message template | Hint | Src |
| --- | --- | --- | --- | --- | --- |
| PLG-7001 | C | error | `{component} requires {required} but host {host} can achieve {achievable}` | `lower the requirement, change host, or provide an isolated environment` | D11; PROPOSED code |
| PLG-7002 | C | error | `measured level {measured} of {component} is below the required {required}` | `run plugness doctor` | AC-EGR-3; PROPOSED code |
| PLG-7003 | C | warning | `declared level {declared} of {component} differs from the measured level {measured}` | - | Baseline; PROPOSED code |
| PLG-7004 | C | warning, error | `host {host} version {version} is outside {range}` | `install a supported version` | Baseline; PROPOSED code |
| PLG-7005 | C | error | `no capability manifest for host "{host}"` | - | PROPOSED |
| PLG-7006 | C | error | `hooks.timeout {value} is above the host hook timeout {limit}` | `lower hooks.timeout` | PROPOSED |
| PLG-7007 | C | error | `tool "{tool}" of Blueprint "{blueprint}" is not available in host "{host}"` | - | AC-TPT-2; PROPOSED |
| PLG-7008 | C | info | `argument-level control of "{tool}" is not possible on Codex built-in tools; turn off the shell tool and provide the action as a Private Connector` | - | AC-POL-6 |
| PLG-7009 | C | warning | `instruction block uses {percent} % of the limit` | `shorten the instructions` | Baseline; PROPOSED |
| PLG-7010 | C | error | `control {component} has no mechanism that passes its probe on {host}` | `see plugness doctor` | B.4; PROPOSED |

#### 7.6.8 PLG-8xxx Pinning and setup

| Code | Owner | Severity | Message template | Hint | Src |
| --- | --- | --- | --- | --- | --- |
| PLG-8001 | C | error | `value at {keyPath} cannot be canonicalized: {reason}` | - | IR-24, IR-25; PROPOSED |
| PLG-8002 | C | error | `frontend output exceeds {limit} bytes` | - | FR-FEP-07; PROPOSED |
| PLG-8003 | C | error | `cannot write snapshot file "{path}": {reason}` | `check disk space and permissions` | PROPOSED |
| PLG-8004 | C | error | `cannot write origin file "{path}": {reason}` | - | PROPOSED |
| PLG-8005 | C | error | `cannot replace the active snapshot: {reason}` | - | FR-IR-06; PROPOSED |
| PLG-8101 | C | error | `compile is not reproducible: snapshot ids {idA} and {idB} differ` | `fix the nondeterminism in the frontend` | FR-FEP-09 |
| PLG-8102 | C | error | `frontend "{name}" hash {actual} differs from frontends.lock ({expected})` | `reinstall the frontend or update the lock after review` | FR-FEP-06; PROPOSED code |
| PLG-8103 | C | error | `frontend "{name}" speaks protocol {protocol} and IR {irRange}; the core needs {needed}` | - | FR-FEP-02; PROPOSED code |
| PLG-8104 | C | error | `frontend "{name}" exceeded the time limit {limit}` | - | FR-FEP-07; PROPOSED |
| PLG-8201 | C | error | `golden image {id} differs from the sources` | `run plugness freeze` | FR-GLD-04; PROPOSED code |
| PLG-8202 | C | error | `golden image {id} is incomplete: {missing}` | - | FR-GLD-02; PROPOSED |
| PLG-8301 | C | error | `{none\|several} frontends found an entry file: {names}` | `pass --frontend` | FR-FEP-04; PROPOSED code |
| PLG-8302 | C | error | `frontend "{name}" failed: {reason}` | - | FR-FEP-12; PROPOSED code |

#### 7.6.9 PLG-9xxx Run time and fail-closed denial

These codes appear in denial messages and in the decision record `reason`. The sourced example is `PLG-9001 plugness hook unreachable; denied by fail-closed`.

| Code | Decision reason (Baseline) | Message template | Src |
| --- | --- | --- | --- |
| PLG-9001 | (hook failure) | `plugness hook unreachable; denied by fail-closed` | FR-HST-06 |
| PLG-9002 | `snapshot_invalid` | `snapshot missing or invalid; all calls are denied` | Baseline; PROPOSED code |
| PLG-9003 | `snapshot_stale` | `configuration changed since the snapshot; run plugness apply` | FR-FEP-11; PROPOSED code |
| PLG-9004 | `live_corrupt` | `live configuration is corrupt; all calls are denied` | Baseline; PROPOSED code |
| PLG-9005 | `trail_write_failed` | `decision record could not be written; denied` | AC-TRL-7; PROPOSED code |
| PLG-9006 | `extension:<name>` | `extension "{name}" {timed out\|failed\|answered deny}` | AC-POL-5; PROPOSED code |
| PLG-9007 | `no_rule` | `no policy rule matches tool "{tool}"` | AC-POL-2; PROPOSED code |
| PLG-9008 | `enforcement_below_required` | `measured level {measured} is below the required {required}; all calls are denied` | X-04; PROPOSED code |
| PLG-9009 | `domain_mismatch` | `request domain "{request}" differs from target domain "{target}"` | AC-DOM-3; PROPOSED code |
| PLG-9010 | `unattached` | `session is not attached to a Plugness session` | FR-HST-12; PROPOSED code |
| PLG-9011 | `internal_error` | `plugness internal error; denied` | D2; PROPOSED code |
| PLG-9012 | `stopped` | `session was stopped` | AC-CTL-3; PROPOSED code |
| PLG-9013 | `connector_schema_mismatch` | `schema of tool "{tool}" differs from the pinned schema` | RS-CONNECTOR-50; PROPOSED code |
| PLG-9014 | `approval_timeout` | `approval request {id} timed out; denied` | AC-ATT-2; PROPOSED code |
| PLG-9015 | `rule:<id>` | `denied by rule {policy}/{rule}` | AC-POL-9; PROPOSED code |
| PLG-9016 | `not_in_port` | `tool "{tool}" is not in the Tool Port` | AC-TPT-5; PROPOSED code |
| PLG-9017 | `fence` | `tool call is outside the fence: {detail}` | AC-FNC-4; PROPOSED code |
| PLG-9018 | `web_off` | `web access is off` | AC-WEB-1; PROPOSED code |
| PLG-9019 | `delegate_denied` | `delegation to "{to}" is not allowed` | AC-DSP-2; PROPOSED code |
| PLG-9020 | `shield_flag` | `input was flagged by the Input Shield; the decision is raised` | FR-DEC-04; PROPOSED code |
| PLG-9021 | `domain_undetermined` | `domain could not be determined and no default domain exists` | AC-DOM-6; PROPOSED code |

#### 7.6.10 Codes registered by the frontends

The frontends registered the following codes while their annexes were written. They are part of the catalog. The condition and message are defined in the annex named in the Src column. The owner is always the frontend (`F`). A frontend adds a code only by a change to this table.

| Code | Owner | Severity | Condition (summary) | Hint | Src |
| --- | --- | --- | --- | --- | --- |
| PLG-2102 | F | error | Catalog syntax error, DTD, entity, or foreign element | - | Annex D2; PROPOSED |
| PLG-2103 | F | error | JSON-LD feature not allowed | - | Annex D2; PROPOSED |
| PLG-2104 | F | warning | Formatter skipped a file because a comment cannot be kept | - | Annex D2; PROPOSED |
| PLG-3204 | F | error | Unknown term of the `plg:` namespace | - | Annex D2; PROPOSED |
| PLG-3205 | F | error | Malformed `rdf:List` | - | Annex D2; PROPOSED |
| PLG-3206 | F | error | Ambiguous property for a node of several kinds | - | Annex D2; PROPOSED |
| PLG-3207 | F | error | Blank node shared, cyclic, or of a wrong class | - | Annex D2; PROPOSED |
| PLG-3208 | F | error | One IRI has incompatible roles (for example Domain and Tool) | - | Annex D2; PROPOSED |
| PLG-3209 | F | error | Two Tool nodes have the same ToolName | - | Annex D2; PROPOSED |
| PLG-3210 | F | error | Invalid JSON text literal | - | Annex D2; PROPOSED |
| PLG-3211 | F | warning | Orphan value object | - | Annex D2; PROPOSED |
| PLG-3212 | F | error | Fragment or pack not applicable to the kind; malformed profile | - | Annex D2; PROPOSED |
| PLG-3213 | F | error | A Policy has both `plg:rulesOrdered` and `plg:inPolicy` members | - | Annex D2; PROPOSED |
| PLG-3214 | F | warning | `plg:priority` on a rule in an ordered list (no effect) | - | Annex D2; PROPOSED |
| PLG-5204 | F | warning | Type of a kind class by domain or range ignored | - | Annex D2; PROPOSED |
| PLG-5205 | F | warning | Class-level rule matches no tool | - | Annex D2; PROPOSED |
| PLG-5206 | F | warning | Unsupported construct in a vocabulary position, ignored | - | Annex D2; PROPOSED |
| PLG-5301 | F | error | Forbidden SPARQL construct | - | Annex D2; PROPOSED |
| PLG-5302 | F | error | SPARQL limit or timeout | - | Annex D2; PROPOSED |
| PLG-5303 | F | error | SPARQL syntax error | - | Annex D2; PROPOSED |
| PLG-5004 | F | warning | A rule edits a resource that other Blueprints also use. | Give the target its own resource, or accept the effect on all users. | Annex D1; PROPOSED |
| PLG-4006 | C | error | Secret reference `{ref}` of connector `{connector}` is not known to the secret backend (found at `plan`) | Define the secret in the backend or fix the reference | Annex A1; PROPOSED |
| PLG-6026 | C | error | A path in `fence.fs: paths` is outside the project root and outside the declared shared paths after normalization and resolution of symbolic links and junctions. A path that does not satisfy the `ProjectPath` type (absolute, drive letter, `..` segment) is reported first as PLG-3107 at the schema stage; PLG-6026 is reported for a valid `ProjectPath` that leaves the root after link resolution | Move the path below the project root or declare a shared path | Annex A1; PROPOSED |
| PLG-6027 | C | error | More than one Domain entry has `default: true` | Keep one default Domain | Annex A1; PROPOSED |
| PLG-6028 | C | error | A Blueprint without `delegate` lists a delegation tool in `tools` | Add `delegate` or remove the tool | Annex A1; PROPOSED |
| PLG-8401 | C | error | The Workcell cannot be set up: invalid path segment, unusable or too long root, unresolvable `base_commit`, worktree mode on a non-git path, copy error, or reuse mismatch | Fix the root, base commit, or mode | Annex A1; PROPOSED |
| PLG-8402 | C | error | The Workcell diff or artifact could not be saved; the Workcell is kept | Free disk space; the Workcell is kept until retention ends | Annex A1; PROPOSED |
| PLG-8403 | C | error | The tool list reported by the host differs from the Blueprint Tool Port (missing and extra names listed) | Fix the host options or the Blueprint tools | Annex A1; PROPOSED |
| PLG-8404 | C | error | The host could not be started or its options could not be applied (including a user-global file read) | See `plugness doctor` | Annex A1; PROPOSED |
| PLG-8405 | C | error | The Egress Proxy, connector gateway, or Credential Broker could not start (for example the port is taken) | Free the port or change the setting | Annex A1; PROPOSED |
| PLG-8406 | C | error | The hash of connector `{name}` differs from `packs.lock` or from its declared pin; the connector is not loaded | Review the change, then run `plugness pack lock` | Annex A1; PROPOSED; ADR-040 |
| PLG-9022 | C | error | A resource write without a Domain ID was rejected by the storage layer | Report this as a defect of the caller | Annex A1; PROPOSED |
| PLG-9023 | C | error | A start value (Domain, Blueprint, Brief, Workcell path, base commit, index version, snapshot ID) was changed in a running session (`immutable_start_value`) | Start a new session | Annex A1; Annex E; PROPOSED |
| PLG-9024 | C | error | Update of the Handle mapping conflicted after the retry limit | Retry the call | Annex A1; PROPOSED |
| PLG-9025 | C | error | Handle `{handle}` is already attached to an active session (`handle_in_use`) | End the active session first | Annex A1; PROPOSED |
| PLG-9026 | C | error | Handle `{handle}` is unknown or inactive (`unknown_handle`) | Start the target session | Annex A1; PROPOSED |
| PLG-9027 | C | error | A delegation requests more than the delegator may give (`delegation_exceeds_authority`) | Lower the requested values | Annex A1; PROPOSED |
| PLG-9028 | C | error | The input of a connector tool violates its schema (`schema_violation`); the call is not executed | Fix the arguments | Annex A1; PROPOSED |
| PLG-9029 | C | error | A connector call exceeded `Connector.spec.timeout` (`connector_timeout`) | Retry, or raise the timeout within the limit | Annex A1; PROPOSED |
| PLG-9030 | C | error | A secret needed by a connector call is not available (`secret_unavailable`); fail closed | Provide the secret in the backend | Annex A1; PROPOSED |
| PLG-9031 | C | error | The Hub queue limit is reached; the message is not stored (`backpressure`) | Retry later | Annex A1; PROPOSED |
| PLG-9032 | C | error | The Input Shield classifier failed, timed out, or returned an invalid score; the input is blocked (`classifier_error`) | Check the classifier backend | Annex A1; PROPOSED |
| PLG-9033 | C | error | The Input Shield blocked the user input; the turn is not started | Change the input | Annex A1; PROPOSED |
| PLG-9034 | C | error | The external scanner of the Output Shield failed, timed out, or answered in a wrong form; the result is a violation | Run `plugness backend test scanner` | Annex A1; PROPOSED |
| PLG-9035 | C | error | Output Shield violations remain at the retry limit (`output_shield_block`) | Remove the flagged content | Annex A1; PROPOSED |
| PLG-9036 | C | error | The delivery content changed after the check more often than the re-check limit (`unstable_content`) | Stop editing during delivery | Annex A1; PROPOSED |
| PLG-9037 | C | error | `trail verify` found a hash, `prev_hash`, or sequence mismatch (`TRAIL_CHAIN_BROKEN`) | See the reported Domain and seq | Annex A3; PROPOSED |
| PLG-9038 | C | error | The control command is not one of the five names (`CONTROL_UNKNOWN_COMMAND`) | Use one of the five commands | Annex A3; PROPOSED |
| PLG-9039 | C | error | The issuer is not allowed to give this control command (`CONTROL_ISSUER_DENIED`) | Use an issuer listed in `Project.control.issuers` (ADR-019) | Annex A3; PROPOSED |
| PLG-9040 | C | error | The control command is not valid in the current session state (`CONTROL_BAD_STATE`); when the stop flag is set the reason is `already_stopping` or `already_stopped` | Check the session state | Annex A3; PROPOSED |
| PLG-9041 | C | error | Approval request `{id}` does not exist (`APPROVAL_NOT_FOUND`) | Check the request ID | Annex A3; PROPOSED |
| PLG-9042 | C | error | Approval request `{id}` is already decided (`APPROVAL_ALREADY_DECIDED`) | - | Annex A3; PROPOSED |
| PLG-9043 | C | error | The caller is not an operator and may not decide approval request `{id}` (`APPROVAL_NOT_AUTHORIZED`) | Use the operator token | Annex A3; PROPOSED |
| PLG-9044 | C | error | A Live Config change targets an immutable or unannotated field (`LIVE_IMMUTABLE_FIELD`) | Change the source and run `plugness apply` | Annex A3; PROPOSED |
| PLG-9045 | C | error | A Live Config change would relax a value beyond the start value (`LIVE_RELAXATION_REJECTED`) | Tighten the value instead | Annex A3; PROPOSED |
| PLG-9046 | C | error | A Live Config change of grade `approval` has no valid approval ID (`LIVE_APPROVAL_REQUIRED`) | Request approval first | Annex A3; PROPOSED |
| PLG-9047 | C | error | The Live Config lock was not acquired in time (`LIVE_LOCK_TIMEOUT`) | Retry | Annex A3; PROPOSED |
| PLG-9048 | C | error | The Live Config file could not be replaced after bounded retry (`LIVE_WRITE_FAILED`) | Check file permissions | Annex A3; PROPOSED |
| PLG-9049 | C | error | An operator operation was called without the operator token (`OPERATOR_TOKEN_REQUIRED`) | Provide the operator token | Annex A3; PROPOSED |
| PLG-9050 | C | error | A change targets a session that has ended (`SESSION_ENDED`) | - | Annex A3; PROPOSED |
| PLG-9051 | C | error | The usage row of a turn could not be written (`USAGE_WRITE_FAILED`) | Check the database | Annex A3; PROPOSED |
| PLG-9052 | C | error | A delegation budget is larger than the headroom of the delegating agent (`BUDGET_EXCEEDS_PARENT`) | Lower the delegated budget | Annex A3; PROPOSED |
| PLG-9053 | C | error | Reader cause `absent`: the requested item is not present (`READER_ABSENT`) | - | Annex A3; PROPOSED |
| PLG-9054 | C | error | Reader cause `config_error`: the configuration cannot be read (`READER_CONFIG_ERROR`) | - | Annex A3; PROPOSED |
| PLG-9055 | C | error | Reader cause `access_denied`: the caller may not read the item (`READER_ACCESS_DENIED`) | - | Annex A3; PROPOSED |
| PLG-9056 | C | error | Reader cause `reader_failure`: internal failure of the Reader (`READER_FAILURE`) | - | Annex A3; PROPOSED |
| PLG-8407 | C | error | The Brief cannot be rendered or lacks a required field at session start step 7 | Fix the Brief template or variables | Annex E; PROPOSED |
| PLG-9057 | C | error | The Live Config read failed after the allowed retries or passes (`live_read_failed`) | Check the Live Config file | Annex E; PROPOSED |
| PLG-9058 | C | error | A Ledger transition was rejected (`transition_rejected`, with a `cause`) | See the `cause` | Annex E; PROPOSED |
| PLG-9059 | C | error | A coordinator request carries an epoch that differs from the root task epoch (`stale_coordinator`) | Re-read the task epoch | Annex E; PROPOSED |
| PLG-9060 | C | error | The Run Fingerprint cannot be computed at session start step 4 (`fingerprint_failed`); the task stays `queued` | Check the host binary | Annex E; PROPOSED |
| PLG-9061 | C | error | The task could not be claimed at step 5: no row changed, or the concurrency or budget gate is closed | Retry later | Annex E; PROPOSED |
| PLG-9062 | C | error | The lease was lost or expired at the move to `running` | - | Annex E; PROPOSED |
| PLG-9063 | C | error | Artifacts or the Workcell diff could not be stored at the end of a session (`cleanup_failed`) | Free disk space | Annex E; PROPOSED |
| PLG-9064 | C | error | The task row could not be inserted at the end of step 3 | Check the database | Annex E; PROPOSED |
| PLG-9065 | C | error | Recovery routine R0 failed at daemon start; the daemon does not start | See the daemon log | Annex E; PROPOSED |
| PLG-4007 | C | error | A `Watch` alarm names metric `{name}`, which is not in the metric catalog | Use a metric of the catalog | Annex A3; PROPOSED |
| PLG-6029 | C | warning | The `window` of an alarm is shorter than the alarm evaluation cycle (60 s), so the alarm cannot fire twice per window | Lengthen the window | Annex A3; PROPOSED |
| PLG-8408 | C | error | The adapter of backend `{backend}` failed `plugness backend test` and is not loaded | Run `plugness backend test` and fix the adapter | Annex A3; PROPOSED |
| PLG-5207 | F | warning | Two policy rules with different decisions, equal priority, and overlapping targets were ordered by strictness alone | - | Annex D2 (OF-ORD-10); ADR-027 |
| PLG-6030 | C | error | A static section of the system prompt contains a volatile value (time, random, or per-session data), which breaks the shared byte prefix (DR-RCH-03) | Move the value to a per-session section | Annex A2; ADR-086 |
| PLG-7011 | C | error | A Class names a model or an effort level that the host manifest does not list (found at `plan`) | Use a model and effort of the manifest | Annex A2; ADR-086 |
| PLG-7012 | C | error | A Blueprint has `knowledge` but no index exists; the session does not start (DR-KIX-01) | Run `plugness knowledge build` | Annex A2; ADR-086 |
| PLG-9066 | C | error | Resume refused: the task is `queued` and has no stored session ID (`resume_no_session_id`); exit 3, the task is unchanged (DR-SVL-01) | Start a new attempt | Annex A2; ADR-086 |
| PLG-9067 | C | error | Resume refused: the recomputed Blueprint hash differs from the stored hash (`blueprint_hash_mismatch`); the host is not started (DR-BPT-02) | Start a new session | Annex A2; ADR-086 |
| PLG-9068 | C | error | A `steer` would make the active Steering exceed its limit (`steer_limit`); no Live Config change (DR-WKC-05) | Clear a Steering directive first | Annex A2; ADR-086 |
| PLG-9069 | C | error | An artifact key breaks the key rules (`invalid_artifact_key`); nothing is written (DR-ART-01, DR-ART-06) | Fix the key | Annex A2; ADR-086 |
| PLG-9070 | C | error | The checksum of an artifact read differs from the stored checksum (`checksum_mismatch`); no content is returned (DR-ART-03) | Restore the artifact or write a new version | Annex A2; ADR-086 |
| PLG-9071 | C | error | A write to an existing artifact key was rejected (`already_exists`) (DR-ART-05) | Write a new version (`@v2`) | Annex A2; ADR-086 |
| PLG-9072 | C | error | Removal of a Knowledge index version that a session has pinned was refused (`index_version_pinned`) (DR-KIX-04) | Remove it after the sessions end | Annex A2; ADR-086 |
| PLG-9073 | C | error | A hash chain break was found in a shared notes file; later calls of the Agent are denied (`notes_chain_broken`) (DR-SWS-02) | Run `plugness trail verify` and review the notes | Annex A2; ADR-086 |
| PLG-9074 | C | error | A hook call carried input that is not valid JSON, lacks a required field, or is larger than `hook.max_input` (`invalid_hook_input`); the call is denied (IF-HOST-03) | Check the host hook configuration | Annex C; ADR-087 |
| PLG-9075 | C | error | A hook call named an event that Plugness does not know (`unknown_event`); the call is denied (IF-HOST-03) | Check the host version and the generated hook entries | Annex C; ADR-087 |

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| IR-54 | A denial message shown to a host shall start with the `PLG-9xxx` code that matches the decision reason (table 7.6.9). | Baseline | - | E. |
| IR-55 | The codes of 7.6 shall be stable. A code shall not be reused for another condition after release. | NFR-DC-05 | - | I. |

### 7.7 Which generic code fires for a constraint violation (ADR-082)

The rows of Section 3 name a code for some constraints and only the word "unique", "shall not", or "shall" for others. This section fixes the code for each kind of violation, so that two frontends and the core report the same code at the same key path. A violation of a constraint that no row of this section names and that concerns one value (range, pattern, length, size, count) is PLG-3107. If a value fails the type check (PLG-3106) or the enumeration check (PLG-3111), no PLG-3107 is reported for it. No new code is registered, because PLG-3107, PLG-3110, PLG-3114, and PLG-3115 fit the meanings below.

| ID | Violation kind (one sentence) | Code | Key path reported | Verification |
| --- | --- | --- | --- | --- |
| IR-57 | Two elements of a `list<T>` have the same value in a field that its row declares `unique` (for example `spec.rules[].id`, `spec.commands[].id`, `spec.limits.deny_rules[].id`, `spec.intent.keywords[].id`) shall be reported as PLG-3107 with the constraint `unique`. | PLG-3107 | The `id` of the later element, for example `spec.rules[2].id`. | U: Given two rules with `id: r1` in one Policy When validated Then one PLG-3107 at `spec.rules[1].id`. |
| IR-58 | Two elements of a `set<T>` that are equal (a scalar equal to another, or an object whose sort key of Section 4.3 equals that of another, for example two `spec.delegate` entries with the same `to`, two `spec.domains` entries with the same `id`) shall be reported as PLG-3110 and not as PLG-3107. | PLG-3110 | The set element, for example `spec.delegate[coder]`. | U: Given two delegate entries with `to: coder` When validated Then PLG-3110 at `spec.delegate[coder]`. |
| IR-59 | A `spec.delegate[].to` that equals the `metadata.name` of the Blueprint that declares it shall be reported as PLG-3107 with the constraint `no self reference` (RS-BLUEPRINT-19). | PLG-3107 | `spec.delegate[<to>].to`. | U: Given Blueprint `coder` with a delegate entry `to: coder` When validated Then PLG-3107 at `spec.delegate[coder].to`. |
| IR-60 | A `Glob` string that contains `[`, `]`, `{`, `}`, or `\` shall be reported as PLG-3107 with the constraint `glob grammar`, whether the brackets are balanced or not (RS-TYPE-12). | PLG-3107 | The element of the list that holds the glob, for example `spec.path.glob[0]` of a rule. | U: Given the globs `src/[a`, `src/[ab]`, and `a{b` When validated Then three PLG-3107. |
| IR-61 | A field marked `C` (conditional) that is present while its condition is not met, or absent while its condition requires it, shall be reported as PLG-3114 (RS-ENV-13), for example `approvals.notify_target` absent with `notify: webhook`, present with `notify: stdout`, or `export.otlp.endpoint` absent with `export.otlp.enabled: true`. | PLG-3114 | The field when it is present; the parent object when it is absent. | U: Given `notify: file` without `notify_target` When validated Then PLG-3114 at `spec.approvals`. |
| IR-62 | A rule that relates several fields or elements and is not a constraint on one value (a block threshold below the flag threshold, none of `schema` and `commands` given, `cross_domain: false` with different Domains, a retention shorter than the Ledger retention, none of the four Budget limits given) shall be reported as PLG-3115 with the rule text of the row. | PLG-3115 | The parent object of the fields. | U: Given `block_threshold` 400 and `flag_threshold` 500 When validated Then PLG-3115 at `spec.input.classifier`. |
| IR-63 | A missing required key shall be reported as PLG-3105, a value of the wrong JSON type (also null) as PLG-3106, and a value outside an enumeration as PLG-3111; none of them is reported as PLG-3107. | PLG-3105, PLG-3106, PLG-3111 | As in Section 7.6.3. | U: Given a Blueprint without `instructions` When validated Then PLG-3105. |

---
## 8 Parameter Catalog

All values in this catalog that carry a `[PD-B*]` tag or the status `PD-Bn` are provisional defaults (ADR-028): they are the values to implement, each is configurable where its field row says so, and a measured value replaces a guess after the measurements of the verification annex. Every default, limit, timeout, constant, and fixed name that the design documents mention, plus the proposals of this annex. `Sourced` means a design document states the value. `PROPOSED` means this annex proposes it; the proposal is accepted (ADR-031) and the rationale is in the cited field row. `PD-Bn` is a provisional default listed in Section 10.4. Values written "example" appear only in an example of the source and are used as proposed defaults where the row says so.

| ID | Parameter | Value | Configured at | Source | Status |
| --- | --- | --- | --- | --- | --- |
| RS-PARAM-01 | Resource `apiVersion` | `plugness/v1alpha1` | envelope | Baseline | Sourced |
| RS-PARAM-02 | `irVersion` | `plugness.dev/ir/v1alpha1` | IR | Baseline | Sourced |
| RS-PARAM-03 | Frontend protocol version | integer `1` | frontend handshake | Baseline | Sourced |
| RS-PARAM-04 | Extension protocol version | integer `1` | `Extension.spec.protocol` | Baseline | Sourced (example) |
| RS-PARAM-05 | Resource kinds | 14 kinds + `Extension` | envelope | Baseline | Sourced |
| RS-PARAM-06 | Resource name | `^[a-z0-9-]{1,64}$`, no leading hyphen | envelope | Baseline; leading rule | Sourced; PROPOSED rule |
| RS-PARAM-07 | Handle pattern | `^[a-z0-9][a-z0-9-]{0,63}@[a-z0-9][a-z0-9-]{0,63}$` | `Blueprint.spec.handle` | AC-HDL-1 | PROPOSED |
| RS-PARAM-08 | Hash algorithm | SHA-256 | all hashes | Baseline | Sourced |
| RS-PARAM-09 | Canonical JSON | RFC 8785 | all hash inputs | Baseline | Sourced |
| RS-PARAM-10 | Hash string form | `sha256:` + 64 lowercase hex; file names use the hex only | IDs | Baseline; file form PROPOSED | Sourced; PROPOSED file form |
| RS-PARAM-11 | `hooks.timeout` | `2s` | `Project.spec.hooks.timeout` | Baseline | Sourced |
| RS-PARAM-12 | `hooks.observe_fail_open` | `false` | `Project.spec.hooks` | Baseline | Sourced |
| RS-PARAM-13 | `approvals.timeout` | `15m` | `Project.spec.approvals` | Baseline | Sourced |
| RS-PARAM-14 | `approvals.notify` | `stdout` | `Project.spec.approvals` | Baseline | Sourced |
| RS-PARAM-15 | `retention.trail` | `365d` | `Project.spec.retention` | NFR-DATA-04 | Sourced |
| RS-PARAM-16 | `retention.ledger` | `365d` | `Project.spec.retention` | Baseline | Sourced |
| RS-PARAM-17 | `retention.sessions` | `30d` | `Project.spec.retention` | Baseline | Sourced |
| RS-PARAM-18 | `retention.payload` | `redacted` (also `full`, `hash_only`) | `Project.spec.retention` | Baseline | Sourced |
| RS-PARAM-19 | `workcell.root` | `.plugness/state/workcells` | `Project.spec.workcell` | Baseline | Sourced |
| RS-PARAM-20 | `workcell.mode` | `auto` (`worktree`, `copy`) | `Project.spec.workcell` | Baseline | Sourced |
| RS-PARAM-21 | Workcell path | `{workcell_root}/{domain}/{task_id}` | fixed | AC-WCL-1 | Sourced |
| RS-PARAM-22 | `requires.egress` (Project) | `L1` | `Project.spec.requires` | Baseline | Sourced |
| RS-PARAM-23 | Enforcement levels | L0 none, L1 hook URL check, L2 proxy environment variable, L3 network enforcement | fixed | AC-EGR-2 | Sourced |
| RS-PARAM-24 | `control.allow` | `stop`, `pause`, `resume`, `steer`, `change-class` | `Project.spec.control` | AC-CTL-1 | Sourced |
| RS-PARAM-25 | `control.issuers` | `[operator]` | `Project.spec.control` | AC-CTL-7 | PROPOSED |
| RS-PARAM-26 | Class presets of pack `starter@1` | `fast`, `standard`, `deep` (values not given) | `Project.spec.classes` | Baseline | Sourced (names only) |
| RS-PARAM-27 | Required level of pack `starter@1` | `L1` | pack | Baseline | Sourced |
| RS-PARAM-28 | Bundled packs | `starter@1`, `readonly@1`, `code-worker@1`, `reviewer@1`, `net-closed@1`, `shield-basic@1`; contents in Section 3.16 (RS-PACK-01 to RS-PACK-06) | frontend | FR-YML-10; ADR-041 | Sourced |
| RS-PARAM-29 | Operator sub-commands denied by `starter@1` | `approve`, `deny`, `live`, `control`, `apply`, `serve`, `task accept` | pack, `Project.spec.limits.deny_rules` | FR-YML-11 | Sourced |
| RS-PARAM-30 | `Blueprint.class` | `standard` | `Blueprint.spec` | Baseline | Sourced |
| RS-PARAM-31 | `Blueprint.fence` | `{fs: workcell, net: off}`, plus `shell: off` | `Blueprint.spec.fence` | Baseline; `shell` PROPOSED | Sourced; PROPOSED `shell` |
| RS-PARAM-32 | `Blueprint.shield` | `["shield-basic"]` | `Blueprint.spec` | Baseline | Sourced |
| RS-PARAM-33 | `Blueprint.web` | `off` | `Blueprint.spec` | AC-WEB-1 | Sourced |
| RS-PARAM-34 | `Blueprint.links.max_depth` | `2` | `Blueprint.spec.links` | Baseline | PROPOSED |
| RS-PARAM-35 | `Blueprint.on_unavailable` | `reject_assignment` (also `warn`) | `Blueprint.spec` | Baseline | Sourced |
| RS-PARAM-36 | Shell tools set `SHELL_TOOLS` | `Bash`, `PowerShell`, `cmd` (a host manifest may extend it) | fixed, manifest | Baseline; tool names | PROPOSED [UNVERIFIED:G0-01] |
| RS-PARAM-37 | Write-class tools set `WRITE_TOOLS` | `Write`, `Edit`, `MultiEdit`, `NotebookEdit`, `apply_patch` (a host manifest may extend it) | fixed, manifest | AC-POL-6; other names | PROPOSED [UNVERIFIED:G0-01, G0-05] |
| RS-PARAM-38 | `Check.no_progress.same_call` | `3` | `Check.spec.no_progress` | Baseline | Sourced (example); PROPOSED default |
| RS-PARAM-39 | `Check.no_progress.idle_turns` | `4` | `Check.spec.no_progress` | Baseline | Sourced (example); PROPOSED default |
| RS-PARAM-40 | `Check.retries` | `2` | `Check.spec` | Baseline | Sourced (example); PROPOSED default |
| RS-PARAM-41 | `Check.commands[].timeout` | `5m` | `Check.spec.commands` | AC-OCK-2 | PD-B5 |
| RS-PARAM-42 | `Check.commands[].ok_exit` | `[0]` | `Check.spec.commands` | AC-OCK-2 | PROPOSED |
| RS-PARAM-43 | Check result values | `pass`, `fail`, `error` | fixed | AC-OCK-6 | Sourced |
| RS-PARAM-44 | Brief required variables | `task_id`, `goal`, `done_criteria`, `base_commit` | `Brief.spec.required` | AC-BRF-2 | Sourced |
| RS-PARAM-45 | Brief template size | 65536 bytes | `Brief.spec.template` | - | PD-B3 |
| RS-PARAM-46 | `Blueprint.instructions` size | 65536 bytes | `Blueprint.spec` | - | PD-B3 |
| RS-PARAM-47 | Policy default decision | `deny`; no field | fixed | AC-POL-2, D2 | Sourced |
| RS-PARAM-48 | Decision strictness | `deny` > `ask` > `allow` | fixed | Baseline | Sourced |
| RS-PARAM-49 | Condition limits | depth 8; 256 nodes per rule; 64 tokens per `argv`; 1024 rules per Policy | `Policy.spec` | FR-FEP-07 | PD-B4 |
| RS-PARAM-50 | Regular expression | linear time; no back-references; no look-around; no inline flags; at most 1024 characters; repetition bound 1000 | `Regex` fields | Baseline; ADR-042 (b) | PROPOSED |
| RS-PARAM-51 | `Shield.on_flag` | `mark` | `Shield.spec` | Baseline | Sourced |
| RS-PARAM-52 | `Shield.input.max_bytes` | `1048576` | `Shield.spec.input` | Baseline | PD-B3 |
| RS-PARAM-53 | `Shield.input.allowed_mime` | `text/plain`, `text/markdown`, `application/json` | `Shield.spec.input` | AC-ISH-2 | PD-B3 |
| RS-PARAM-54 | `Shield.output.allowed_paths` | `["**"]` | `Shield.spec.output` | AC-OSH-3 | PROPOSED |
| RS-PARAM-55 | Classifier score unit | integer thousandths (0 to 1000) | thresholds | Baseline | Sourced |
| RS-PARAM-56 | Input wrapping | `<plugness-data source=... ref=... trust=... shield=... sha256=...>`; `<plugness-` in a body is escaped | fixed | Baseline | Sourced |
| RS-PARAM-57 | Directive block | `<plugness-directive rev="r" id=... source=...>` | fixed | AC-WKC-3 | Sourced |
| RS-PARAM-58 | `Connector.spec.timeout` | `30s` | `Connector.spec` | AC-PCN-1 | PD-B5 |
| RS-PARAM-59 | `Connector.tools[].max_bytes` | `1048576` | `Connector.spec.tools` | AC-PCN-3 | PD-B3 |
| RS-PARAM-60 | `Connector.tools[].max_rows` | `100` | `Connector.spec.tools` | Baseline | PD-B5 |
| RS-PARAM-61 | Connector types | `sql`, `http`, `command`, `file`, `mcp` | `Connector.spec.type` | Baseline | Sourced |
| RS-PARAM-62 | Tools per connector | at most 64 | `Connector.spec.tools` | - | PROPOSED |
| RS-PARAM-63 | `Egress.ports` | `[80, 443]` | `Egress.spec` | AC-EGR-7 | PROPOSED |
| RS-PARAM-64 | `Egress.max_response_bytes` | `10485760` | `Egress.spec` | 10.1.7 (size limit exists) | PD-B6 |
| RS-PARAM-65 | `Egress.max_request_bytes` | `1048576` | `Egress.spec` | 10.1.7 | PD-B6 |
| RS-PARAM-66 | Blocked address classes | private, loopback, link-local; re-check after DNS resolution | fixed, `allow_ip` | AC-EGR-6 | Sourced |
| RS-PARAM-67 | Egress block response | HTTP 403 | fixed | AC-EGR-4 | Sourced |
| RS-PARAM-68 | TLS interception | none | fixed | AC-EGR-7 | Sourced |
| RS-PARAM-69 | `Routes.hub.queue_limit` | `1000` | `Routes.spec.hub` | AC-HUB-6 | PD-B7 |
| RS-PARAM-70 | `Routes.hub.max_payload_bytes` | `65536` | `Routes.spec.hub` | AC-HUB-2 | PD-B7 |
| RS-PARAM-71 | Hub message members | `from`, `to`, `task_id`, `type`, `payload`, `chain` (+ `message_id`) | fixed | AC-HUB-2, AC-HUB-6 | Sourced |
| RS-PARAM-72 | Hub message types | `assign`, `amend`, `question`, `progress`, `submit`, `cancel` | fixed | Baseline | Sourced |
| RS-PARAM-73 | Router priority | `task_type`, keyword table, model classification | fixed | AC-RTR-1..3 | Sourced |
| RS-PARAM-74 | `Routes.intent.on_no_match` | `human_review` | `Routes.spec.intent` | AC-RTR-3 | PROPOSED |
| RS-PARAM-75 | Budget units | session, task, Domain, day | `Budget.spec.limits` | AC-BUD-5 | Sourced |
| RS-PARAM-76 | Money arithmetic | integer micro-USD; ceil rounding | `Budget` | Baseline; rounding PROPOSED | Sourced; PROPOSED rounding |
| RS-PARAM-77 | `Budget.on_exhausted` | `waiting`; reason `budget_exhausted` | `Budget.spec` | AC-BUD-6 | Sourced |
| RS-PARAM-78 | `Budget.waiting_timeout` | `1h` | `Budget.spec` | Baseline | PD-B8 |
| RS-PARAM-79 | Budget limits in the example | session 2.00, task 4.00, day 50.00 (USD) | example only | Baseline | Sourced (example); no default |
| RS-PARAM-80 | `dispatch.max_concurrent` | `4` | `Operations.spec.dispatch` | Baseline | PD-B9 |
| RS-PARAM-81 | `dispatch.lease` | `10m` | `Operations.spec.dispatch` | Baseline | PD-B9 |
| RS-PARAM-82 | `dispatch.heartbeat` | `1m`; lease at least 3 x heartbeat | `Operations.spec.dispatch` | Baseline | PD-B9; PROPOSED ratio |
| RS-PARAM-83 | `scale.max` | `4` | `Operations.spec.scale` | AC-SCL-1 | PD-B9 |
| RS-PARAM-84 | `scale.k` | `1` | `Operations.spec.scale` | AC-SCL-1 | PD-B9 |
| RS-PARAM-85 | `scale.interval` | `30s` | `Operations.spec.scale` | Baseline | PD-B9 |
| RS-PARAM-86 | `scale.idle_timeout` | `10m` | `Operations.spec.scale` | AC-SCL-2 | PD-B9 |
| RS-PARAM-87 | `scale.retries.max` | `3` | `Operations.spec.scale` | AC-SCL-3 | PD-B9 |
| RS-PARAM-88 | `scale.retries.backoff_base` / `backoff_cap` | `5s` / `5m`; interval `base x 2^n` capped | `Operations.spec.scale` | Baseline | PD-B9 |
| RS-PARAM-89 | `scale.retries.jitter_permille` | `100` | `Operations.spec.scale` | Baseline | PD-B9 |
| RS-PARAM-90 | Ledger states | `queued`, `claimed`, `running`, `waiting`, `checking`, `reconcile`, `cancelling`, `done`, `failed`, `cancelled` | fixed | Baseline | Sourced |
| RS-PARAM-91 | `Knowledge.chunking` | strategy `lines`, `max_lines` 40, `overlap_lines` 5 | `Knowledge.spec.chunking` | AC-KIX-6, AC-KIX-7 | PD-B10 |
| RS-PARAM-92 | `Knowledge.search` | mode `keyword`, `top_k` 5, `min_score` 0, `snippet_max_chars` 800 | `Knowledge.spec.search` | AC-KIX-2, AC-KIX-5 | PD-B10 |
| RS-PARAM-93 | `Knowledge.max_file_bytes` | `1048576` | `Knowledge.spec` | - | PD-B10 |
| RS-PARAM-94 | `Cache.ttl` | `1h` | `Cache.spec` | AC-RCH-4 | PD-B11 |
| RS-PARAM-95 | `Cache.max_entries` | `10000` | `Cache.spec` | - | PD-B11 |
| RS-PARAM-96 | Cache key | SHA-256 of Blueprint hash, normalized input (NFC, LF line ends, outer white space removed, inner white space kept, keys sorted), data version, Plugness version | fixed | Baseline | Sourced |
| RS-PARAM-97 | `Watch.export.otlp.enabled` | `false` | `Watch.spec` | AC-WCH-3 | Sourced |
| RS-PARAM-98 | `Watch.export.otlp.interval`; alarm `window` | `1m`; `5m` | `Watch.spec` | AC-WCH-3 | PD-B12 |
| RS-PARAM-99 | Metric groups | latency, tokens, cost, success rate, decision distribution (allow, deny, ask) | fixed | AC-WCH-4 | Sourced |
| RS-PARAM-100 | Extension `mode` | `command` (also `resident`) | `Extension.spec` | Baseline | Sourced |
| RS-PARAM-101 | Extension `timeout` in the example | `500ms` | `Extension.spec` | Baseline | Sourced (example); required field, no default |
| RS-PARAM-102 | Extension `startup_timeout` | `5s` | `Extension.spec` | Baseline | PROPOSED |
| RS-PARAM-103 | Backend interfaces | `LedgerStore`, `QueueStore`, `TrailStore`, `ArtifactStore`, `CacheStore`, `SecretStore`, `IndexStore`, `MetricsSink`, `Notifier`, `Scanner`, `Classifier`, `LiveStore` | `Project.spec.backends` | Baseline | Sourced |
| RS-PARAM-104 | Default backends | SQLite (ledger, queue, trail, cache), local directory (artifact), environment variables and files (secret), SQLite FTS5 (index), memory + OTLP (metrics), stdout/file/webhook (notifier), built-in scanners, no classifier, files (live) | `Project.spec.backends` | Baseline | Sourced |
| RS-PARAM-105 | Instruction block size | at most 40 lines and 4 KiB; warning above 75 % of the combined limit; documented Codex limit 32 KiB | generated block | Baseline | Sourced [UNVERIFIED:G0-06] |
| RS-PARAM-106 | Performance targets | in-process decision 1 ms p95; daemon decision 10 ms p95; one-shot hook 50 ms p95; `validate` of 100 files 500 ms; repeated Reader query 5 ms p95 | measurement | Baseline | Sourced (targets, not measured) |
| RS-PARAM-107 | IR size limits | 8388608 bytes; 2048 resources; depth 32; 4096 inputs | IR | IR-12 | PD-B1 |
| RS-PARAM-108 | `ProjectPath` length | 240 characters | `ProjectPath` | AC-WCL-6 | PD-B2 |
| RS-PARAM-109 | Secret entropy test | 20 to 256 characters; 4000 millibits per character | CHK-6005 | Baseline | PD-B13 |
| RS-PARAM-110 | Bounded retries for Live and Reader reads | 3 retries within 20 ms | `live`, `reader` | FR-RDR-10 | PD-B14 |
| RS-PARAM-111 | State paths | `.plugness/state/plugness.db`, `.plugness/state/snapshots/<hex>.json`, `.plugness/state/snapshots/<hex>.origin.json`, `.plugness/state/applied.json`, `.plugness/state/backups/`, `.plugness/golden/<id>.json`, `.plugness/live/`, `.plugness/packs.lock` (refreshed only by the core operation `plugness pack lock`, ADR-040), `frontends.lock`, `.plugness/schema/` | fixed | FR-GLD-01 | Sourced |
| RS-PARAM-112 | Managed block markers | `<!-- plugness:begin -->` and `<!-- plugness:end -->` | generated files | Baseline; ADR-038 | Sourced |
| RS-PARAM-113 | Windows reserved names | `CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9` | `ProjectPath` | AC-WCL-6 (names `CON` and similar) | Sourced (example); list PROPOSED |
| RS-PARAM-114 | Trail event types | `session_start`, `session_end`, `decision`, `shield`, `check_result`, `state_transition`, `config_change`, `config_applied`, `approval_request`, `approval_decision`, `control`, `delegation`, `message`, `acceptance`, `write_intent`, `write_result`, `host_event`, `redaction`, `egress` (plus `cache_hit`) | fixed | Baseline | Sourced |
| RS-PARAM-116 | Fingerprint item `brief_hash` | `"sha256:" + hex(SHA-256(JCS({"template_hash": T, "values": V})))`, computed at start step 4 (IR-56) | Run Fingerprint | ADR-035 | Sourced (ADR-035) |
| RS-PARAM-117 | Host identifiers | `claude`, `codex` (in commands, files, and `Project.spec.requires.hosts`) | CLI, generated files, `requires.hosts` | ADR-038 | Sourced (ADR-038) |
| RS-PARAM-118 | `x-plugness-merge` values | `intersect`, `min`, `max`, `stricter`, `union` | schema annotation | ADR-034 | Sourced (ADR-034) |

Parameter requirement:

| ID | Requirement | Src / basis | Failure behavior | Verification |
| --- | --- | --- | --- | --- |
| RS-PARAM-115 | A default or limit of this catalog shall be defined once, in the core, and shall not be duplicated in a frontend. A frontend may carry pack values; it shall not carry a default for a field that the core fills (RS-ENV-12). | S-06 (safe defaults live in the core) | - | I. |

---

## 9 Coverage Statement

| Item | Count |
| --- | --- |
| Resource kinds specified at field level | 15 of 15 (14 kinds + `Extension`): Project, Blueprint, Policy, Shield, Brief, Check, Connector, Egress, Routes, Budget, Operations, Knowledge, Cache, Watch, Extension |
| Field-table rows (one RS ID per row, 10-column tables of Section 3) | 272 |
| Other RS requirements | 269: envelope 15 (RS-ENV), common types 24 (RS-TYPE), Live Schema 11 (RS-LIVE), parameters 118 (RS-PARAM), pack contents 11 (RS-PACK), kind-level and match-grammar requirements 90 |
| Total distinct `RS-*` requirement IDs | 541 |
| Distinct `IR-*` requirement IDs | 63 (IR-01 to IR-63) |
| Distinct `CHK-*` requirement IDs (6001 to 6025, 7001 to 7013, 8001 to 8003) | 41 |
| Semantic checks PLG-6001..6010 (sourced) / added PLG-6011..6025 (PROPOSED) | 10 / 15 |
| Error codes in the catalog (Section 7.6), all ranges | 128 (14 in 1xxx, 9 in 2xxx, 23 in 3xxx, 5 in 4xxx, 8 in 5xxx, 25 in 6xxx, 10 in 7xxx, 13 in 8xxx, 21 in 9xxx) |
| Field rows tagged `PROPOSED[Pn]` (the field, or an aspect of it, is not stated in a source) | 177 of 272 |
| Distinct proposal tags `P1`..`P123` | 123 |
| Numbers tagged `[PD-B1]`..`[PD-B14]` (all provisional defaults, ADR-028) | 14 |
| Parameter catalog rows | 118 (RS-PARAM-01 to RS-PARAM-118) |

Coverage against the requested scope:

| Requested content | Where |
| --- | --- |
| 1 IR document, origin variants, sidecar | Section 1 |
| 2 Envelope and naming | Section 2 |
| 3 Fields of the 14 kinds and Extension; Policy match grammar; Check, Budget, Operations, Routes, Egress, Shield, Connector (five types), Knowledge, Cache, Watch | Section 3 |
| 4 Canonicalization, snapshot ID, Fingerprint input | Section 4 |
| 5 Merge and limits at the IR level | Section 5 |
| 6 Live Schema annotations and the list of Live-changeable fields | Section 6 |
| 7 Semantic check catalog, capability check, plan structure, pinning, error catalog | Section 7 |
| 8 Parameter catalog | Section 8 |
| 9 Pack contents at IR level (ADR-041) | Section 3.16 |

---

## 10 Issues Found

Disposition (2026-11-05, ADR-044): every issue below is closed. The resolution stated in its row is adopted, and the text of this annex already reflects it. Numeric `[PD-B*]` tags are provisional defaults (ADR-028). Items tagged `[UNVERIFIED:G0-nn]` are gates (ADR-045).

### 10.1 Conflicts and ambiguities in the sources

| ID | Issue | Resolution in this annex | Disposition |
| --- | --- | --- | --- |
| ISS-B-01 | FR-IR-01 lists `origin` among the IR contents ("per-value origin data") and the task statement lists it as a top-level field; the original design text places `origin` inside each resource entry. | `origin` is a member of each resource entry (Section 1.2). There is no top-level `origin`. FR-IR-01 is read as "per-resource origin". | Closed (ADR-044). |
| ISS-B-02 | The original design text says the snapshot ID hashes source files, referenced files, schema version, and resolver version, while FR-IR-05 defines it as the hash of the canonical `resources` only. | The annex follows FR-IR-05. Schema and resolver versions appear only in the Fingerprint (AC-FPR-2). Consequence: an unchanged `resources` array produced by a new resolver has the same ID. The ID does not include `irVersion`. | Closed (ADR-044). |
| ISS-B-03 | AC-WEB-4 and PLG-6010 need an `Egress` reference from a Blueprint; the original design text has no such field. | Added `Blueprint.spec.egress` (RS-BLUEPRINT-16). The field name is accepted. Decision: ADR-020. | Closed (ADR-020). |
| ISS-B-04 | The original design text describes `control.allow` as "the subjects that are allowed to issue Agent Control commands" but its default is the list of five command names; AC-CTL-7 checks the issuer against it. | `allow` lists commands; `issuers` lists principals (RS-PROJECT-41, 42). Decision: ADR-019. | Closed (ADR-019). |
| ISS-B-05 | The original design text describes `links` as a `from -> to` allow list inside a Blueprint. A Blueprint can only be the caller of its own links. | `links.allow[]` holds `to`; `from` is the declaring Blueprint. Call chains at run time use Handles (AC-LNK-2). No Blueprint declares a link for another. | Closed (ADR-044). |
| ISS-B-06 | `Blueprint.policy` is a name list; the rule for combining several Policies is not stated. | Concatenation in list order after `limits.deny_rules` (RS-POLICY-29). The alternative "strictest of each Policy" would deny everything and is not used. | Closed (ADR-044). |
| ISS-B-07 | AC-KIX-2 says search parameters are fixed in the Blueprint; the original design text puts "search parameters" in `Knowledge`. | Parameters are in `Knowledge.spec.search`; the immutable Blueprint reference fixes them for the session (RS-KNOWLEDGE-09). | Closed (ADR-044). |
| ISS-B-08 | Path matching on Windows must be case-insensitive for deny rules to be safe; NFR-PORT-01 wants the same results on both platforms. | Platform rule in RS-POLICY-16. The same rule list can decide differently for paths that differ only in case. A conformance vector whose paths differ only in case carries an expected result per platform. | Closed (ADR-044). |
| ISS-B-09 | The `plan` example in the original design text reports that rule `npm-test` is shadowed by `git-readonly`. By the grammar of Section 3.3 `git-readonly` matches only `git` commands, so it does not shadow `npm-test`. | CHK-6003 follows the grammar (Section 7.3). The example is treated as illustrative. | Closed (ADR-044). |
| ISS-B-10 | PLG-6001 says "read-only Fence and a write-required effect" but the sources do not define the effect. | Defined as a write-class tool in `tools` (CHK-6001). Effects introduced by `rules` shorthand are not separate in the IR. | Closed (ADR-044). |
| ISS-B-11 | `Project.requires` and `Blueprint.requires` keys other than `egress` and `hosts` are not defined. | Added `fence` and `policy` (RS-PROJECT-16, 17). The key set is `egress`, `fence`, `policy`, `hosts`. | Closed (ADR-044). |
| ISS-B-12 | The Brief instance (`brief.yaml`) is a run argument and is not part of the snapshot or of the Fingerprint item list (AC-FPR-1, 2), though it defines the task. | Brief instances are validated but not hashed into the snapshot (RS-BRIEF-13). The Fingerprint gets the item `brief_hash` (Section 4.7, IR-56). Decision: ADR-035. | Closed (ADR-035). |
| ISS-B-13 | `Policy.rules[].tool` is an exact name; there is no "all tools" rule. | Not needed because the default is deny; class-level rules of the ontology frontend are grounded per Blueprint (FR-ONT-09). | Closed (ADR-044). |
| ISS-B-14 | `Check.auto_accept` is "recorded as a delegated operating policy", but `Operations.dispatch.policies` is the only place for such policies in the kind list. | `Check.spec.auto_accept` stays in `Check`; the acceptance record in the Trail names the Check as policy source. | Closed (ADR-044). |
| ISS-B-15 | Appendix C assigns PLG-3xxx to "frontend (surface); core (IR schema)", so both emit codes in the same range. | Section 7.6.3 lists one code per condition and names `F` and `C` as emitters. Shared use is accepted. | Closed (ADR-044). |

### 10.2 Items that depend on unverified external facts

These items are gates (ADR-045). Each has a closure plan in `docs/design/SRS.md` Appendix B.2 and a spike test in Annex F. The tags stay.

| ID | Item | Tag | Disposition |
| --- | --- | --- | --- |
| ISS-B-16 | Names of host built-in tools (`WRITE_TOOLS`, `SHELL_TOOLS`) and the tool input fields that hold a command, a path, or a URL. | [UNVERIFIED:G0-01, G0-05] | Gate (ADR-045). |
| ISS-B-17 | Hook timeout of the host (PLG-7006) and hook output behavior. | [UNVERIFIED:G0-01] | Gate (ADR-045). |
| ISS-B-18 | Model names and reasoning-effort names in `Project.classes{}`; whether the host accepts a model change at runtime (class approval grade, P2). | [UNVERIFIED:G0-03, G0-05] | Gate (ADR-045). |
| ISS-B-19 | Instruction size limit of Codex and its measurement (PLG-7009). | [UNVERIFIED:G0-06] | Gate (ADR-045). |
| ISS-B-20 | MCP transports other than standard I/O for the `mcp` connector. | [UNVERIFIED:G0-11] | Gate (ADR-045). |
| ISS-B-21 | Whether a Codex built-in tool can be intercepted before the call; this decides which Policy rules apply at P1 and which at P2 (RS-LIVE-10). | [UNVERIFIED:G0-05] | Gate (ADR-045). |

### 10.3 Design choices (accepted)

| ID | Choice | Disposition |
| --- | --- | --- |
| ISS-B-22 | IR carries Duration, money, and path values in canonical string forms, and the core normalizes them (Section 4.2). The original design text examples write money as `2.00`; the IR form is the string `"2"`. Conformance `expected.ir.json` files must use the IR forms. | Closed (ADR-044). |
| ISS-B-23 | `instructions`, price tables, Brief templates, and Check schemas are inlined in the IR. A `file://` surface reference is resolved by the frontend, and the file is listed in `inputs`. The alternative (content hash references) keeps the IR small but needs a content store in the golden image and is not used. | Closed (ADR-044). |
| ISS-B-24 | `metadata.description` is not carried in the IR; `convert` loses descriptions (FR-CNV-03 allows a comment). | Closed (ADR-044). |
| ISS-B-25 | `Extension.type` has six values (`scanner` and `classifier` are separate), while the original design text and FR-OPS-06 name five types with "scanner/classifier" as one. | Closed (ADR-044). |
| ISS-B-26 | Pack contents (class values, rule sets of `code-worker`, `reviewer`, `net-closed`, `shield-basic`) were not specified in the sources. Annex B now owns the neutral table (Section 3.16, RS-PACK-01 to RS-PACK-11); Annexes D1 and D2 are derived from it and shall equal it. The differences between D1 and D2 were reconciled in 3.16.1. | Closed (ADR-041). |
| ISS-B-27 | The Blueprint hash definition (Section 4.6) is the author's. AC-BPT-2 and AC-RCH-1 depend on it. | Closed (ADR-044). |
| ISS-B-28 | Singleton rules (exactly one `Project`; at most one `Operations`, one `Watch`) are the author's (IR-11, CHK-6022). | Closed (ADR-044). |

### 10.4 Provisional defaults (numeric tags)

Each value is a provisional default (ADR-028) and is implemented as stated. A measured value replaces it after the measurements of the verification annex.

| ID | Item | Provisional default | Section |
| --- | --- | --- | --- |
| PD-B1 | IR size, resource count, depth, input count | 8 MiB, 2048, 32, 4096 | IR-12 |
| PD-B2 | Maximum `ProjectPath` length | 240 | RS-TYPE-09 |
| PD-B3 | Size defaults: instructions, Brief template, input and result byte limits, default MIME list | 64 KiB, 64 KiB, 1 MiB | 3.2, 3.4, 3.5, 3.7 |
| PD-B4 | Condition limits | depth 8, 256 nodes, 64 tokens, 1024 rules | RS-POLICY-25 |
| PD-B5 | Timeouts and row limits: check command, connector, `max_rows` | 5 m, 30 s, 100 | 3.6, 3.7 |
| PD-B6 | Egress size limits | 10 MiB response, 1 MiB request | 3.8 |
| PD-B7 | Hub queue limit and payload limit | 1000, 64 KiB | 3.9 |
| PD-B8 | Budget `waiting_timeout` | 1 h | 3.10. Decision: ADR-079. |
| PD-B9 | Operations and scaler defaults | see RS-PARAM-80..89 | 3.11 |
| PD-B10 | Knowledge chunking and search defaults | see RS-PARAM-91..93 | 3.12 |
| PD-B11 | Cache `ttl` and `max_entries` | 1 h, 10000 | 3.13. Decision: ADR-078. |
| PD-B12 | Watch export interval and alarm window | 1 m, 5 m | 3.14 |
| PD-B13 | Secret entropy threshold and length window | 4000 millibits, 20 to 256 | CHK-6005 |
| PD-B14 | Number of bounded retries for Live and Reader reads | 3 retries within 20 ms | RS-PARAM-110 |

*End of Annex B.*
