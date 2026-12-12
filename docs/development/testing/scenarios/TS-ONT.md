# Test Scenarios: Ontology Frontend and Parity (area ONT)

| Item | Value |
| --- | --- |
| Part of | `Test-Scenarios.md` (PLG-TSC-001), area part ONT |
| Cases | `cases/TC-ONT.md` |
| Feature set | Ontology frontend `plugness-onto` (executable `plugness-frontend-onto`) and its parity with the YAML frontend |
| Requirement families | `FR-ONT-01` to `FR-ONT-15`, `FR-CNV-04`, `FR-CNV-05`, and the detailed requirements `OF-SYN`, `OF-IMP`, `OF-VOC`, `OF-SHP`, `OF-INF`, `OF-ORD`, `OF-GRD`, `OF-PRJ`, `OF-INV`, `OF-QRY`, `OF-PRF`, `OF-DET`, `OF-CNV`, `OF-PAR`, `OF-FEP`, `OF-DGN`, `OF-TST` |
| Annexes used | B (kinds, pack table, types, error catalog), C (frontend protocol, CLI), D1 (YAML side), D2 (ontology frontend), F (scenarios and parity vectors) |
| Decisions used as oracle | ADR-014 (fixed inference profile), ADR-015 (rule order), ADR-027 (order kept, warning PLG-5207) |

Read `Test-Scenarios.md` Sections 1 to 6 first. The 29 scenarios below each test one idea. Their cases, with concrete data, are in `cases/TC-ONT.md` under the heading of the same scenario ID. Short names (H, FX-MP, FX-BP, FX-ACME, V, C, Y) are defined at the start of that file. The trace, gate, and case range of each scenario are taken from its cases.

The gates that apply: `GATE G0-15` (RDF, SHACL, SPARQL libraries: plan A adopt libraries, plan B in-house SHACL subset and query layer), `GATE G0-16` (blank-node canonicalization: plan A standard library, plan B structural sort), `GATE G0-17` (Turtle line numbers: plan A parser spans, plan B pre-scan), `GATE G0-01` (host tool names), `GATE G0-03` (class model names). Where the plans differ in what can be checked, a separate case exists per plan (scenarios TS-ONT-24 and TS-ONT-25); the cases of the other scenarios check behavior that is the same under every plan.

### TS-ONT-01 Entry file, layout, Turtle syntax, and encoding

| Field | Value |
| --- | --- |
| ID | TS-ONT-01 |
| Title | Entry file, layout, Turtle syntax, and encoding |
| Objective | Shows that the entry file, the auto-load folder, and the Turtle 1.1 syntax rule are applied, and that bad syntax or bytes stop the run with the right code. |
| Feature set and components | ONT: `onto-graph` (S1, S2, S2b, S2c), `plugness-frontend-onto` |
| Trace | FR-ONT-01, OF-SYN-03, OF-PRJ-01, OF-PRJ-03, OF-SYN-01, PLG-1001, FR-ONT-14, PLG-2101, OF-SYN-04, OF-SYN-05, OF-IMP-13, PLG-1301, PLG-1004, OF-SYN-13, OF-DET-01, OF-SYN-11, PLG-2007 |
| Test conditions | TCOND-ONT-01 Entry file found, missing, or syntactically wrong<br>TCOND-ONT-02 Turtle 1.2 constructs are refused<br>TCOND-ONT-03 Folder depth 4 loads, depth 5 does not<br>TCOND-ONT-04 BOM, CRLF, invalid UTF-8 |
| Coverage items | Codes PLG-1001, PLG-1004, PLG-1301, PLG-2007, PLG-2101; depth 4 and 5; BOM and CRLF variants |
| Technique | Requirements-based testing; syntax testing; boundary value analysis; equivalence partitioning; error guessing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Empty root directory; fixtures FX-MP, FX-BP. |
| Scenario flow | Write the project files, run V or C, read diagnostics and IR. |
| Pass criteria | Every expected code and IR member of the cases is observed; the stage stops after errors. |
| Gate | none |
| Cases | TC-ONT-001 to TC-ONT-008 |

### TS-ONT-02 Input limits at their boundaries

| Field | Value |
| --- | --- |
| ID | TS-ONT-02 |
| Title | Input limits at their boundaries |
| Objective | Shows that every input limit of the reader is enforced exactly at its boundary and reported with the limit name, the value, and the limit. |
| Feature set and components | ONT: `onto-graph` (S1, S2, S2b, S2c), `plugness-frontend-onto` |
| Trace | OF-SYN-07, NFR-SEC-03, FR-ONT-02, PLG-1005, PLG-2006 |
| Test conditions | TCOND-ONT-05 File size 4194304 / 4194305<br>TCOND-ONT-06 Total size, file count<br>TCOND-ONT-07 Triples and blank nodes<br>TCOND-ONT-08 Literal and IRI size, list length, nesting depth |
| Coverage items | Boundary pairs for: file bytes, total bytes, file count, triples, blank nodes, literal bytes, IRI bytes, list length, nesting |
| Technique | Boundary value analysis |
| Quality characteristic | Security; reliability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Generators for padded files and triples (TRIPLES(n)). |
| Scenario flow | Generate input at the limit and one beyond; compile. |
| Pass criteria | The value on the limit compiles; the value beyond gives PLG-1005 or PLG-2006 with the limit name, value, and limit. |
| Gate | none |
| Cases | TC-ONT-009 to TC-ONT-014 |

### TS-ONT-03 Path safety, no network, no side effects

| Field | Value |
| --- | --- |
| ID | TS-ONT-03 |
| Title | Path safety, no network, no side effects |
| Objective | Shows that the frontend cannot read outside the root, cannot reach the network, writes nothing, and is not a dependency of the core. |
| Feature set and components | ONT: `onto-graph` (S1, S2, S2b, S2c), `plugness-frontend-onto` |
| Trace | OF-SYN-06, OF-SYN-02, FR-ONT-02, NFR-SEC-03, PLG-1002, PLG-1006, PLG-1007, PLG-1003, CON-4, OF-FEP-12, OF-FEP-14, OF-DET-04, FR-FEP-07, OF-INF-14, FR-ONT-15 |
| Test conditions | TCOND-ONT-09 Path escape, link escape, reserved names, path length, link cycle<br>TCOND-ONT-10 No network, no writes, restricted environment<br>TCOND-ONT-11 No inference code in the core |
| Coverage items | Codes PLG-1002, PLG-1003, PLG-1006, PLG-1007; path length 240 / 241; network attempt count 0; dependency list |
| Technique | Error guessing; fault injection; boundary value analysis; inspection |
| Quality characteristic | Security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Sandbox with a socket counter; read-only mount; link and junction creation rights. |
| Scenario flow | Create hostile paths and environments, run V or C, inspect the dependency list. |
| Pass criteria | Hostile paths give the codes; the sandbox counter is 0; no file is written; no onto crate is in the core. |
| Gate | none |
| Cases | TC-ONT-015 to TC-ONT-021 |

### TS-ONT-04 Imports, local catalog, and JSON-LD

| Field | Value |
| --- | --- |
| ID | TS-ONT-04 |
| Title | Imports, local catalog, and JSON-LD |
| Objective | Shows that imports resolve only through the local catalog and that remote targets, hostile XML, and unsafe JSON-LD are refused. |
| Feature set and components | ONT: `onto-graph` (S1, S2, S2b, S2c), `plugness-frontend-onto` |
| Trace | OF-IMP-01, FR-ONT-02, PLG-1402, OF-IMP-14, OF-IMP-02, CON-4, NFR-SEC-03, PLG-1401, PLG-1002, OF-IMP-03, PLG-2102, OF-VOC-01, OF-IMP-04, PLG-2006, OF-SYN-12, FR-ONT-01, PLG-2103, PLG-2101 |
| Test conditions | TCOND-ONT-12 Import not in catalog<br>TCOND-ONT-13 Catalog maps to local file; catalog hazards<br>TCOND-ONT-14 Cycles and depth<br>TCOND-ONT-15 JSON-LD context rules |
| Coverage items | Codes PLG-1401, PLG-1402, PLG-2102, PLG-2103, PLG-1002, PLG-2006 (depth 8 / 9); G0-15 plans for JSON-LD |
| Technique | Error guessing; syntax testing; boundary value analysis; metamorphic testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Project catalog files; a network attempt counter. |
| Scenario flow | Write catalogs and imports, run V or C, count network attempts. |
| Pass criteria | Every remote or malformed reference gives its code, no network call is made, valid local imports load once. |
| Gate | GATE G0-15 |
| Cases | TC-ONT-022 to TC-ONT-029 |

### TS-ONT-05 Resource identity, blank nodes, and literals

| Field | Value |
| --- | --- |
| ID | TS-ONT-05 |
| Title | Resource identity, blank nodes, and literals |
| Objective | Shows how a node becomes a resource (name rules, multi-kind nodes), how blank nodes are limited to value objects, and how literals are typed. |
| Feature set and components | ONT: `onto-graph` (S1, S2, S2b, S2c), `plugness-frontend-onto` |
| Trace | OF-SYN-08, FR-ONT-04, PLG-3108, OF-PRJ-04, FR-ONT-05, PLG-3109, OF-SYN-09, PLG-3202, PLG-3207, OF-DGN-09, PLG-3211, PLG-3208, OF-SYN-10, OF-PRJ-05, OF-DET-05, PLG-3106, PLG-3107, PLG-3111, PLG-3210, PLG-4001 |
| Test conditions | TCOND-ONT-16 Name derivation N2 to N5 and the `__` suffix<br>TCOND-ONT-17 Duplicate kind and name<br>TCOND-ONT-18 Blank node rules B1 to B5<br>TCOND-ONT-19 Literal rules L1 to L6<br>TCOND-ONT-20 Identifier sources of Tool, Rule |
| Coverage items | Rules N1 to N7, B1 to B5, L1 to L6; codes PLG-3106, PLG-3107, PLG-3108, PLG-3109, PLG-3111, PLG-3202, PLG-3207, PLG-3208, PLG-3210, PLG-3211; 2^53-1 boundary |
| Technique | Equivalence partitioning; decision table testing; boundary value analysis |
| Quality characteristic | Functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture FX-MP. |
| Scenario flow | Write nodes and literals, run V or C, compare the IR or the code. |
| Pass criteria | Each rule has a positive and a negative observation with the stated code. |
| Gate | none |
| Cases | TC-ONT-030 to TC-ONT-039 |

### TS-ONT-06 Vocabulary modules, term rules, and completeness

| Field | Value |
| --- | --- |
| ID | TS-ONT-06 |
| Title | Vocabulary modules, term rules, and completeness |
| Objective | Shows that the vocabulary is complete, unambiguous, and well formed, and that unknown terms, list and set misuse, and name references behave as stated. |
| Feature set and components | ONT: `onto-shacl` (S3, S5b), `onto-graph` (S4) |
| Trace | OF-VOC-01, OF-VOC-10, FR-ONT-03, PLG-3209, OF-VOC-12, OF-SHP-06, OF-DGN-06, FR-ONT-04, PLG-3104, PLG-3204, OF-VOC-04, PLG-3106, PLG-3205, OF-VOC-05, FR-ONT-05, PLG-3110, OF-VOC-06, PLG-3114, OF-VOC-07, OF-VOC-08, OF-VOC-09, PLG-3107, OF-VOC-11, OF-PRJ-13, OF-VOC-16, PLG-4001, PLG-4002, OF-VOC-02, OF-VOC-03, OF-VOC-14, OF-VOC-15, OF-TST-15, OF-VOC-13, OF-FEP-06, OF-PAR-02, OF-PAR-03, VT-PAR-11 |
| Test conditions | TCOND-ONT-21 Modules load; plg-tools optional<br>TCOND-ONT-22 Unknown term hints, namespace tolerance<br>TCOND-ONT-23 Lists, entries, empty-set marker<br>TCOND-ONT-24 Taxonomy and condition vocabulary<br>TCOND-ONT-25 Name references; completeness of field rows |
| Coverage items | Codes PLG-3104, PLG-3110, PLG-3114, PLG-3204, PLG-3205, PLG-3209, PLG-4001, PLG-4002; 5 modules; 272 field rows; 15 schemas |
| Technique | Requirements-based testing; equivalence partitioning; decision table testing; combinatorial testing (each-choice) |
| Quality characteristic | Functional suitability; maintainability |
| Level and mode | Integration and unit; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Embedded modules; core JSON Schemas. |
| Scenario flow | Compile small graphs; run the generated completeness test. |
| Pass criteria | Every term rule is observed with its code; the completeness test is empty of gaps. |
| Gate | none |
| Cases | TC-ONT-040 to TC-ONT-051 |

### TS-ONT-07 Shape violations and their codes

| Field | Value |
| --- | --- |
| ID | TS-ONT-07 |
| Title | Shape violations and their codes |
| Objective | Shows that each SHACL constraint class produces its code, that stage S3 runs first, and that the shapes cannot be weakened. |
| Feature set and components | ONT: `onto-shacl` (S3, S5b), `onto-graph` (S4) |
| Trace | OF-SYN-01, OF-SHP-01, OF-SHP-08, FR-ONT-04, PLG-3105, OF-SHP-04, OF-SHP-03, PLG-3201, OF-SHP-11, PLG-3106, PLG-3107, OF-PRJ-06, PLG-3111, PLG-3114, OF-SHP-05, PLG-3115, OF-PRJ-01, PLG-3113, OF-SHP-06, OF-SHP-12, PLG-3104, PLG-3110, OF-SHP-10, OF-ORD-06, PLG-3213, PLG-3214, OF-SHP-02, FR-ONT-07, PLG-5202, OF-SHP-09, ADR-058, ADR-059 |
| Test conditions | TCOND-ONT-26 Stage order S3 before S4<br>TCOND-ONT-27 One case per code 3105, 3106, 3107, 3111, 3113, 3114, 3115, 3201<br>TCOND-ONT-28 Closed shapes, duplicates, ordered-list shapes<br>TCOND-ONT-29 Unsupported SHACL components<br>TCOND-ONT-30 Shipped shapes immutable; ops-kind shapes |
| Coverage items | Codes PLG-3104, 3105, 3106, 3107, 3110, 3111, 3113, 3114, 3115, 3201, 3213, 3214, 5202; maxTurns 0/1/10000/10001; ports 0/1/65535/65536; Project count 0/1/2 |
| Technique | Decision table testing; boundary value analysis; equivalence partitioning |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixtures FX-MP, FX-BP. |
| Scenario flow | Add one violation at a time, run V, read codes. |
| Pass criteria | Each violation gives exactly its code; boundary values on the inside pass; warnings do not stop the run. |
| Gate | GATE G0-15 |
| Cases | TC-ONT-052 to TC-ONT-065 |

### TS-ONT-08 Reference resolution

| Field | Value |
| --- | --- |
| ID | TS-ONT-08 |
| Title | Reference resolution |
| Objective | Shows that references are resolved at stage S4 with the right codes for absent nodes, wrong roles, and undeclared Domains. |
| Feature set and components | ONT: `onto-shacl` (S3, S5b), `onto-graph` (S4) |
| Trace | OF-SHP-07, FR-ONT-04, PLG-4001, PLG-4003, OF-PRJ-15, PLG-4004, PLG-4002 |
| Test conditions | TCOND-ONT-31 Absent node with candidates<br>TCOND-ONT-32 Node of another role<br>TCOND-ONT-33 Undeclared Domain; unknown selector Blueprint |
| Coverage items | Codes PLG-4001, PLG-4003, PLG-4004 |
| Technique | Equivalence partitioning |
| Quality characteristic | Functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture FX-BP. |
| Scenario flow | Add a bad reference, run V. |
| Pass criteria | All unresolved references of the stage are reported with the stated codes. |
| Gate | none |
| Cases | TC-ONT-066 to TC-ONT-068 |

### TS-ONT-09 Packs, layers, merge modes, and the run layer

| Field | Value |
| --- | --- |
| ID | TS-ONT-09 |
| Title | Packs, layers, merge modes, and the run layer |
| Objective | Shows how packs, fragments, layers, merge modes, and the run layer combine, and that conflicts are never resolved by file order. |
| Feature set and components | ONT: `onto-graph` (S1, S2, S2b, S2c), `plugness-frontend-onto` |
| Trace | OF-IMP-05, FR-ONT-05, PLG-1101, PLG-1102, PLG-1103, OF-IMP-09, FR-YML-08, OF-IMP-10, PLG-5001, OF-IMP-11, OF-IMP-13, FR-IR-09, PLG-3201, OF-IMP-12, PLG-3101, PLG-3104, OF-IMP-07, OF-PRF-08, OF-IMP-08, PLG-3109, PLG-3212, OF-IMP-06, OF-IMP-14, OF-PRF-04, RS-PACK-10, PLG-1201 |
| Test conditions | TCOND-ONT-34 Pack reference errors<br>TCOND-ONT-35 Layer ranks and pack order<br>TCOND-ONT-36 Append, Prepend, list versus set<br>TCOND-ONT-37 Same-layer conflict<br>TCOND-ONT-38 --set, fragments, standalone resources, lock drift |
| Coverage items | Codes PLG-1101, 1102, 1103, 1201, 3101, 3104, 3109, 3201, 3212, 5001; layers pack, project, run |
| Technique | Decision table testing; requirements-based testing; metamorphic testing |
| Quality characteristic | Functional suitability; reliability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Embedded profiles; fixture FX-MP. |
| Scenario flow | Compile projects with packs and overrides; swap file order. |
| Pass criteria | Origins show the winning layer; conflicts give PLG-3201 independent of file order; the lock is never written. |
| Gate | GATE G0-01 |
| Cases | TC-ONT-069 to TC-ONT-077 |

### TS-ONT-10 Fixed inference rules R1 to R23b, positive and near-miss

| Field | Value |
| --- | --- |
| ID | TS-ONT-10 |
| Title | Fixed inference rules R1 to R23b, positive and near-miss |
| Objective | Shows each of the 27 rule forms firing on a positive input and not firing on a near miss. |
| Feature set and components | ONT: `onto-infer` (S5a), `onto-graph` |
| Trace | OF-INF-01, OF-INF-03, OF-TST-02, FR-ONT-06, OF-INF-06, OF-PRJ-08, OF-ORD-03, OF-GRD-10, OF-INF-02, OF-INF-13, ADR-014 |
| Test conditions | TCOND-ONT-39 R1 to R7 (RDFS and transitive)<br>TCOND-ONT-40 R8 to R15 (tool and Blueprint facts)<br>TCOND-ONT-41 R16 to R20 (reach and domains)<br>TCOND-ONT-42 R21 to R23b (policy facts)<br>TCOND-ONT-43 Rule inventory |
| Coverage items | Rule forms R1..R16, R17a, R17b, R18a, R18b, R19..R21, R22a, R22b, R23a, R23b; one positive and one near-miss each |
| Technique | Decision testing; equivalence partitioning; inspection |
| Quality characteristic | Functional suitability |
| Level and mode | Unit |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Inference unit harness `infer(graph)`. |
| Scenario flow | Infer small graphs and compare the inferred set and derivations. |
| Pass criteria | Each rule yields exactly the stated triples and no others. |
| Gate | none |
| Cases | TC-ONT-078 to TC-ONT-088 |

### TS-ONT-11 Fixed point, bounds, conflicts, and confluence

| Field | Value |
| --- | --- |
| ID | TS-ONT-11 |
| Title | Fixed point, bounds, conflicts, and confluence |
| Objective | Shows termination, bounds, order independence, the first-derivation rule, the kind-class guard, and the single-value conflict. |
| Feature set and components | ONT: `onto-infer` (S5a), `onto-graph` |
| Trace | OF-INF-03, OF-INF-08, FR-ONT-08, OF-INF-04, FR-ONT-06, PLG-5201, PLG-2006, OF-INF-05, FR-ONT-07, PLG-5204, OF-INF-12, PLG-5203, OF-INF-11, OF-TST-04, VT-PAR-09, OF-INF-10, OF-INF-16, FR-ONT-15, FR-ONT-13 |
| Test conditions | TCOND-ONT-44 First derivation wins in rule order<br>TCOND-ONT-45 Round and triple bounds<br>TCOND-ONT-46 R5 and R6 never type a kind class<br>TCOND-ONT-47 Single-valued conflict<br>TCOND-ONT-48 Confluence and monotonicity |
| Coverage items | Codes PLG-5201, PLG-2006 (998991 / 1000405 inferred), PLG-5203, PLG-5204; 1000 random graphs |
| Technique | Decision testing; boundary value analysis; fault injection; random testing |
| Quality characteristic | Reliability; security |
| Level and mode | Unit and integration |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (timing cases: ENV-5) |
| Preconditions | Test seam for the round limit; property-test harness. |
| Scenario flow | Run inference on bounded, conflicting, and random graphs. |
| Pass criteria | Bounds give the stated codes; results are equal for all rule orders; no resource is created by inference. |
| Gate | none |
| Cases | TC-ONT-089 to TC-ONT-095 |

### TS-ONT-12 Unsupported constructs by position

| Field | Value |
| --- | --- |
| ID | TS-ONT-12 |
| Title | Unsupported constructs by position |
| Objective | Shows that an unsupported construct is an error in an authoritative position and a warning elsewhere, and is never ignored silently. |
| Feature set and components | ONT: `onto-infer` (S5a), `onto-graph` |
| Trace | OF-INF-07, FR-ONT-07, ADR-014, PLG-5202, PLG-5206, OF-INF-06 |
| Test conditions | TCOND-ONT-49 Target position<br>TCOND-ONT-50 Vocabulary position<br>TCOND-ONT-51 Reach of the authoritative set<br>TCOND-ONT-52 All listed constructs in both positions |
| Coverage items | Codes PLG-5202, PLG-5206; 25 constructs x 2 positions; 5 placements |
| Technique | Error guessing; equivalence partitioning; combinatorial testing (each-choice) |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture FX-BP. |
| Scenario flow | Place each construct in each position and run V. |
| Pass criteria | Authoritative positions give PLG-5202 and no IR; other positions give PLG-5206 and an IR. |
| Gate | none |
| Cases | TC-ONT-096 to TC-ONT-100 |

### TS-ONT-13 Origin entries, derivations, and explain

| Field | Value |
| --- | --- |
| ID | TS-ONT-13 |
| Title | Origin entries, derivations, and explain |
| Objective | Shows that every IR value has an origin, that inferred values carry their derivation, and that explain prints the chain. |
| Feature set and components | ONT: `onto-project` (S5d), `plugness-frontend-onto`; YAML frontend `plugness-iac` as the comparison |
| Trace | OF-PRJ-11, OF-DGN-04, FR-ONT-08, OF-PRJ-12, OF-PRJ-08, OF-INF-09, PLG-3112, OF-INF-08, OF-INF-15, FR-ONT-12, PLG-3104 |
| Test conditions | TCOND-ONT-53 Asserted origin members<br>TCOND-ONT-54 Key path forms<br>TCOND-ONT-55 Derived level and maximum rule<br>TCOND-ONT-56 Derivation format<br>TCOND-ONT-57 explain output |
| Coverage items | Origin members layer, source, subject, keyPath, line, derivation; key path forms; rule R15 |
| Technique | Requirements-based testing; decision table testing |
| Quality characteristic | Functional suitability; usability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixtures with known line numbers. |
| Scenario flow | Compile, read `origin`, run explain. |
| Pass criteria | Origin entries and derivations equal the stated values; explain ends at the asserted triple. |
| Gate | GATE G0-17 |
| Cases | TC-ONT-101 to TC-ONT-105 |

### TS-ONT-14 Policy rule ordering

| Field | Value |
| --- | --- |
| ID | TS-ONT-14 |
| Title | Policy rule ordering |
| Objective | Shows that the order of unordered rules is fully determined by priority, strictness, specificity, rule IRI, and tool name, and that PLG-5207 makes strictness-only ordering visible. |
| Feature set and components | ONT: `onto-infer`, `onto-ground` (S5c) |
| Trace | OF-ORD-01, OF-ORD-03, FR-ONT-10, ADR-015, CHK-6003, OF-ORD-02, PLG-3106, PLG-3107, OF-ORD-04, OF-ORD-05, OF-ORD-06, PLG-3214, OF-ORD-07, FR-IR-09, CI-24, OF-ORD-10, ADR-027, PLG-5207, OF-ORD-08, FR-ONT-12, OF-ORD-09, B13, OF-TST-05, OF-TST-16 |
| Test conditions | TCOND-ONT-58 Strictness, priority, specificity, IRI, tool name keys<br>TCOND-ONT-59 Author lists keep their order<br>TCOND-ONT-60 No PLG-5003; warning PLG-5207 and its near misses<br>TCOND-ONT-61 Parity with YAML order |
| Coverage items | Codes PLG-3106, PLG-3107, PLG-3214, PLG-5207; priority -1000000 / 1000000 / 1000001; depth 0, 1, 2 and individual; ADR-015, ADR-027 |
| Technique | Requirements-based testing; boundary value analysis; decision table testing; mutation testing |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration and unit |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Policy fixture with Blueprint `ex:coder`. |
| Scenario flow | Add rules, compile, read the order and the diagnostics. |
| Pass criteria | The order equals the worked examples; PLG-5207 appears exactly in the stated situation. |
| Gate | none |
| Cases | TC-ONT-106 to TC-ONT-116 |

### TS-ONT-15 Class-level rule grounding

| Field | Value |
| --- | --- |
| ID | TS-ONT-15 |
| Title | Class-level rule grounding |
| Objective | Shows that class-level rules are grounded into concrete rules per Blueprint, shared Policy, and project deny list, with deterministic ids and names, de-duplication, and idempotence. |
| Feature set and components | ONT: `onto-infer`, `onto-ground` (S5c) |
| Trace | OF-GRD-01, OF-GRD-05, OF-GRD-08, FR-ONT-09, GLO 4.6.9, GLO 4.6.10, OF-GRD-02, OF-GRD-03, OF-ORD-06, OF-GRD-04, OF-PRF-10, PLG-3107, PLG-3109, OF-GRD-06, OF-GRD-07, FR-ONT-08, FR-CNV-02, OF-GRD-09, OF-GRD-10, OF-GRD-11, PLG-5205, OF-GRD-12 |
| Test conditions | TCOND-ONT-62 SendEmail example<br>TCOND-ONT-63 G2 shared and ordered Policies<br>TCOND-ONT-64 G3 deny rules<br>TCOND-ONT-65 Ids and names, hash forms<br>TCOND-ONT-66 De-duplication, scope, position, no default decision<br>TCOND-ONT-67 1024 rule limit |
| Coverage items | Rules G1, G2, G3; id length 64 / 65; name length 57 / 58; 1024 / 1025 rules; codes PLG-3107, PLG-3109, PLG-5205 |
| Technique | Scenario testing; boundary value analysis; metamorphic testing |
| Quality characteristic | Functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture FX-MP; `plg-tools`. |
| Scenario flow | Compile class-level rules and compare the grounded Policies. |
| Pass criteria | The grounded IR equals the stated rules, ids, and order; grounding changes nothing else. |
| Gate | GATE G0-01 |
| Cases | TC-ONT-117 to TC-ONT-127 |

### TS-ONT-16 Projection and parity: Project, Blueprint, Policy, Brief, Check

| Field | Value |
| --- | --- |
| ID | TS-ONT-16 |
| Title | Projection and parity: Project, Blueprint, Policy, Brief, Check |
| Objective | Shows that the five core kinds project to the same IR as their YAML form, with sorted sets, kept lists, no defaults, and the stated handling of files and identity. |
| Feature set and components | ONT: `onto-project` (S5d), `plugness-frontend-onto`; YAML frontend `plugness-iac` as the comparison |
| Trace | OF-PRJ-01, OF-PRJ-09, OF-PRJ-16, FR-ONT-05, FR-ONT-13, OF-PRJ-05, OF-PRJ-06, OF-VOC-09, PLG-3111, OF-PRJ-02, OF-PRJ-03, OF-PRJ-07, PLG-3105, OF-PRJ-10, PLG-1002, PLG-1004, PLG-3107, OF-PRJ-14, OF-PRJ-15, IR-02, CHK-6010, CHK-6015, CHK-6018, PLG-6010, PLG-6015, PLG-6018, ADR-071, ADR-050, PLG-6011 |
| Test conditions | TCOND-ONT-68 Project, Blueprint, Policy, Brief, Check parity<br>TCOND-ONT-69 Order and sorting<br>TCOND-ONT-70 No defaults; required empty sets<br>TCOND-ONT-71 instructionsFile; frontend identity; selector independence<br>TCOND-ONT-72 Core checks on ontology IR |
| Coverage items | Kinds Project, Blueprint, Policy, Brief, Check; set sorting; absent versus empty; file size 65536 / 65537 |
| Technique | Metamorphic testing (two notations); equivalence partitioning; boundary value analysis |
| Quality characteristic | Functional suitability; compatibility |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | A YAML and an ontology root per case. |
| Scenario flow | Compile both forms, compare resources and snapshot IDs. |
| Pass criteria | Resources and snapshot IDs are equal; the IR fragments equal the stated values. |
| Gate | none |
| Cases | TC-ONT-128 to TC-ONT-136 |

### TS-ONT-17 Projection and parity: Shield, Connector, Egress, Routes, Budget, Operations, Knowledge, Cache, Watch, Extension

| Field | Value |
| --- | --- |
| ID | TS-ONT-17 |
| Title | Projection and parity: Shield, Connector, Egress, Routes, Budget, Operations, Knowledge, Cache, Watch, Extension |
| Objective | Shows that the ten operations and information kinds project to the same IR as their YAML form. |
| Feature set and components | ONT: `onto-project` (S5d), `plugness-frontend-onto`; YAML frontend `plugness-iac` as the comparison |
| Trace | OF-PRJ-01, OF-PRJ-16, OF-VOC-05, FR-ONT-05, OF-PRJ-09, OF-PRJ-05, ADR-051, ADR-062, ADR-058, ADR-059, ADR-067 |
| Test conditions | TCOND-ONT-73 Shield, Egress<br>TCOND-ONT-74 Connector with tools<br>TCOND-ONT-75 Routes<br>TCOND-ONT-76 Budget, Operations<br>TCOND-ONT-77 Knowledge, Cache<br>TCOND-ONT-78 Watch, Extension |
| Coverage items | Kinds Shield, Connector, Egress, Routes, Budget, Operations, Knowledge, Cache, Watch, Extension |
| Technique | Metamorphic testing (two notations) |
| Quality characteristic | Functional suitability; compatibility |
| Level and mode | System; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | A YAML and an ontology root per case. |
| Scenario flow | Compile both forms, compare resources and snapshot IDs. |
| Pass criteria | Resources and snapshot IDs are equal. |
| Gate | none |
| Cases | TC-ONT-137 to TC-ONT-142 |

### TS-ONT-18 Shared scenarios and error-code parity

| Field | Value |
| --- | --- |
| ID | TS-ONT-18 |
| Title | Shared scenarios and error-code parity |
| Objective | Shows parity at corpus level: the 13 shared scenarios, equal error codes, and the expressibility of every field row. |
| Feature set and components | ONT: `onto-project` (S5d), `plugness-frontend-onto`; YAML frontend `plugness-iac` as the comparison |
| Trace | OF-PAR-01, OF-PRJ-16, FR-ONT-05, B13, VT-PAR-01, OF-PAR-04, NFR-DC-05, IR-51, VT-PAR-03, PLG-3104, PLG-3105, PLG-3108, OF-PAR-03, OF-PAR-06, OF-VOC-02, VT-PAR-11 |
| Test conditions | TCOND-ONT-79 Shared scenarios equal expected IR<br>TCOND-ONT-80 Equal error code multisets<br>TCOND-ONT-81 Row micro scenarios and random IR |
| Coverage items | 13 scenarios; 272 valid and 150 invalid micro scenarios; 200 random IR documents |
| Technique | Scenario testing; random testing; equivalence partitioning |
| Quality characteristic | Compatibility; maintainability |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Scenario corpus in both frontends. |
| Scenario flow | Compile both sources, build the parity matrix. |
| Pass criteria | Zero mismatches in the matrix. |
| Gate | none |
| Cases | TC-ONT-143 to TC-ONT-145 |

### TS-ONT-19 User invariants: the 13 shipped ones and project invariants

| Field | Value |
| --- | --- |
| ID | TS-ONT-19 |
| Title | User invariants: the 13 shipped ones and project invariants |
| Objective | Shows that the 13 shipped invariants and project invariants are enforced as compile errors that name the node, and that they cannot change the graph. |
| Feature set and components | ONT: `onto-query`, `plugness-onto` |
| Trace | OF-INV-01, FR-ONT-11, PLG-4001, OF-INV-02, OF-INV-07, OF-INV-04, PLG-3203, SC-err-user-invariant, OF-INV-03, OF-INV-05, OF-INV-06, OF-TST-12 |
| Test conditions | TCOND-ONT-82 Enabling and unknown IRIs<br>TCOND-ONT-83 Each shipped invariant, violating and valid<br>TCOND-ONT-84 Severity, order, position<br>TCOND-ONT-85 Project invariant<br>TCOND-ONT-86 Clean-graph rule; no effect on IR |
| Coverage items | 13 shipped invariants; severities Violation, Warning; boundary maxTurns 200 / 201; code PLG-3203, PLG-4001 |
| Technique | Decision table testing; boundary value analysis; equivalence partitioning |
| Quality characteristic | Functional suitability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture FX-MP. |
| Scenario flow | Enable one invariant, add a violating and a valid node, run V. |
| Pass criteria | Only violating nodes give PLG-3203 with the node IRI; nothing runs when not enabled. |
| Gate | GATE G0-17 |
| Cases | TC-ONT-146 to TC-ONT-154 |

### TS-ONT-20 SPARQL query command

| Field | Value |
| --- | --- |
| ID | TS-ONT-20 |
| Title | SPARQL query command |
| Objective | Shows that SPARQL queries are read-only, deterministic, bounded, and network-free, in the command and in the FEP method. |
| Feature set and components | ONT: `onto-query`, `plugness-onto` |
| Trace | OF-QRY-01, OF-QRY-02, FR-ONT-12, PLG-5301, OF-TST-10, OF-QRY-03, CON-4, OF-QRY-04, PLG-5302, OF-QRY-05, PLG-5303, OF-QRY-06, FR-ONT-13, IF-CLI-12, OF-QRY-09, FR-ONT-15, OF-QRY-11, IF-FEP-34, IF-FEP-35, OF-QRY-10, FR-IR-15, S-09 |
| Test conditions | TCOND-ONT-87 Allowed forms and formats<br>TCOND-ONT-88 Update forms and other forbidden constructs<br>TCOND-ONT-89 Limits at their boundaries<br>TCOND-ONT-90 Syntax errors, parameters, graph choice<br>TCOND-ONT-91 Determinism; no side effects<br>TCOND-ONT-92 FEP query method |
| Coverage items | 23 forbidden constructs; limits 16384 / 16385 bytes, 100000 / 100001 rows, 60 / 61 s; codes PLG-5301, PLG-5302, PLG-5303 |
| Technique | Equivalence partitioning; boundary value analysis; combinatorial testing (each-choice); metamorphic testing |
| Quality characteristic | Security; functional suitability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (timing cases: ENV-5) |
| Preconditions | Fixture FX-ACME. |
| Scenario flow | Run queries through the command and the FEP method. |
| Pass criteria | Forbidden constructs give PLG-5301 before evaluation; limits give PLG-5302; output bytes are equal across runs. |
| Gate | GATE G0-15 |
| Cases | TC-ONT-155 to TC-ONT-164 |

### TS-ONT-21 The twelve named audit queries

| Field | Value |
| --- | --- |
| ID | TS-ONT-21 |
| Title | The twelve named audit queries |
| Objective | Shows that the 12 named audit queries return the expected rows and that the "also source" queries agree on the source graph. |
| Feature set and components | ONT: `onto-query`, `plugness-onto` |
| Trace | OF-QRY-07, FR-ONT-12, PLG-4001, OF-QRY-08, OF-TST-12 |
| Test conditions | TCOND-ONT-93 List and unknown name<br>TCOND-ONT-94 Rows of each named query<br>TCOND-ONT-95 Source versus both graphs |
| Coverage items | 12 named queries; expected rows on FX-ACME |
| Technique | Requirements-based testing; metamorphic testing |
| Quality characteristic | Functional suitability |
| Level and mode | Integration; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Fixture FX-ACME. |
| Scenario flow | Run each named query and compare with the stored rows. |
| Pass criteria | Rows equal the stored expected files. |
| Gate | GATE G0-15 |
| Cases | TC-ONT-165 to TC-ONT-170 |

### TS-ONT-22 The six profiles equal the pack table

| Field | Value |
| --- | --- |
| ID | TS-ONT-22 |
| Title | The six profiles equal the pack table |
| Objective | Shows that each of the six profiles equals the pack table of Annex B value by value and equals the YAML pack. |
| Feature set and components | ONT: shipped profiles, `plugness-frontend-onto`; YAML packs as the comparison |
| Trace | OF-PRF-01, FR-ONT-12, PLG-1102, PLG-1103, OF-PRF-11, OF-PRF-02, RS-PACK-01, RS-PACK-09, OF-PRF-10, OF-GRD-04, RS-PACK-07, RS-PROJECT-37, RS-PACK-02, RS-PACK-03, RS-PACK-04, RS-PACK-05, RS-PACK-06, RS-PACK-08, OF-PAR-07, VT-PAR-10, B13, OF-PRF-03, OF-PRF-09, OF-DGN-07, PLG-3212, OF-PRF-04, RS-PACK-11, CHK-6001, CHK-6010, CHK-6012 |
| Test conditions | TCOND-ONT-96 Six profiles shipped<br>TCOND-ONT-97 Content of each profile<br>TCOND-ONT-98 Operator deny rules<br>TCOND-ONT-99 Regex text and escapes<br>TCOND-ONT-100 Parity with YAML; structure; core checks |
| Coverage items | Six packs; 6 operator rules; 6 input and 10 output patterns; parity pairs |
| Technique | Requirements-based testing; metamorphic testing; inspection |
| Quality characteristic | Functional suitability; security; compatibility |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Embedded profiles; YAML packs. |
| Scenario flow | Compile each profile alone; compare with the table and the YAML pack. |
| Pass criteria | Resources equal the table; snapshot IDs equal the YAML pack. |
| Gate | GATE G0-03; GATE G0-01 |
| Cases | TC-ONT-171 to TC-ONT-181 |

### TS-ONT-23 Init presets and pack methods

| Field | Value |
| --- | --- |
| ID | TS-ONT-23 |
| Title | Init presets and pack methods |
| Objective | Shows the init presets, the pack listing, show, and eject methods and their protocol errors. |
| Feature set and components | ONT: shipped profiles, `plugness-frontend-onto`; YAML packs as the comparison |
| Trace | OF-PRF-05, OF-PRF-06, FR-ONT-12, IF-FEP-23, FR-YML-15, VT-PAR-01, OF-FEP-09, OF-PRF-07, IF-FEP-24, OF-PRF-01, IF-FEP-25, OF-PRF-08, OF-DET-07 |
| Test conditions | TCOND-ONT-101 Seven presets<br>TCOND-ONT-102 Preset parity with YAML<br>TCOND-ONT-103 Project name conversion<br>TCOND-ONT-104 Protocol errors<br>TCOND-ONT-105 Eject keeps the meaning |
| Coverage items | 7 presets; 2 files; 20 lines; name length 64; reasons unknown_preset, unknown_pack, unknown_code, eject_target_exists |
| Technique | Combinatorial testing (each-choice); metamorphic testing; boundary value analysis |
| Quality characteristic | Usability; functional suitability |
| Level and mode | System; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FEP harness. |
| Scenario flow | Call the methods, write the files, compile. |
| Pass criteria | Presets compile clean and equal the YAML presets; eject keeps the snapshot. |
| Gate | none |
| Cases | TC-ONT-182 to TC-ONT-187 |

### TS-ONT-24 Determinism

| Field | Value |
| --- | --- |
| ID | TS-ONT-24 |
| Title | Determinism |
| Objective | Shows that equal input gives equal output whatever the syntax, order, labels, platform, or environment, with one case per closure plan of the canonicalization gate. |
| Feature set and components | ONT: `onto-graph` (S1, S2, S2b, S2c), `plugness-frontend-onto` |
| Trace | OF-SYN-11, OF-IMP-13, OF-DET-01, OF-TST-03, FR-ONT-13, VT-PAR-07, B6, OF-DET-03, VT-PAR-08, G0-16, OF-VOC-05, PLG-3110, OF-DET-02, OF-DET-04, OF-DET-05, OF-DET-06, CON-7, OF-DET-07, OF-DET-08, OF-FEP-13, IF-FEP-30, FR-FEP-09, PLG-8101 |
| Test conditions | TCOND-ONT-106 Syntax and order invariance<br>TCOND-ONT-107 Blank-node labels (structural and standard plans)<br>TCOND-ONT-108 Canonical orders<br>TCOND-ONT-109 No clock, randomness, locale, floats, threads<br>TCOND-ONT-110 Reproduce check |
| Coverage items | 1000 random variants; 10 shuffles; code PLG-3110, PLG-8101; G0-16 plan A and plan B |
| Technique | Random testing; metamorphic testing; fault injection |
| Quality characteristic | Reliability; portability |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Seeded generator; Linux and Windows runners. |
| Scenario flow | Compile many variants and compare snapshot IDs. |
| Pass criteria | All snapshot IDs are equal across variants and platforms. |
| Gate | GATE G0-16 (plan B: structural sort); GATE G0-16 (plan A: standard canonicalization) |
| Cases | TC-ONT-188 to TC-ONT-195 |

### TS-ONT-25 Diagnostics

| Field | Value |
| --- | --- |
| ID | TS-ONT-25 |
| Title | Diagnostics |
| Objective | Shows the content, order, cap, line numbers, redaction, and explain texts of diagnostics. |
| Feature set and components | ONT: `onto-graph` (S1, S2, S2b, S2c), `plugness-frontend-onto` |
| Trace | OF-DGN-01, OF-SHP-03, FR-ONT-14, OF-DGN-02, PLG-2006, OF-DGN-03, OF-DGN-04, OF-TST-14, G0-17, OF-DGN-05, IR-50, NFR-SEC-03, OF-DGN-09, OF-SHP-10, PLG-1201, PLG-3203, PLG-3211, PLG-3214, PLG-5204, PLG-5205, PLG-5206, PLG-5207, OF-DGN-08, OF-FEP-05, IF-FEP-16, IF-FEP-24, PLG-1001, PLG-1002, PLG-1003, PLG-1004, PLG-1005, PLG-1006, PLG-1007, PLG-1101, PLG-1102, PLG-1103, PLG-1301, PLG-1401, PLG-1402, PLG-2007, PLG-2101, PLG-2102, PLG-2103, PLG-2104, PLG-3101, PLG-3104, PLG-3105, PLG-3106, PLG-3107, PLG-3108, PLG-3109, PLG-3110, PLG-3111, PLG-3113, PLG-3114, PLG-3115, PLG-3201, PLG-3202, PLG-3204, PLG-3205, PLG-3206, PLG-3207, PLG-3208, PLG-3209, PLG-3210, PLG-3212, PLG-3213, PLG-4001, PLG-4002, PLG-4003, PLG-4004, PLG-5001, PLG-5201, PLG-5202, PLG-5203, PLG-5301, PLG-5302, PLG-5303 |
| Test conditions | TCOND-ONT-111 File and subject on every node diagnostic<br>TCOND-ONT-112 Cap 500<br>TCOND-ONT-113 Line numbers per closure plan<br>TCOND-ONT-114 Redaction<br>TCOND-ONT-115 Warnings do not stop<br>TCOND-ONT-116 Explain for 61 codes |
| Coverage items | Cap 500 / 501; line coverage 90 %; 61 codes; G0-17 plans |
| Technique | Requirements-based testing; boundary value analysis; random testing |
| Quality characteristic | Usability; security |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | Invalid corpus. |
| Scenario flow | Run V over the corpus and measure members. |
| Pass criteria | Members are present as stated; no secret appears in a message. |
| Gate | GATE G0-17 (plan B: pre-scan); GATE G0-17 (plan A or C: parser spans) |
| Cases | TC-ONT-196 to TC-ONT-202 |

### TS-ONT-26 Export and round trip

| Field | Value |
| --- | --- |
| ID | TS-ONT-26 |
| Title | Export and round trip |
| Objective | Shows that export writes the expanded form in the fixed style, refuses what it cannot express, and that both round trips give an equal IR. |
| Feature set and components | ONT: `export` of `plugness-frontend-onto`; YAML frontend `export`; core `convert` |
| Trace | OF-CNV-01, OF-CNV-11, FR-CNV-01, IF-FEP-28, IF-FEP-29, PLG-3106, OF-CNV-03, OF-CNV-04, OF-CNV-07, OF-CNV-09, FR-CNV-03, OF-CNV-05, GLO 4.6.9, OF-CNV-06, OF-CNV-08, FR-CNV-02, OF-CNV-10, S-09, PLG-3104, OF-CNV-02, OF-GRD-07, FR-CNV-04, OF-PAR-05, VT-PAR-04, VT-PAR-05, B13, FR-CNV-05, OF-CNV-12, VT-PAR-06, PLG-3103 |
| Test conditions | TCOND-ONT-117 Layout and IRI naming<br>TCOND-ONT-118 Serialization byte for byte<br>TCOND-ONT-119 Expanded form; empty values; Unicode<br>TCOND-ONT-120 Refusals<br>TCOND-ONT-121 Fixed point; two round trips; no direct converter |
| Coverage items | 14.1 layout; S1 to S11 style; 4 round-trip scenarios in one direction, 3 in the other |
| Technique | Requirements-based testing; metamorphic testing; scenario testing; inspection |
| Quality characteristic | Functional suitability; compatibility |
| Level and mode | System; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | FEP harness; YAML and ontology sources. |
| Scenario flow | Export, write, compile, compare. |
| Pass criteria | Compiled results equal the input IR; exports are byte-equal on repeat. |
| Gate | none |
| Cases | TC-ONT-203 to TC-ONT-213 |

### TS-ONT-27 Frontend protocol conformance

| Field | Value |
| --- | --- |
| ID | TS-ONT-27 |
| Title | Frontend protocol conformance |
| Objective | Shows that the frontend obeys the protocol: handshake, detect, compile, fmt, migrate, shutdown, and timing. |
| Feature set and components | ONT: `plugness-frontend-onto`; FEP harness (fake core) |
| Trace | OF-FEP-01, OF-FEP-02, IF-FEP-01, IF-FEP-02, IF-FEP-09, OF-FEP-03, IF-FEP-18, IF-FEP-32, FR-ONT-01, OF-FEP-04, IF-FEP-14, IF-FEP-19, FR-ONT-05, OF-FEP-07, IF-FEP-21, PLG-2104, OF-FEP-08, IF-FEP-22, OF-FEP-11, OF-FEP-10, IF-FEP-05, IF-FEP-07, OF-INF-16 |
| Test conditions | TCOND-ONT-122 Handshake and order<br>TCOND-ONT-123 detect and ambiguity<br>TCOND-ONT-124 compile result shape<br>TCOND-ONT-125 fmt comment rule<br>TCOND-ONT-126 migrate; shutdown; timing |
| Coverage items | Methods handshake, detect, compile, fmt, migrate; errors -32001; limits 30 s and 5 s |
| Technique | Requirements-based testing; equivalence partitioning; measurement |
| Quality characteristic | Compatibility; reliability |
| Level and mode | Integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 (timing cases: ENV-5) |
| Preconditions | FEP harness; ENV-5 for timing. |
| Scenario flow | Send protocol requests and read responses. |
| Pass criteria | Responses equal the stated values. |
| Gate | none |
| Cases | TC-ONT-214 to TC-ONT-219 |

### TS-ONT-28 Test-suite obligations

| Field | Value |
| --- | --- |
| ID | TS-ONT-28 |
| Title | Test-suite obligations |
| Objective | Shows that the repository holds the corpus, property tests, fuzz targets, security set, conformance suite, CI jobs, and reports that the requirements demand. |
| Feature set and components | ONT: `plugness-frontend-onto`; FEP harness (fake core) |
| Trace | OF-TST-01, OF-TST-12, OF-TST-15, FR-ONT-05, OF-TST-02, OF-TST-04, OF-TST-05, FR-ONT-06, FR-ONT-10, OF-TST-06, ADR-016, OF-TST-07, OF-PAR-08, OF-PAR-09, NFR-MNT-02, FR-CNV-04, OF-TST-08, OF-TST-09, NFR-SEC-03, FR-ONT-02, OF-TST-11, IF-FEP-01, IF-FEP-04, IF-FEP-07, IF-FEP-13, OF-TST-13, OF-INF-16, NFR-PERF-07, ADR-072 |
| Test conditions | TCOND-ONT-127 Corpus and coverage report<br>TCOND-ONT-128 Inference and ordering tests<br>TCOND-ONT-129 Core schema revalidation<br>TCOND-ONT-130 CI jobs and parity document<br>TCOND-ONT-131 Fuzz and security sets; conformance suite; measurement |
| Coverage items | Corpus counts 272 / 61 / 28; 27 rule forms; 1000 random cases; 5 fuzz targets; 10 security inputs |
| Technique | Inspection; random testing; requirements-based testing |
| Quality characteristic | Maintainability; security |
| Level and mode | System; all |
| Priority | P2 |
| Environment | ENV-1, ENV-2 (timing cases: ENV-5) |
| Preconditions | Repository `plugness-onto`; CI definitions. |
| Scenario flow | Inspect and run the suites. |
| Pass criteria | Every listed asset exists and passes. |
| Gate | none |
| Cases | TC-ONT-220 to TC-ONT-226 |

### TS-ONT-29 Reconciled terms, conditional fields and constraint codes

| Field | Value |
| --- | --- |
| ID | TS-ONT-29 |
| Title | Reconciled terms, conditional fields and constraint codes |
| Objective | Show that the ontology frontend follows the decisions of Annex G for the conditional notification target and for the Watch alarm terms and operators, and for the code of each kind of generic constraint violation of Annex B Section 7.7 (glob grammar, OTLP endpoint absent or malformed), with the same codes as the YAML frontend. |
| Feature set and components | ONT; shape check (stage 3), parity with the YAML frontend |
| Trace | OF-SHP-04, OF-SHP-05, OF-SHP-11, OF-PAR-04, FR-ONT-04, RS-PROJECT-40, RS-WATCH-02, RS-TYPE-12, IR-60, IR-61, PLG-3104, PLG-3107, PLG-3111, PLG-3114, ADR-058, ADR-059, ADR-075, ADR-082 |
| Test conditions | TCOND-ONT-132 Conditional notification target.<br>TCOND-ONT-133 Alarm terms and operators.<br>TCOND-ONT-134 Glob grammar: PLG-3107.<br>TCOND-ONT-135 OTLP endpoint absent (PLG-3114) and malformed (PLG-3107). |
| Coverage items | Notify values stdout, file, webhook with and without target; seven operators; four removed alarm terms; nine glob forms; OTLP endpoint absent, malformed, valid, with a wrong transport. |
| Technique | Decision table testing |
| Quality characteristic | Functional correctness; compatibility |
| Level and mode | Unit and integration; all |
| Priority | P1 |
| Environment | ENV-1, ENV-2 |
| Preconditions | The ontology frontend binary; root with FX-BP. |
| Scenario flow | Compile each variant and compare diagnostics with the expected codes and with the YAML frontend. |
| Pass criteria | The stated code appears for each variant and equals the YAML code. |
| Gate | none |
| Cases | TC-ONT-227 to TC-ONT-230 |

## Coverage summary

| Requirement family | Scenario IDs |
| --- | --- |
| FR-ONT | TS-ONT-01, TS-ONT-02, TS-ONT-03, TS-ONT-04, TS-ONT-05, TS-ONT-06, TS-ONT-07, TS-ONT-08, TS-ONT-09, TS-ONT-10, TS-ONT-11, TS-ONT-12, TS-ONT-13, TS-ONT-14, TS-ONT-15, TS-ONT-16, TS-ONT-17, TS-ONT-18, TS-ONT-19, TS-ONT-20, TS-ONT-21, TS-ONT-22, TS-ONT-23, TS-ONT-24, TS-ONT-25, TS-ONT-27, TS-ONT-28 |
| FR-CNV-04, FR-CNV-05 | TS-ONT-26, TS-ONT-28 |
| OF-SYN | TS-ONT-01, TS-ONT-02, TS-ONT-03, TS-ONT-04, TS-ONT-05, TS-ONT-07, TS-ONT-24 |
| OF-IMP | TS-ONT-01, TS-ONT-04, TS-ONT-09, TS-ONT-24 |
| OF-VOC | TS-ONT-04, TS-ONT-06, TS-ONT-16, TS-ONT-17, TS-ONT-18, TS-ONT-24 |
| OF-SHP | TS-ONT-06, TS-ONT-07, TS-ONT-08, TS-ONT-25 |
| OF-INF | TS-ONT-03, TS-ONT-10, TS-ONT-11, TS-ONT-12, TS-ONT-13, TS-ONT-27, TS-ONT-28 |
| OF-ORD | TS-ONT-07, TS-ONT-10, TS-ONT-14, TS-ONT-15 |
| OF-GRD | TS-ONT-10, TS-ONT-15, TS-ONT-22, TS-ONT-26 |
| OF-PRJ | TS-ONT-01, TS-ONT-05, TS-ONT-06, TS-ONT-07, TS-ONT-08, TS-ONT-10, TS-ONT-13, TS-ONT-16, TS-ONT-17, TS-ONT-18 |
| OF-INV | TS-ONT-19 |
| OF-QRY | TS-ONT-20, TS-ONT-21 |
| OF-PRF | TS-ONT-09, TS-ONT-15, TS-ONT-22, TS-ONT-23 |
| OF-DET | TS-ONT-01, TS-ONT-03, TS-ONT-05, TS-ONT-23, TS-ONT-24 |
| OF-CNV | TS-ONT-26 |
| OF-PAR | TS-ONT-06, TS-ONT-18, TS-ONT-22, TS-ONT-26, TS-ONT-28 |
| OF-FEP | TS-ONT-03, TS-ONT-06, TS-ONT-23, TS-ONT-24, TS-ONT-25, TS-ONT-27 |
| OF-DGN | TS-ONT-05, TS-ONT-06, TS-ONT-13, TS-ONT-22, TS-ONT-25 |
| OF-TST | TS-ONT-06, TS-ONT-10, TS-ONT-11, TS-ONT-14, TS-ONT-19, TS-ONT-20, TS-ONT-21, TS-ONT-24, TS-ONT-25, TS-ONT-28 |
| ADR-014, ADR-015, ADR-027 | TS-ONT-10, TS-ONT-12, TS-ONT-14, TS-ONT-28 |
| CHK (Annex B checks reached by ontology input) | TS-ONT-14, TS-ONT-16, TS-ONT-22 |
| PLG error codes of the frontend (61) | TS-ONT-01, TS-ONT-02, TS-ONT-03, TS-ONT-04, TS-ONT-05, TS-ONT-06, TS-ONT-07, TS-ONT-08, TS-ONT-09, TS-ONT-11, TS-ONT-12, TS-ONT-13, TS-ONT-14, TS-ONT-15, TS-ONT-16, TS-ONT-18, TS-ONT-19, TS-ONT-20, TS-ONT-21, TS-ONT-22, TS-ONT-24, TS-ONT-25, TS-ONT-26, TS-ONT-27 |
| Beliefs and Glossary entries | TS-ONT-14, TS-ONT-15, TS-ONT-18, TS-ONT-22, TS-ONT-24, TS-ONT-26 |
| ADR (reconciliation decisions): ADR-050, ADR-051, ADR-058, ADR-059, ADR-062, ADR-067, ADR-071, ADR-072, ADR-075, ADR-082 | TS-ONT-07, TS-ONT-16, TS-ONT-17, TS-ONT-18, TS-ONT-24, TS-ONT-28, TS-ONT-29 |
