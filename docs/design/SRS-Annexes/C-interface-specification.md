# Annex C: Interface Specification

| Item | Value |
| --- | --- |
| Document ID | PLG-SRS-001 Annex C |
| Version | 1.0 (baseline) |
| Date | 2026-11-05 |
| Parent | `Implement/docs/design/SRS.md` Sections 3.1, 3.2.2, 3.2.14, 3.2.15, 3.2.16 and Appendix B |
| Companion | Annex B (IR, resource kinds, error catalog) is the schema authority for `spec`, `origin`, and `PLG-nnnn` meanings. This annex does not redefine them. |
| Rules | `Implement/docs/design/SRS-Annexes/00-conventions.md` |
| Sources | Baseline (Annex G): component groups PCN, EGR, HUB, ATT, CTL, LNK, WEB, ISH, OSH, CRB; the DR rows of Annexes A1 to A3 |

## 1 Introduction and Shared Definitions

### 1.1 Purpose and reading guide

This annex defines every interface by which Plugness parts and external parties talk to each other. An implementer shall be able to build the CLI, the daemon IPC, the MCP server, and the frontend client from this annex plus Annex B.

| Section | Area code | Interface | Direction |
| --- | --- | --- | --- |
| 2 | FEP | Frontend protocol (JSON-RPC 2.0, stdio) | core (client) to frontend (server) |
| 3 | IPC | Daemon JSON-RPC and the operation catalog | any client to daemon |
| 4 | CLI | `plugness` command reference | operator, CI, host |
| 5 | MCP | Agent-facing tools | host agent to `plugness mcp` |
| 6 | LIB | TypeScript and Python library API | application to core |
| 7 | HOST | Hook contract, host event tables, Codex App Server client, launcher, generated files | Plugness to host |
| 8 | EXT | Extension protocol | core to extension |
| 9 | BKD | Backend interfaces | core to adapter |
| 10 | PRX | Egress Proxy and connector gateway | session to Plugness |

### 1.2 Tagging used in this annex

| Tag | Meaning |
| --- | --- |
| (no tag) | The design documents state it. `Src:` gives the place. |
| `PROPOSED` | Marks text written beyond the original baseline because an implementer needs it and the sources are silent. A one-sentence rationale is given. Accepted by ADR-031; kept as a provenance mark. |
| `[UNVERIFIED:G0-nn]` | A fact about Claude Code or Codex that the design documents mark as unverified. Appendix B.2 of `docs/design/SRS.md` lists the spike. The tag marks a gate (ADR-045), not an open issue. This annex does not invent host field names. Host-side payloads are called "adapter input". |
| `[PD-Cnn]` | A number or name that the sources do not fix. A provisional default (ADR-028): the value is configurable and is reviewed after the measurements of the verification annex. Listed in Section 12. |
| Example (non-normative) | JSON or shell that illustrates a shape. Only tables and `shall` sentences are normative. |

Requirement rows use the columns: ID, Requirement, Source or proposal, Verification. The verification cell gives a method code (Appendix D of `docs/design/SRS.md`) and one line `Given ... When ... Then ...`.

### 1.3 Notation for field tables

Types: `string`, `int`, `bool`, `object`, `array<T>`, `T|null`, `enum(a,b)`. "Req" is `Y` when the field shall be present. `Constraints` states limits. A field not listed in a params or result table shall be rejected by the receiver as `invalid_params` (unknown key), except inside `payload` and `adapter input` objects that are declared opaque.

### 1.4 Shared types

| Type | Definition | Source |
| --- | --- | --- |
| `Hash` | `"sha256:"` followed by 64 lowercase hex digits. | RFC 8785 + SHA-256, |
| `DomainId` | string. Declared in `Project.spec.domains`. | AC-DOM-1 |
| `SessionId`, `TaskId`, `AttemptId`, `RequestId`, `MessageId` | Opaque non-empty strings, at most 128 characters, characters `[A-Za-z0-9._:-]`. | PROPOSED: the sources name the IDs but give no format. |
| `Handle` | `name@domain`, validated by regular expression. | AC-HDL-1 |
| `Level` | `enum(L0,L1,L2,L3)`. | AC-EGR-2 |
| `ApplyPoint` | `enum(P1,P2,P3,P4)`. | Baseline |
| `Decision` | `enum(allow,ask,deny)`. Strictness `deny > ask > allow`. | Baseline |
| `Phase` | `enum(before_assignment,before_turn,on_input,before_tool,after_tool,on_complete,on_period)`. | Baseline |
| `TaskState` | `enum(queued,claimed,running,waiting,checking,reconcile,cancelling,done,failed,cancelled)`. | Baseline |
| `WaitReason` | `enum(input,approval,budget_exhausted,paused,dependency)`. | Baseline; `budget_exhausted` per ADR-037. |
| `Severity` | `enum(error,warning)`. | Baseline |
| `Diagnostic` | See 1.5. | EI-4 |
| `Envelope` | See 1.6. | Baseline |

### 1.5 Diagnostic object

Every diagnostic that crosses an interface in this annex has this shape.

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `code` | string | Y | `PLG-` and four digits. Ranges in `docs/design/SRS.md` Appendix C. |
| `severity` | Severity | Y | |
| `message` | string | Y | Human-readable; no secret values. |
| `file` | string\|null | Y | Path relative to the project root, `/` separators. `null` when no file applies. |
| `line` | int\|null | Y | 1-based. `null` when unknown. |
| `column` | int\|null | Y | 1-based. `null` when unknown. |
| `subject` | string\|null | N | Subject IRI (ontology frontend). Default `null`. |
| `keyPath` | string\|null | N | Key path of the offending value in the notation of Annex B (a set element is `<path>[<canonical value>]`, for example `spec.tools[Read]`). Default `null`. Added by ADR-040. |
| `resource` | object\|null | N | `{"kind": string, "name": string}` of the resource the diagnostic concerns. Default `null`. Added by ADR-040. |
| `origin` | object\|null | N | The origin entry (2.4.3) of the offending value: `{layer, source, keyPath?, line?, column?, subject?, derivation?}`. Default `null`. Added by ADR-040. |
| `hint` | string\|null | N | Default `null`. For an unknown key the hint is a "did you mean" suggestion. |
| `frontend` | string | Y | Name of the frontend that produced it; `core` for core-owned stages. Appendix C: equal numeric stages from different frontends are told apart by this field. |
| `more` | string | Y | Exactly `plugness explain <code>`. |

The human rendering is: `<file>:<line>:<col>  <severity>  <code>`, then the message, then `hint:` if present, then `more:`.

### 1.6 Operation envelope

All four surfaces (library, CLI `--json`, daemon IPC `result`, MCP structured content) return the same envelope for an operation (Src: FR-OPS-02).

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `schema` | int | Y | `1` for this release. |
| `status` | enum(ok,error) | Y | `error` when any diagnostic of severity `error` exists or the operation failed. |
| `data` | object | Y | Operation result. Empty object `{}` when `status` is `error` and nothing was produced. |
| `diagnostics` | array<Diagnostic> | Y | Empty array when none. |

Example (non-normative):

```json
{"schema":1,"status":"ok","data":{"snapshot_id":"sha256:3f9c0000000000000000000000000000000000000000000000000000000000a1"},"diagnostics":[]}
```

### 1.7 Parameter catalog for this annex

| Parameter | Default | Where set | Source |
| --- | --- | --- | --- |
| `hooks.timeout` | `2s` | `Project.spec.hooks` | Baseline |
| `hooks.observe_fail_open` | `false` | `Project.spec.hooks` | Baseline |
| `approvals.timeout` | `15m` | `Project.spec.approvals` | Baseline |
| `approvals.notify` | `stdout` | `Project.spec.approvals` | Baseline |
| `control.allow` | `[stop, pause, resume, steer, change-class]` | `Project.spec.control` | Baseline |
| `retention` | `{trail: 365d, ledger: 365d, sessions: 30d}` | `Project.spec.retention` | Baseline |
| `requires.egress` | `L1` | `Project.spec.requires` | Baseline |
| FEP protocol version | `1` | compiled in | Baseline |
| IPC protocol version | `1` | compiled in | PROPOSED value (sources: "an integer"). |
| Backend protocol version | `1` | compiled in | PROPOSED value. |
| Extension protocol version | `1` | `Extension.spec.protocol` | Baseline |
| `frontend.compile_timeout` | `30s` | core constant | PROPOSED, [PD-C01] |
| `frontend.max_output` | `64 MiB` | core constant | PROPOSED, [PD-C01] |
| `frontend.max_line` | `64 MiB` | core constant | PROPOSED, [PD-C01] |
| `frontend.light_timeout` | `10s` | core constant (all non-`compile` methods) | PROPOSED, [PD-C01] |
| `ipc.max_line` | `8 MiB` | daemon constant | PROPOSED, [PD-C02] |
| `ipc.hello_timeout` | `5s` | daemon constant | PROPOSED, [PD-C02] |
| `hook.max_input` | `8 MiB` | core constant | PROPOSED, [PD-C03] |
| `ext.default_timeout` | `500ms` | used when `timeout` is absent | PROPOSED (the sources give `500ms` only in an example). |
| `proxy.connect_timeout` | `10s` | core constant | PROPOSED, [PD-C04] |
| `proxy.max_response_bytes` | from `Egress.spec` | `Egress` | Field name defined in Annex B. |

Latency targets that bind these interfaces (design targets, measured at M0): in-process decision p95 at most 1 ms; decision through the daemon p95 at most 10 ms; one-shot `plugness hook` including snapshot load p95 at most 50 ms (Src: NFR-PERF-01 to 03).

---

## 2 Frontend Protocol (FEP)

Purpose. The core calls a frontend executable to turn a user-facing configuration into IR. Parent: FR-FEP-01 to FR-FEP-12, EI-22. Source: Baseline. Milestone M0.

### 2.1 Transport, process, and framing

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-FEP-01 | A frontend shall be an executable named `plugness-frontend-<name>` that reads JSON-RPC 2.0 requests from standard input and writes responses to standard output. One JSON value per line, UTF-8, terminated by `\n`. A message shall not contain a raw newline (newlines inside strings are escaped as `\n`). Every message shall carry `"jsonrpc":"2.0"`. | JSON-RPC 2.0. The `jsonrpc` header is required here; it is omitted by the Codex App Server transport (7.5) and that difference is deliberate. | C: Given a fake frontend When the core sends `handshake` Then the response is one line with `jsonrpc` equal to `"2.0"` and the same `id`. |
| IF-FEP-02 | A frontend shall write only protocol responses to standard output. Free text and logs shall go to standard error. The core shall not parse standard error and shall record at most its first 4 KiB in the diagnostic of a failed call. | PROPOSED: prevents corruption of the line protocol; 4 KiB bounds log volume. | U: Given a frontend that prints a banner to stdout When the core reads it Then the call fails with reason `fep_protocol_violation`. |
| IF-FEP-03 | The core shall start a frontend with the project root as working directory and an allow-listed environment. The allow list shall be `PATH`, `SystemRoot` (Windows), `TMPDIR`, `TEMP`, `TMP`, `LANG`, `LC_ALL`, `PLUGNESS_ROOT`. No other variable shall be passed. | the list contents are PROPOSED because the sources do not name the variables. | F: Given an environment with `SECRET_X=1` When a frontend prints its environment Then `SECRET_X` is absent. |
| IF-FEP-04 | The core shall send requests one at a time and wait for the matching response (no pipelining). A response whose `id` does not match the outstanding request shall be a protocol violation. | PROPOSED: removes ordering ambiguity; frontends are single-threaded batch tools. | U: Given two outstanding ids When a response with the wrong id arrives Then the core aborts with `fep_protocol_violation`. |
| IF-FEP-05 | The core shall end a frontend session by closing the frontend's standard input. A frontend shall exit with code 0 within 5 s after end of input. After 5 s the core shall kill the process. | PROPOSED: the sources define no shutdown method. | U: Given an idle frontend When stdin closes Then the process exits 0 and the core records no error. |
| IF-FEP-06 | The core shall verify the SHA-256 of the frontend executable against `frontends.lock` (name, version, platform entry) before starting it. A mismatch shall prevent execution and shall be reported as a configuration error (exit code 3) with reason `frontend_hash_mismatch`. | FR-FEP-06; Exit code 3 follows FR-FEP-12; the code is `PLG-8102` (Annex B 7.6.8). | U: Given a lock entry with a wrong hash When `validate` runs Then no frontend process is started and exit code is 3. |
| IF-FEP-07 | The core shall run a frontend with a call timeout and an output-size limit. Defaults: `frontend.compile_timeout` 30 s for `compile`; `frontend.light_timeout` 10 s for every other method; `frontend.max_output` 64 MiB per response; `frontend.max_line` 64 MiB. A call that exceeds a limit shall fail with reason `frontend_timeout` or `frontend_output_too_large`, the core shall kill the frontend, and the failure shall be a configuration error (exit code 3). | FR-FEP-07; The numbers are PROPOSED, [PD-C01], to be fixed at M0. | F: Given a frontend that sleeps When `compile` runs Then the core kills it at the limit and reports `frontend_timeout`. |
| IF-FEP-08 | A frontend shall not use the network and shall not import remote content. The core shall pass no proxy variable and no credential. | FR-FEP-08 | I: Given the frontend source tree When reviewed Then it has no network dependency; E: Given a network-blocked sandbox When `compile` runs Then it succeeds. |

### 2.2 Versioning and capability negotiation

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-FEP-09 | `handshake` shall be the first call on every frontend process. Any other method called first shall be answered with error `fep_not_initialized`. | FR-FEP-02. Error name PROPOSED. | U: Given a fresh frontend When `compile` is sent first Then the error reason is `fep_not_initialized`. |
| IF-FEP-10 | The FEP protocol version is an integer (this release: `1`). The core shall refuse a frontend whose `protocol` differs from its own, and shall refuse a frontend whose produced `irVersion` is outside the core's supported set. The refusal shall be a configuration error with reason `fep_version_mismatch`. | FR-FEP-02 | U: Given a frontend that reports `protocol` 2 When the core handshakes Then the core refuses and exits 3. |
| IF-FEP-11 | `detect`, `compile`, and `handshake` are required methods. `schema`, `fmt`, `migrate`, `init`, `explain`, `packs.list`, `packs.show`, `packs.eject`, `export`, `query` are optional capabilities. The frontend shall list the optional methods it implements in `capabilities`. The core shall not call an optional method that is not listed, and shall report "not supported by this frontend" (reason `frontend_op_unsupported`, exit code 1) to the user. | FR-FEP-03; Exit code 1 for the unsupported case is PROPOSED. | C: Given a frontend without `fmt` When `plugness fmt` runs Then the output is "not supported by this frontend" and no `fmt` request is sent. |
| IF-FEP-12 | A method listed in `capabilities` that the frontend answers with `method_not_found` shall be a protocol violation. | PROPOSED: keeps the capability list truthful. | U: Given a frontend that lists `fmt` but does not implement it When `fmt` is called Then the core reports `fep_protocol_violation`. |

### 2.3 Error model

JSON-RPC errors are reserved for protocol-level failures. A configuration problem found by a frontend is a normal result that contains `diagnostics` (Src: FR-FEP-12).

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-FEP-13 | A frontend shall report a protocol-level failure as a JSON-RPC error object with `code`, `message`, and `data.reason`. The error codes shall be: `-32700` parse error, `-32600` invalid request, `-32601` method not found, `-32602` invalid params, `-32603` internal error (JSON-RPC 2.0 standard), and `-32001` `fep_not_initialized`, `-32002` `fep_version_mismatch`, `-32003` `frontend_op_unsupported`, `-32004` `frontend_failure` (any failure inside the frontend, such as a caught panic or an unreadable executable; `data.reason` is `frontend_failure` or a more specific reason such as `export_roundtrip_mismatch`). | JSON-RPC 2.0 standard codes; the application codes and reasons are PROPOSED (the sources name no codes). | U: Given malformed JSON When sent Then the response error code is `-32700`. |
| IF-FEP-14 | A frontend that cannot produce an IR shall return `ir: null` and at least one diagnostic of severity `error` in the `compile` result. The core shall treat this as a configuration error. The core shall not use a stale snapshot as fallback. | FR-FEP-12 | E: Given a YAML file with a syntax error When `validate` runs Then exit code is 3 and the previous snapshot is not used. |
| IF-FEP-15 | The core shall revalidate every IR it receives against the `spec` schemas of Annex B, regardless of frontend. An unknown key in `spec` shall be an error. | ADR-016; FR-IR-02. | U: Given a frontend that emits an unknown `spec` key When the core receives the IR Then a `PLG-3104` error with `frontend` set to the producing frontend is returned. |
| IF-FEP-16 | Every diagnostic from a frontend shall conform to 1.5. The core shall add `frontend` if it is missing and shall reject a diagnostic whose `code` is outside the frontend ranges `PLG-1xxx` to `PLG-5xxx` (a frontend shall not emit `PLG-6xxx` to `PLG-9xxx`). | FR-YML-17; Appendix C ownership. | U: Given a frontend that emits `PLG-6001` When the core receives it Then the diagnostic is replaced by `fep_protocol_violation`. |

### 2.4 Method catalog

Request form for all methods: `{"jsonrpc":"2.0","id":<int|string>,"method":"<name>","params":{...}}`. Response: `{"jsonrpc":"2.0","id":<same>,"result":{...}}` or `"error":{...}`. `params` and `result` field names below are PROPOSED unless stated, because the original design text gives input and output only in prose. Field meaning comes from that prose.

#### 2.4.1 `handshake` (required)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-17 |
| Purpose | Agree on protocol version and IR version, learn capabilities. |
| Timeout | `frontend.light_timeout` |

Params:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `protocol` | int | Y | Core protocol version. |
| `irVersions` | array<string> | Y | IR versions the core reads, for example `["plugness.dev/ir/v1alpha1"]`. At least one. (Source: "supported irVersion range".) |
| `core` | object | Y | `{"name":"plugness","version":"<semver>"}`. |

Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `name` | string | Y | Equals the `<name>` of the executable. |
| `version` | string | Y | Frontend semver. |
| `protocol` | int | Y | Frontend protocol version. |
| `irVersion` | string | Y | The IR version this frontend produces. |
| `irVersions` | array<string> | Y | IR versions the frontend can produce ("the supported irVersion range is written in handshake"). Contains `irVersion`. |
| `capabilities` | array<string> | Y | Subset of `schema, fmt, migrate, init, explain, packs.list, packs.show, packs.eject, export, query`. |

Errors: `-32602` if `protocol` is missing; `fep_version_mismatch` is decided by the core, not returned by the frontend.

Example (non-normative):

```json
{"jsonrpc":"2.0","id":1,"method":"handshake","params":{"protocol":1,"irVersions":["plugness.dev/ir/v1alpha1"],"core":{"name":"plugness","version":"0.1.0"}}}
{"jsonrpc":"2.0","id":1,"result":{"name":"yaml","version":"0.1.0","protocol":1,"irVersion":"plugness.dev/ir/v1alpha1","irVersions":["plugness.dev/ir/v1alpha1"],"capabilities":["schema","fmt","migrate","init","explain","packs.list","packs.show","packs.eject","export"]}}
```

#### 2.4.2 `detect` (required)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-18 |
| Purpose | Tell whether this frontend can read the project. |
| Timeout | `frontend.light_timeout` |

Params: `root` (string, Y, absolute path of the project root).

Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `entry` | string\|null | Y | Entry file path relative to `root`, or `null` for "none" (source value `none`). |

The core selects the frontend per FR-FEP-04: `--frontend <name>` first; otherwise it calls `detect` on every frontend in `frontends.lock` that is installed. Exactly one non-null `entry` selects that frontend. Zero or more than one shall be an error that lists the candidates (reason `frontend_ambiguous` or `frontend_none`, exit code 3), and the core shall not guess.

Example (non-normative):

```json
{"jsonrpc":"2.0","id":2,"method":"detect","params":{"root":"/work/app"}}
{"jsonrpc":"2.0","id":2,"result":{"entry":"plugness.yaml"}}
```

#### 2.4.3 `compile` (required)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-19 |
| Purpose | Turn sources into IR. |
| Timeout | `frontend.compile_timeout` (30 s default, PROPOSED) |
| Size limit | `frontend.max_output` |
| Determinism | Same input shall give the same `resources` (FR-FEP-09). |

Params:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `root` | string | Y | Absolute project root. |
| `selector` | object | N | `{"domain": string\|null, "blueprint": string\|null}`. Default `{"domain":null,"blueprint":null}`; `null` means "no restriction". `selector` filters diagnostics and the scope of `args.set` only. The IR always contains all resources, so the snapshot ID does not depend on `selector` (ISS-C-07, ADR-044). |
| `args` | object | N | `{"set": array<string>}`; each entry `key=value` from `--set`. Default `{"set":[]}`. |

Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `ir` | object\|null | Y | IR (below), or `null` when `diagnostics` contains an error. |
| `diagnostics` | array<Diagnostic> | Y | |

IR object (Src: FR-IR-01):

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `irVersion` | string | Y | Within the core's supported set (FR-IR-13). |
| `frontend` | object | Y | `{"name": string, "version": string, "binarySha256": string}`. |
| `inputs` | array<object> | Y | Each `{"path": string, "sha256": string}`: every file read. Used for the freshness check (7.2). |
| `resources` | array<object> | Y | Each `{"kind": string, "name": string, "spec": object, "origin": object}`. `kind` in the 14 kinds plus `Extension`. `spec` follows Annex B. No surface syntax (`use:`, `$append:`, `rules:`) remains. |

`origin` (per resource): object keyed by key path (for example `spec.class`). Each value:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `layer` | string | Y | `default`, `pack`, `project`, `blueprint`, `run` (the five merge layers of the configuration model). Values `pack` and `blueprint` appear in the source example; the full set is PROPOSED from the merge order. |
| `source` | string | Y | File path or pack reference such as `plugness:pack/starter@1`. |
| `keyPath` | string | N | Key path in the source. |
| `line`, `column` | int | N | Where the frontend has them. |
| `subject` | string | N | Subject IRI (ontology). |
| `derivation` | object | N | `{"rule": string, "premises": array<string>}` for inferred values (FR-ONT-08). |

The snapshot ID does not depend on `origin` or `frontend` (FR-IR-05).

Example (non-normative):

```json
{"jsonrpc":"2.0","id":3,"method":"compile","params":{"root":"/work/app","selector":{"domain":null,"blueprint":"coder"},"args":{"set":["spec.class=deep"]}}}
{"jsonrpc":"2.0","id":3,"result":{"ir":{"irVersion":"plugness.dev/ir/v1alpha1","frontend":{"name":"yaml","version":"0.1.0","binarySha256":"…"},"inputs":[{"path":"plugness.yaml","sha256":"…"}],"resources":[{"kind":"Blueprint","name":"coder","spec":{"class":"deep","tools":["Read","Write","Bash"]},"origin":{"spec.class":{"layer":"run","source":"--set"}}}]},"diagnostics":[]}}
```

#### 2.4.4 `schema` (optional)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-20 |
| Purpose | Editor schema bundle: the core `spec` schemas plus the frontend's surface syntax. |
| Timeout | `frontend.light_timeout` |

Params: none (`{}`).

Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `schemas` | array<object> | Y | Each `{"kind": string, "file": string, "schema": object}`; `file` is the name written under `.plugness/schema/` (for example `project.schema.json`); `schema` is JSON Schema. |

The core writes the files (see CLI `schema export`). Example (non-normative):

```json
{"jsonrpc":"2.0","id":4,"method":"schema","params":{}}
{"jsonrpc":"2.0","id":4,"result":{"schemas":[{"kind":"Project","file":"project.schema.json","schema":{"type":"object"}}]}}
```

#### 2.4.5 `fmt` (optional)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-21 |
| Purpose | Normalize key order and indentation. |
| Timeout | `frontend.light_timeout` |

Params: `files` (array<string>, Y, paths relative to the root; empty array means "all source files of the frontend").

Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `changes` | array<object> | Y | Each `{"path": string, "changed": bool, "content": string\|null}`; `content` is the full new text when `changed` is `true`, else `null`. |
| `diagnostics` | array<Diagnostic> | Y | |

Example (non-normative):

```json
{"jsonrpc":"2.0","id":5,"method":"fmt","params":{"files":["plugness.yaml"]}}
{"jsonrpc":"2.0","id":5,"result":{"changes":[{"path":"plugness.yaml","changed":false,"content":null}],"diagnostics":[]}}
```

#### 2.4.6 `migrate` (optional)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-22 |
| Purpose | Plan the move of old `apiVersion` resources to a newer one. |
| Timeout | `frontend.light_timeout` |

Params: `files` (array<string>, Y), `targetVersion` (string, Y, for example `plugness/v1alpha1`).

Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `plan` | array<object> | Y | Each `{"path": string, "summary": string, "content": string}`; `content` is the full migrated text. |
| `diagnostics` | array<Diagnostic> | Y | |

A migration shall not change the meaning of any value. Example (non-normative):

```json
{"jsonrpc":"2.0","id":6,"method":"migrate","params":{"files":[],"targetVersion":"plugness/v1alpha1"}}
{"jsonrpc":"2.0","id":6,"result":{"plan":[],"diagnostics":[]}}
```

#### 2.4.7 `init` (optional)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-23 |
| Purpose | Files for a new project from a preset. Src: FR-YML-14, FR-ONT-12. |
| Timeout | `frontend.light_timeout` |

Params: `preset` (string, Y; YAML presets include `code-worker`, `reviewer`, `multi-agent`; both frontends provide `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic` equivalents).

Result: `files` (array<object>, Y): each `{"path": string, "content": string}`. An unknown preset shall return `-32602` with `data.reason` `unknown_preset`.

Example (non-normative):

```json
{"jsonrpc":"2.0","id":7,"method":"init","params":{"preset":"code-worker"}}
{"jsonrpc":"2.0","id":7,"result":{"files":[{"path":"plugness.yaml","content":"apiVersion: plugness/v1alpha1\n…"}]}}
```

#### 2.4.8 `explain` (optional)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-24 |
| Purpose | Explain a frontend-owned error code. |
| Timeout | `frontend.light_timeout` |

Params: `code` (string, Y, `PLG-nnnn`).

Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `code` | string | Y | Echo. |
| `cause` | string | Y | |
| `resolution` | string | Y | |
| `example` | string | Y | May be empty string. |

An unknown code shall return `-32602`, `data.reason` `unknown_code`. Example (non-normative):

```json
{"jsonrpc":"2.0","id":8,"method":"explain","params":{"code":"PLG-3104"}}
{"jsonrpc":"2.0","id":8,"result":{"code":"PLG-3104","cause":"Unknown key in spec.","resolution":"Fix the key name.","example":"tools: [Read]"}}
```

#### 2.4.9 `packs.list`, `packs.show`, `packs.eject` (optional)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-25 (`packs.list`), IF-FEP-26 (`packs.show`), IF-FEP-27 (`packs.eject`) |
| Purpose | Inspect and copy bundled packs. Src: FR-YML-10. |
| Timeout | `frontend.light_timeout` |

`packs.list` params: none. Result `packs` (array<object>, Y): each `{"name": string, "version": int, "contentSha256": string, "description": string}`. (Pack version is an integer)

`packs.show` params: `name` (string, Y), `version` (int, N; default: the version bundled). Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `name` | string | Y | |
| `version` | int | Y | |
| `contentSha256` | string | Y | Same value as in `packs.lock`. |
| `files` | array<object> | Y | Each `{"path": string, "content": string}`: the pack's resource documents. |

`packs.eject` params: `name` (string, Y), `version` (int, N). Result: `files` (array<object>, Y), each `{"path": string, "content": string}`: pack content rewritten as project resources, with a comment `# from: plugness:pack/<name>@<version>` per resource. The core writes the files; it shall not overwrite an existing file (reason `eject_target_exists`, exit code 1).

An unknown pack name or version shall return `-32602`, `data.reason` `unknown_pack`.

Example (non-normative):

```json
{"jsonrpc":"2.0","id":9,"method":"packs.list","params":{}}
{"jsonrpc":"2.0","id":9,"result":{"packs":[{"name":"starter","version":1,"contentSha256":"…","description":"Class presets, default Domain, L1, default Shield"}]}}
```

#### 2.4.10 `export` (optional)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-28 |
| Purpose | Render an IR as this frontend's files, for `plugness convert`. Src: FR-CNV-01 to 05. |
| Timeout | `frontend.compile_timeout` |
| Size limit | `frontend.max_output` |

Params: `ir` (object, Y, an IR as in 2.4.3).

Result: `files` (array<object>, Y): each `{"path": string, "content": string}`; `diagnostics` (array<Diagnostic>, Y).

The output shall be in expanded form: pack references, `rules:` shorthand, `$append:`, and class-level rules are not restored; the origin of each value is kept as a comment such as `# from: plugness:pack/starter@1`. Compiling the exported files shall give the same `resources` (same snapshot ID).

Example (non-normative):

```json
{"jsonrpc":"2.0","id":10,"method":"export","params":{"ir":{"irVersion":"plugness.dev/ir/v1alpha1","frontend":{"name":"yaml","version":"0.1.0","binarySha256":"…"},"inputs":[],"resources":[]}}}
{"jsonrpc":"2.0","id":10,"result":{"files":[{"path":"plugness.onto.ttl","content":"@prefix plg: …"}],"diagnostics":[]}}
```

#### 2.4.11 `query` (optional)

| Item | Specification |
| --- | --- |
| ID | IF-FEP-34 |
| Purpose | Run a read-only SPARQL query over the graph of the ontology frontend. Src: FR-ONT-12, ISS-C-19, ADR-040. |
| Capability flag | `query` in the `capabilities` of `handshake`. |
| Timeout | `frontend.light_timeout` |
| Size limit | `frontend.max_output` |

Params:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `sparql` | string | Y | One `SELECT` or `ASK` query, at most 64 KiB. |
| `graph` | enum(source,inferred) | N | `source` is the graph as written; `inferred` is the graph after inference. Default `inferred`. |
| `limit` | int | N | Maximum rows returned. Default 1000, range 1 to 10000. |

Result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `variables` | array<string> | Y | Variable names in order; empty for `ASK`. |
| `rows` | array<object> | Y | Each row maps a variable name to `{"type": enum(iri,literal,bnode), "value": string, "datatype": string\|null, "lang": string\|null}`. Empty for `ASK`. |
| `boolean` | bool\|null | Y | The answer for `ASK`; `null` for `SELECT`. |
| `truncated` | bool | Y | `true` when `limit` cut the rows. |
| `diagnostics` | array<Diagnostic> | Y | |

The frontend shall reject a query that can change data or reach outside the project (`INSERT`, `DELETE`, `LOAD`, `CLEAR`, `SERVICE`, or any other update or federation form). Errors: `-32602` with `data.reason` `sparql_syntax` (the query does not parse), `sparql_not_read_only` (a forbidden form), or `invalid_limit`. A query that exceeds `frontend.light_timeout` is ended by the core with reason `frontend_timeout`. A frontend that does not list `query` is answered by the core with `frontend_op_unsupported` (IF-FEP-11).

Example (non-normative):

```json
{"jsonrpc":"2.0","id":11,"method":"query","params":{"sparql":"SELECT ?b WHERE { ?b a plg:Blueprint }","graph":"inferred","limit":100}}
{"jsonrpc":"2.0","id":11,"result":{"variables":["b"],"rows":[{"b":{"type":"iri","value":"https://example.org/plugness#coder","datatype":null,"lang":null}}],"boolean":null,"truncated":false,"diagnostics":[]}}
```

### 2.5 Core-side obligations

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-FEP-29 | The core shall never let a frontend write files. For `fmt`, `migrate`, `init`, `schema`, `packs.eject`, and `export`, the frontend returns content and the core writes it. `packs.lock` is written only by the core operation `pack.lock` (3.5.7), from the hashes in `packs.list` and `packs.show` (ADR-040). For `migrate` and `fmt` the core shall write only after the user confirms or passes `--write`. | PROPOSED: keeps backup and confirmation logic in one place (the core), and matches | E: Given `plugness migrate` without `--write` When it runs Then no file changes. |
| IF-FEP-30 | `plugness validate --reproduce` shall send `compile` twice on separate frontend processes and compare the SHA-256 of the canonical JSON of `resources`. A difference shall be error `PLG-8101` with exit code 3. | FR-FEP-09 | U: Given a frontend that emits a random key order When `--reproduce` runs Then `PLG-8101` is reported. |
| IF-FEP-31 | Runtime paths (hook, session decision, daemon decision) shall not start a frontend. | FR-FEP-10; ADR-012. | E: Given a process monitor When 1000 hook calls run Then no `plugness-frontend-*` process starts. |
| IF-FEP-32 | A project shall use exactly one frontend. When `plugness.yaml` and `plugness.onto.ttl` both exist, `detect` shall find two entries and the core shall report `frontend_ambiguous` unless `--frontend` is given. | FR-FEP-05; entry file name from FR-ONT-01. | U: Given both entry files When no `--frontend` is given Then exit code 3 and both candidates are listed. |
| IF-FEP-33 | The core shall accept an IR directly with `--frontend ir` without starting a frontend, and shall apply the same checks as for a frontend IR. | FR-IR-10 | U: Given an IR JSON file When `validate --frontend ir` runs Then the result equals that of a frontend producing the same IR. |
| IF-FEP-35 | The core shall call `query` only when the frontend lists it in `capabilities`, shall expose it through the params `sparql`, `graph`, and `limit` of `ir.query` (3.5.2), and shall treat its result as read-only data that never changes a snapshot. | FR-ONT-12; ISS-C-19; ADR-040. | E: Given the ontology frontend When `ir.query` carries `sparql` Then the `query` result is returned and the snapshot ID is unchanged; Given the YAML frontend Then `frontend_op_unsupported`. |

---
## 3 Daemon JSON-RPC (IPC) and the Operation Catalog

Purpose. The daemon serves every operation of the common operation list to clients in any language. Parent: EI-20, EI-21, EI-24, FR-OPS-01, FR-OPS-02, FR-OPS-05, NFR-SEC-06, NFR-SEC-07. Source: Baseline. Milestone M4 (daemon features), M0 (operation shapes).

### 3.1 Transport and framing

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-IPC-01 | On Linux the daemon shall listen on a Unix domain socket. On Windows it shall listen on a named pipe. TCP shall not be offered. | Baseline | E: Given a running daemon on each OS When a TCP scan runs Then no daemon port is open. |
| IF-IPC-02 | The endpoint location shall be derived from `PLUGNESS_HOME`. Linux path: `<PLUGNESS_HOME>/plugness.sock`. Windows pipe name: `\\.\pipe\plugness-<first 16 hex digits of SHA-256 of the lower-cased absolute PLUGNESS_HOME>`. When `PLUGNESS_HOME` is unset the default home is `<project root>/.plugness/state/run`. | The file and pipe names and the default are PROPOSED. | E: Given `PLUGNESS_HOME=/tmp/h` When the daemon starts Then `/tmp/h/plugness.sock` exists. |
| IF-IPC-03 | The endpoint shall be accessible to the current OS user only: socket file mode `0600` inside a directory of mode `0700`; Windows pipe with a DACL that grants access to the current user's SID only and sets `PIPE_REJECT_REMOTE_CLIENTS`. | EI-20, NFR-SEC-06. The mode and flag are PROPOSED concretizations. | I: Given the endpoint When its ACL is read Then only the current user has access. |
| IF-IPC-04 | Messages shall be JSON-RPC 2.0, one per line, UTF-8, terminated by `\n`, no raw newline inside a message. A line longer than `ipc.max_line` (8 MiB, PROPOSED, [PD-C02]) shall close the connection after error `-32600`. | EI-20. The limit is PROPOSED. | U: Given a 9 MiB line When sent Then the daemon replies `-32600` and closes. |
| IF-IPC-05 | The daemon shall support requests with and without `id`. A message without `id` is a notification and shall receive no response. Responses to concurrent requests may arrive out of order and shall carry the request `id`. | JSON-RPC 2.0. | C: Given two concurrent requests When the second finishes first Then its response arrives first with its own `id`. |

### 3.2 Version handshake, roles, operator token

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-IPC-06 | The first message on a connection shall be a request `ipc.hello`. Any other method before a successful `ipc.hello` shall be answered with error `ipc_not_initialized` (`-32010`). If no `ipc.hello` arrives within `ipc.hello_timeout` (5 s, PROPOSED, [PD-C02]) the daemon shall close the connection. | the method name and timeout are PROPOSED. | U: Given a new connection When `config.validate` is sent first Then the error code is `-32010`. |
| IF-IPC-07 | `ipc.hello` shall carry the client's IPC protocol version (integer, this release `1`). If it differs from the daemon's, the daemon shall answer error `ipc_version_mismatch` (`-32011`) with `data.daemon_protocol`, and close the connection. | EI-21. | U: Given a client with protocol 2 When it connects Then the error is `-32011` and the connection closes. |
| IF-IPC-08 | `ipc.hello` shall carry `role` equal to `agent` or `operator`. A connection with role `operator` shall present the operator token. A missing or wrong token shall be answered with error `ipc_unauthorized` (`-32012`) and the connection shall close. The daemon shall compare tokens in constant time. | Baseline. | F: Given a wrong token When `ipc.hello` is sent with role `operator` Then `-32012` and close; no operator method runs. |
| IF-IPC-09 | The operator token shall be 32 random bytes from the OS secure random source, written as 64 lower-case hex digits to the file `<PLUGNESS_HOME>/operator.token` with mode `0600` (Windows: DACL for the current user only) when `plugness serve` starts. The file shall be located outside every Workcell and outside the project working tree that a Workcell exposes. The token shall be regenerated at each daemon start. The token shall never be written to the Trail, logs, error messages, or environment variables. | Baseline: the token file is outside the Workcell and the Fence blocks Agent reads. Format, rotation, and file name are PROPOSED. The `PLUGNESS_*` rule forbids passing it through the environment. | I: Given the Trail and logs after 100 calls When searched for the token Then it is absent. |
| IF-IPC-10 | A CLI operator command that talks to a running daemon shall read the token from `operator.token` itself. Library `open` shall accept the token path only through an explicit option. The token shall not be accepted through a command-line argument. | PROPOSED: avoids exposure in process listings. | U: Given the CLI When a token is passed as an argument Then it is rejected with exit code 2. |
| IF-IPC-11 | With role `agent`, `ipc.hello` shall carry `session` (the `PLUGNESS_SESSION` value) and `token`, the per-session capability token. The daemon shall issue the token at session start (32 random bytes from the OS secure random source, 64 lower-case hex digits), shall store it in the Session Volume in a file readable by the host process only, shall compare it in constant time, and shall bind the connection to that session's Domain and Blueprint; the Blueprint determines which delegation methods are allowed (5.3). A missing or wrong token, an unknown session, or a session in a terminal state shall be answered with `ipc_unauthorized` (`-32012`) and the connection shall close. The token shall never be written to the Trail, logs, error messages, or environment variables. | ADR-026 (accepted; ISS-C-03). Token form PROPOSED. | F: Given a wrong session token When `ipc.hello` is sent with role `agent` Then `-32012` and close, and no method runs. E: Given a session without `Blueprint.delegate` When it calls `task.delegate` Then error `not_authorized`. |
| IF-IPC-12 | Operator-only methods (3.4, column Role) shall be answered with `ipc_forbidden` (`-32013`) on a connection with role `agent`. The daemon shall record the attempt in the Trail with type `decision` and reason `operator_op_from_agent`. | NFR-SEC-07. Error code and Trail reason are PROPOSED. | E: Given an agent connection When `approval.decide` is sent Then `-32013` and one Trail record. |

`ipc.hello` params:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `protocol` | int | Y | |
| `role` | enum(agent,operator) | Y | |
| `token` | string | N | Required for both roles: the operator token when `role` is `operator` (IF-IPC-08), the per-session token when `role` is `agent` (IF-IPC-11). 64 hex digits. |
| `session` | SessionId | N | Required when `role` is `agent`. Rejected as `invalid_params` when `role` is `operator`. |
| `client` | object | Y | `{"name": string, "version": string, "language": enum(rust,node,python,other)}` |

`ipc.hello` result:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `protocol` | int | Y | |
| `daemon_version` | string | Y | Plugness semver. |
| `role` | string | Y | Granted role. |
| `connection_id` | string | Y | |
| `domain` | DomainId\|null | Y | Domain of the bound session for role `agent`; `null` for `operator`. |

Example (non-normative):

```json
{"jsonrpc":"2.0","id":1,"method":"ipc.hello","params":{"protocol":1,"role":"operator","token":"<64 hex digits>","client":{"name":"my-ide","version":"1.0","language":"other"}}}
{"jsonrpc":"2.0","id":1,"result":{"protocol":1,"daemon_version":"0.1.0","role":"operator","connection_id":"c-7","domain":null}}
```

### 3.3 Errors

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-IPC-13 | A failure of the operation itself (configuration error, denied by policy, state conflict) shall be returned as a normal `result` containing the envelope of 1.6 with `status: "error"`. A JSON-RPC `error` object shall be used only for protocol-level failures: `-32700`, `-32600`, `-32601`, `-32602`, `-32603` (standard), `-32010` `ipc_not_initialized`, `-32011` `ipc_version_mismatch`, `-32012` `ipc_unauthorized`, `-32013` `ipc_forbidden`, `-32014` `ipc_cancelled`, `-32015` `ipc_busy`. | the split and the codes are PROPOSED. | C: Given `config.validate` on an invalid project When called over IPC Then `result.status` is `error` and no `error` member is present. |
| IF-IPC-14 | Every JSON-RPC error shall carry `data` with `reason` (string) and, when a Plugness code exists, `plg` (`PLG-nnnn`). | PROPOSED. | U: Given an unknown method When called Then `error.data.reason` is `method_not_found`. |
| IF-IPC-15 | The daemon shall reject `params` that contain an unknown key with `-32602` and `data.reason` `invalid_params`. | PROPOSED, consistent with strict schemas (FR-IR-02). | U: Given an extra key When sent Then `-32602`. |
| IF-IPC-16 | A request cancellation shall be sent as the notification `ipc.cancel` with `params: {"id": <request id>}`. Cancellation is a termination request (not a confirmation). The daemon shall answer the cancelled request with error `ipc_cancelled` when the operation stopped, or with the normal result if it had already finished. | Baseline; name PROPOSED. | F: Given a long `knowledge.build` When `ipc.cancel` is sent Then the response is `-32014` or a complete result, never partial data. |

### 3.4 Method map (1:1 with the common operation list)

Columns "Library" and "CLI" follow the common operation list (Library names follow 6.2). Role: `op` operator only; `ag` agent role allowed (an operator may call these too); `host` called by the hook process (connects with role `agent`). "MCP" lists the tool that exposes the same operation to agents.

| IPC method | Library | CLI | MCP tool | Role | Operation group |
| --- | --- | --- | --- | --- | --- |
| `config.validate` | `pg.validate()` | `plugness validate` | | op | configuration |
| `config.plan` | `pg.plan()` | `plugness plan` | | op | configuration |
| `config.apply` | `pg.apply()` | `plugness apply` | | op | configuration |
| `config.drift` | `pg.drift()` | `plugness drift` | | op | configuration |
| `config.explain` | `pg.explain()` | `plugness explain` | | op | configuration |
| `config.diff` | `pg.diff()` | `plugness diff` | | op | configuration (FR-OPS-01) |
| `config.freeze` | `pg.freeze()` | `plugness freeze` | | op | configuration (FR-OPS-01) |
| `config.convert` | `pg.convert()` | `plugness convert` | | op | configuration (FR-OPS-01) |
| `golden.verify` | `pg.goldenVerify()` | `plugness golden verify` | | op | configuration; method name PROPOSED |
| `reader.query` | `pg.reader.query()` | `plugness read` | `plugness_read` | ag | query |
| `ir.query` | `pg.ir.query()` | (none) | | op | query (FR-IR-15) |
| `session.run` | `pg.run()` | `plugness run` | | op | session |
| `session.resume` | `pg.resume()` | `plugness run --resume` | | op | session |
| `session.result` | `session.result()` | (`run` waits) | | op | session; PROPOSED |
| `hook.decide` | `pg.hook.decide()` (test support, 3.5.8) | `plugness hook <host> <event>` | | host; op (test support) | decision |
| `live.get` | `pg.live.get()` | `plugness live get` | | op | live |
| `live.set` | `pg.live.set()` | `plugness live set` | | op | live |
| `live.history` | `pg.live.history()` | `plugness live history` | | op | live |
| `control.send` | `session.control.*` | `plugness control …` | | op | control |
| `approval.list` | `pg.approvals.list()` | (`approve`/`deny` list mode) | | op | approval |
| `approval.decide` | `pg.approvals.decide()` | `plugness approve` / `deny` | | op | approval |
| `ledger.list` | `pg.ledger.list()` | `plugness ledger ls` | `plugness_status` | ag | ledger |
| `ledger.show` | `pg.ledger.show()` | `plugness ledger show` | `plugness_status` | ag | ledger |
| `task.delegate` | `pg.tasks.delegate()` | `plugness task delegate` | `plugness_delegate` | ag (main) | delegation |
| `task.collect` | `pg.tasks.collect()` | `plugness task collect` | `plugness_collect` | ag (main) | delegation |
| `task.accept` | `pg.tasks.accept()` | `plugness task accept` | `plugness_accept` | ag (main) and op | delegation |
| `task.request_changes` | `pg.tasks.requestChanges()` | `plugness task changes` | `plugness_request_changes` | ag (main) | delegation |
| `task.cancel` | `pg.tasks.cancel()` | `plugness task cancel` | `plugness_cancel` | ag (main) and op | delegation |
| `task.control` | (internal; operators use `control.send`) | (none) | `plugness_control` | ag (main) | delegation |
| `task.submit` | `pg.tasks.submit()` | `plugness task submit` | | op | delegation |
| `link.call` | (internal) | (none) | `plugness_link` | ag | delegation |
| `task.report_done` | (internal) | (none) | `plugness_report_done` | ag (sub) | delegation |
| `hub.send` | `pg.hub.send()` | `plugness hub send` | `plugness_hub_send` | ag | hub |
| `note.append` | (internal) | (none) | `plugness_note_append` | ag | notes; ADR-023 |
| `knowledge.build` | `pg.knowledge.build()` | `plugness knowledge build` | | op | knowledge |
| `knowledge.search` | `pg.knowledge.search()` | `plugness knowledge search` | `plugness_knowledge_search` | ag | knowledge |
| `trail.verify` | `pg.trail.verify()` | `plugness trail verify` | | op | trail |
| `trail.query` | `pg.trail.query()` | `plugness trail query` | | op | trail |
| `trail.replay` | `pg.trail.replay()` | `plugness trail replay` | | op | trail |
| `doctor.run` | `pg.doctor()` | `plugness doctor` | | op | check |
| `cache.purge` | `pg.cache.purge()` | `plugness cache purge` | | op | cache |
| `watch.metrics` | `pg.watch.metrics()` | `plugness watch` | | op | watch |
| `serve.start` | `pg.serve()` | `plugness serve` | | op | daemon |
| `backend.test` | (none) | `plugness backend test` | | op | development |
| `ext.test` | (none) | `plugness ext test` | | op | development |
| `conformance.call` | `pg.conformance.call()` | `plugness conformance call` | | op | test support (ADR-040) |
| `conformance.bless` | `pg.conformance.bless()` | `plugness conformance bless` | | op | test support (ADR-040) |
| `pack.list` | (none) | `plugness pack list` | | op | frontend; CLI form PROPOSED to expose `packs.list` |
| `pack.show` | (none) | `plugness pack show` | | op | frontend |
| `pack.eject` | (none) | `plugness pack eject` | | op | frontend |
| `pack.lock` | `pg.packs.lock()` | `plugness pack lock` | | op | frontend; the core writes `packs.lock` (ADR-040) |
| `schema.export` | (none) | `plugness schema export` | | op | frontend |
| `fmt` | (none) | `plugness fmt` | | op | frontend |
| `migrate` | (none) | `plugness migrate` | | op | frontend |
| `init` | (none) | `plugness init` | | op | frontend |
| `events.subscribe` | `session.events()` | (none) | | ag, op | stream; PROPOSED |
| `events.unsubscribe` | (iterator close) | (none) | | ag, op | stream; PROPOSED |

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-IPC-17 | The daemon shall implement every method in the table above. The daemon, the library, and the CLI shall call the same `plugness-api` function for each operation, with no operation-specific logic added in any surface. | CON-1; FR-OPS-01. | C: Given the vector set (NFR-DC-03) When run through Rust, Node, Python, CLI, and daemon Then the outputs are equal after normalizing time, process ID, and path separators. |
| IF-IPC-18 | An operation's result over IPC shall be the envelope of 1.6, equal in structure to the CLI `--json` output and the library return value. | FR-OPS-02; EI-2. | C: Given the same request When run by CLI `--json` and over IPC Then `data` and `diagnostics` are equal after normalization. |
| IF-IPC-19 | When no daemon is reachable, a CLI or library call shall run the operation in a short-lived in-process call of the core with the same result. The only operation that requires a daemon is `serve.start`. | FR-OPS-05; NFR-AVL-02. | E: Given no daemon When `plugness read role` runs Then the result equals the one obtained through a daemon. |
| IF-IPC-20 | `serve.start` sent to a running daemon shall return a normal result `{"started": false, "reason": "already_running", "pid": int, "endpoint": string}`. | PROPOSED: gives the method a defined remote behavior. | U: Given a running daemon When `serve.start` is sent Then `started` is `false`. |

### 3.5 Operation catalog (params and data)

The tables give each operation's `params` and the `data` member of the envelope. Common params accepted by every operation: `root` (string, N, project root; default: the daemon's project) and `domain` (DomainId, N where the operation is Domain-scoped; for agent connections it is fixed to the bound session's Domain, and a different value shall be rejected as `domain_mismatch`). Storage-facing operations require the Domain (AC-DOM-5); where the table marks `domain` as `Y`, a missing value is `invalid_params`.

#### 3.5.1 Configuration operations

| Method | Params | Data |
| --- | --- | --- |
| `config.validate` | `frontend`: string, N (a frontend name, or `ir`); `ir_path`: string, N (required when `frontend` is `ir`); `reproduce`: bool, N, default `false`; `set`: array<string>, N; `blueprint`: string, N | `snapshot_id`: Hash; `irVersion`: string; `frontend`: `{name, version, binarySha256}`; `counts`: object (resource kind to int); `reproduced`: bool\|null (null unless `reproduce`); `pack_warnings`: array<string> |
| `config.plan` | `host`: enum(claude,codex), Y; `blueprint`: string, N; `set`: array<string>, N | the object of Annex B Section 7.4.2 (one shape for `plan --json` and `config.plan`): `snapshot_id`, `ir_version`, `resolver_version`, `host` (`{name, version, version_range, manifest_version}`), `blueprint`, `components`, `files`, `plugness_tools`, `suggestions`, `proposals`, `diagnostics`, `result` (`{status, errors, warnings}`) |
| `config.apply` | `host`: enum(claude,codex), Y; `blueprint`: string, N; `confirmed`: bool, Y (the CLI prompts; `--yes` sets `true`); `dry_run`: bool, N, default `false` | `files`: array of `{path, action, sha256_after}`; `backups`: array<string> (paths under `.plugness/state/backups/`); `applied_record`: string (path of `applied.json`); `snapshot_id`: Hash |
| `config.drift` | `host`: enum(claude,codex), N (default: all applied hosts) | `drifted`: bool; `files`: array of `{path, state: enum(ok,modified,missing,stale_snapshot), expected_sha256: string, actual_sha256: string\|null}` |
| `config.explain` | exactly one of: `code`: string; or `rule`: string with `session`: SessionId; or `compile`: bool `true` | For `code`: `{code, cause, resolution, example, owner: enum(core,frontend)}`. For `rule`: `{rule_id, outcome: enum(not_targeted,condition_not_met,capability_unavailable,applied,unknown), evidence: array of Trail record refs}` (the three reasons of plus applied and unknown). For `compile`: `{resources: array of {kind, name, from: string}}` (the expansion of `rules:` shorthand into Blueprint, Policy, Check) |
| `config.diff` | `a`: string, Y; `b`: string, Y (each a snapshot ID, a golden image ID, or a path to a golden image file) | `equal`: bool; `changes`: array of `{kind, name, key_path, change: enum(added,removed,changed), before: any, after: any}` (IR level, `origin` ignored) |
| `config.freeze` | `out`: string, N (default `.plugness/golden/`) | `golden_id`: Hash; `path`: string; `includes`: `{packs_lock: bool, frontends_lock: bool, manifest_version: string}` |
| `config.convert` | `to`: string, Y (target frontend); `out`: string, Y | `files`: array<string>; `snapshot_id`: Hash; `roundtrip_verified`: bool |
| `golden.verify` | `golden_id`: string, Y | `equal`: bool; `differences`: array (same item shape as `config.diff` `changes`) |

#### 3.5.2 Query operations

`reader.query` params (Src: FR-RDR-01):

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `operation` | enum(role,effective_config,provenance,run_config,diagnostics,list) | Y | |
| `role` | string | N | Required for `role`, `effective_config`. |
| `phase` | Phase | N | For `effective_config`. |
| `task_conditions` | object | N | Conditions known at query time. If conditions needed by a rule are absent, that rule's `evaluation` is `pending` (FR-RDR-05). |
| `include` | array<string> | N | Scope selectors (for example `rules`, `effects`, `origin`). |
| `rule_id` | string | N | For `provenance` (one of `rule_id` or `key_path`). |
| `key_path` | string | N | For `provenance`. |
| `attempt_id` | AttemptId | N | Required for `run_config`. |
| `kind` | string | N | For `list`. |
| `filter` | object | N | For `list`. |
| `cursor` | string | N | Continuation token from a previous partial response. |
| `snapshot` | string | N | `latest` (default) or a snapshot ID. A started run uses its own snapshot (FR-RDR-10). |

`reader.query` data (the Reader response; FR-RDR-03, FR-RDR-04, FR-RDR-06):

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `status` | enum(ok,partial,error) | Y | |
| `cause` | enum(absent,config_error,access_denied,reader_failure)\|null | Y | Non-null only when `status` is `error`. A failure shall never be returned as an empty list. |
| `snapshot_id` | Hash | Y | |
| `complete` | bool | Y | `false` with a `cursor` when partial. |
| `cursor` | string\|null | Y | |
| `diagnostics` | array<Diagnostic> | Y | |
| `runtime_application` | enum(not_checked,enforced,declared_only,unsupported) | Y | `enforced` only when the host or the Trail confirmed it. |
| `result` | object | Y | Operation-specific body. Items that carry conditions include `evaluation`: enum(matched,not_matched,pending). Secrets appear as `secret://name` references or masks. |

`ir.query` params (PROPOSED shape; FR-IR-15 states only "filter and reachability queries"):

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `snapshot` | string | N | Default `latest`. |
| `select` | object | N | `{"kind": string, "name": string, "where": array of {"path": string, "op": enum(equals,in,matches), "value": any}}`. |
| `reachable` | object | N | `{"from": {"kind": string, "name": string}, "via": array<string>}` where `via` names reference fields such as `links`, `delegate`, `policy`. |
| `sparql` | string | N | A read-only SPARQL query, forwarded to the frontend method `query` (2.4.11, IF-FEP-35). Exclusive with `select` and `reachable`. Without the capability `query` the result is `frontend_op_unsupported`. |
| `graph` | enum(source,inferred) | N | With `sparql` only. Default `inferred`. |
| `limit` | int | N | With `sparql` only. Default 1000, range 1 to 10000. |

Data: `nodes` (array of `{kind, name}`), `edges` (array of `{from, to, via}`), `complete` (bool). With `sparql`: the `query` result of 2.4.11 in place of `nodes` and `edges`.

#### 3.5.3 Session operations

| Method | Params | Data |
| --- | --- | --- |
| `session.run` | `blueprint`: string, Y; `domain`: DomainId, Y (AC-DOM-1); `brief`: `{from: string, values: object}`, Y (or `brief_file`: path); `host`: enum(claude,codex), N (default: from Blueprint/Project); `golden`: string, N; `set`: array<string>, N; `epoch`: int, N (reserved for Main Agent sessions) | `session_id`: SessionId; `task_id`: TaskId; `attempt_id`: AttemptId; `fingerprint`: Hash; `state`: TaskState; `enforcement`: `{required: Level\|null, measured: Level}` |
| `session.resume` | `session_id`: SessionId, N; `task_id`: TaskId, N (exactly one) | same as `session.run`. Both return when the session has started; a task that waits for acceptance ends the run with the state `awaiting_acceptance` |
| `session.result` | `session_id`: SessionId, Y; `wait`: bool, N, default `true`; `timeout_ms`: int, N | `final`: bool; `status`: enum(done,failed,cancelled,waiting,checking,running); `reason`: string\|null; `evidence`: array; `artifacts`: array<string> (artifact keys) |

`hook.decide`:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `host` | enum(claude,codex) | Y | |
| `event` | string | Y | Host event name as given to `plugness hook`. |
| `payload` | object | Y | Adapter input: the host JSON read from the hook's standard input. Opaque to the daemon protocol. `[UNVERIFIED:G0-01]` |
| `session` | SessionId | N | If the host did not give it, the adapter extracts it. |
| `domain` | DomainId | N | Default: `Project` default Domain (FR-DOM-05). |

Data: `decision`: Decision; `reason`: string (for example `rule:<id>`, `no_rule`, `stopped`, `domain_mismatch`); `rule_id`: string|null; `snapshot_id`: Hash; `live_revision`: int; `trail_seq`: int; `directives`: array<string> (Steering or re-injection blocks to add, rendered as `<plugness-directive …>`); `shield`: enum(pass,flag,block)|null. The record is written to the Trail before this result is returned (FR-DEC-06). `hook.decide` is also a test-support operation (3.5.8).

#### 3.5.4 Live, control, approval

| Method | Params | Data |
| --- | --- | --- |
| `live.get` | `scope`: enum(domain,session), Y; `id`: string, N (Domain ID or SessionId; default: the connection's own) | `revision`: int; `values`: object; `effective`: object (start combined with Live per `x-plugness-merge`) |
| `live.set` | `scope`: enum(domain,session), Y; `id`: string, N; `key_path`: string, Y (the Live key: `<Kind>/<name>:<keyPath>` or the reserved key `control.<name>`; Annex B RS-LIVE-09); `value`: any, Y; `approval_id`: RequestId, N (required for fields of grade `approval`) | `revision`: int; `previous`: any; `applied_at_point`: ApplyPoint; `effective`: any. An `immutable` field (reason `immutable_field`), an unknown field (reason `schema_invalid`), or a relaxation beyond the start value (reason `relaxation_beyond_start`) returns `status: error` with the reason in a diagnostic |
| `live.history` | `scope`: enum(domain,session), N; `from_revision`: int, N, default 1; `limit`: int, N, default 100, at most 1000 | `entries`: array of `{revision, time, scope, key_path, before, after, issuer, approval_id}`; `complete`: bool |
| `control.send` | `session`: SessionId, Y; `command`: enum(stop,pause,resume,steer,change-class), Y; `text`: string, N (required for `steer`); `class`: string, N (required for `change-class`); `clear_steer`: string, N (only with `resume`: the ID of the steering block to lift) | `revision`: int; `state`: string (for `stop`: `stopping` until termination is confirmed); `apply_point`: ApplyPoint |
| `approval.list` | `status`: enum(pending,approved,denied,timed_out), N, default `pending`; `session`: SessionId, N | `requests`: array of `{request_id, session, domain, tool, summary, created, expires, status}` |
| `approval.decide` | `request_id`: RequestId, Y; `decision`: enum(approve,deny), Y; `reason`: string, N | `request_id`; `status`; `trail_seq`: int. An approval is valid for one request only |

Note on `steer`: a steering block is lifted by the Control command `resume` with `clear_steer` set to the block ID (ISS-C-12, ADR-044). No command is added, so the fixed command list of AC-CTL-1 is unchanged.

#### 3.5.5 Ledger and delegation

| Method | Params | Data |
| --- | --- | --- |
| `ledger.list` | `state`: TaskState, N; `parent_task_id`: TaskId, N; `limit`: int, N, default 100, at most 1000; `cursor`: string, N | `tasks`: array of Task summary (below); `complete`: bool; `cursor`: string\|null |
| `ledger.show` | `task_id`: TaskId, Y | `task`: Task (below); `attempts`: array of Attempt |
| `task.delegate` | as MCP `plugness_delegate` input (5.2.1) plus `epoch`: int (required for an agent caller; the MCP server fills it from the session; absent for an operator caller) | `task_id`, `handle`, `contract_version`, `state` |
| `task.collect` | `task_id`, `epoch` (agent caller) | as `plugness_collect` output |
| `task.accept` | `task_id`, `attempt_id`, `rationale`, `epoch` (agent caller) | `state`, `rejected_reason` |
| `task.request_changes` | `task_id`, `changes`, `mode`, `epoch` (agent caller) | `contract_version` |
| `task.cancel` | `task_id`, `epoch` (agent caller) | `state` |
| `task.control` | `task_id`, `command`: enum(stop,pause,resume,steer,change-class), `text`, `class`, `clear_steer`, `epoch` (agent caller) | as `control.send` |
| `task.submit` | `text`: string, Y; `task_type`: string, N; `inputs`, `done_criteria`, `scope`, `base_commit`, N | as `task.delegate`, or the approval request of the human review when no Blueprint was chosen |
| `link.call` | `to`: Blueprint name or Handle, Y; `input`: object, Y | the checked answer of the called Agent |
| `task.report_done` | `task_id`, `summary`, `artifacts`, `evidence`, plus optional `uncertain`, `next_step` | `state` |
| `hub.send` | `to`: Handle, Y; `type`: enum(assign,amend,question,progress,submit,cancel), Y; `payload`: object, Y; `task_id`: TaskId, N (default: the connection's task) | `message_id`: MessageId; `queued`: bool |
| `note.append` | `name`: string, Y; `text`: string, Y (as MCP `plugness_note_append`, IF-MCP-28) | `index`: int; `entry_hash`: string; `bytes`: int |

Task (Src: NFR-DATA-01): `task_id`, `domain`, `parent_task_id`, `blueprint`, `contract_version`, `state`, `reason` (string|null), `epoch`, `lease_owner`, `lease_expires`, `attempt_count`, `created`, `updated`, `origin` (enum(plugness,host)). Attempt (NFR-DATA-02): `attempt_id`, `task_id`, `contract_version`, `session_id`, `host`, `fingerprint`, `started`, `ended`, `outcome` (enum(submitted,aborted,lost)|null), `artifact_keys`. Times are RFC 3339 UTC strings.

#### 3.5.6 Knowledge, trail, check, cache, watch, daemon, development

| Method | Params | Data |
| --- | --- | --- |
| `knowledge.build` | `name`: string, N (a `Knowledge` resource; default all) | `index_version`: string; `documents`: int; `chunks`: int |
| `knowledge.search` | `query`: string, Y; `k`: int, N, default 5, 1 to 50; `index_version`: string, N (agents get the session's fixed version; a call in the role `agent`, or an operator call that names a `session`, with an `index_version` other than the version fixed to that session is rejected with `PLG-9023` (`immutable_start_value`) and no search runs) | `index_version`; `results`: array of `{doc_id, version, location: {file, line_start, line_end}, snippet, score}`; `score` is an integer in thousandths |
| `trail.verify` | `domain`: DomainId, N (default all); `head_hash`: Hash, N (an externally pinned head) | `ok`: bool; `domains`: array of `{domain, records: int, head_hash: Hash, first_mismatch_seq: int\|null, cause: string\|null (gap, prev_mismatch, hash_mismatch, payload_mismatch, or head_mismatch), pinned_head_matches: bool\|null}` |
| `trail.query` | `domain`: DomainId, Y; `type`: string, N (one of the Trail record types of Annex E); `session`, `task`, `attempt`: string, N; `from_seq`: int, N; `limit`: int, N, default 100, at most 1000 | `records`: array of Trail record (`seq, domain, type, time, session, task, attempt, actor, live_revision, payload, prev_hash, hash`); `complete`: bool |
| `trail.replay` | `session`: SessionId, Y | `replayed`: int; `mismatches`: array of `{seq, expected, actual}`; `completeness`: enum(full,digest_only) (`full` only when `payload: full` was kept) |
| `doctor.run` | `probe`: bool, N, default `false`; `require`: Level, N | `checks`: array of `{id, status: enum(ok,warn,fail), message}`; `components`: array of `{component, mode, mechanism, declared: Level\|null, measured: Level\|null, probe: enum(measured,failed,declared_only,not_run)}`; `residual_risk`: array<string> (for example `self_approval`); `unmanaged_sessions`: array<string>; `required_met`: bool\|null |
| `cache.purge` | `scope`: object, N (`{blueprint?: string, older_than?: string}`) | `purged`: int |
| `watch.metrics` | `names`: array<string>, N; `window`: string, N (for example `15m`) | `metrics`: array of `{name, unit, labels: {domain, blueprint, session}, value, time}`; `alarms`: array of `{rule, state, since}` |
| `serve.start` | (none) | `pid`, `endpoint`, `started` |
| `backend.test` | `name`: string, Y; `interface`: string, N | `passed`: bool; `tests`: array of `{id, result: enum(pass,fail,skip), message}` |
| `ext.test` | `name`: string, Y | `passed`: bool; `tests`: as above |

#### 3.5.7 Frontend-backed operations

| Method | Params | Data |
| --- | --- | --- |
| `pack.list` | (none) | `packs`: array of `{name, version, contentSha256, description}` |
| `pack.show` | `name`: string, Y; `version`: int, N | as FEP `packs.show` result |
| `pack.eject` | `name`: string, Y; `version`: int, N | `written`: array<string> (paths) |
| `pack.lock` | `check`: bool, N, default `false` (compare only; write nothing) | `packs`: array of `{name, version, contentSha256}` (the entries of `packs.lock` after the call); `written`: bool; `changed`: array<string> (names of packs whose hash differs from the recorded one) |
| `schema.export` | (none) | `written`: array<string> (paths under `.plugness/schema/`) |
| `fmt` | `files`: array<string>, N; `check`: bool, N, default `false` | `changed`: array<string>; `written`: bool |
| `migrate` | `files`: array<string>, N; `target_version`: string, N; `write`: bool, N, default `false` | `plan`: array of `{path, summary}`; `written`: bool |
| `init` | `preset`: string, N, default `starter`; `frontend`: string, N | `written`: array<string> |

If the selected frontend does not list the matching capability, the result is `status: error` with reason `frontend_op_unsupported` (IF-FEP-11).

#### 3.5.8 Test-support operations

These operations serve conformance and library tests (ADR-040). `hook.decide` is defined in 3.5.3.

| Method | Params | Data |
| --- | --- | --- |
| `conformance.call` | `operation`: string, Y (a method name of 3.4, except `serve.start`, `conformance.call`, and `conformance.bless`); `params`: object, Y; `clock`: string, N (an RFC 3339 time passed to the core instead of the current time); `normalize`: bool, N, default `true` | `envelope`: the envelope of 1.6 returned by the operation; `normalized`: array<string> (names of the fields that were normalized: time, process ID, path separators) |
| `conformance.bless` | `paths`: array<string>, Y (conformance vector files, relative to `root`); `reason`: string, Y; `dry_run`: bool, N, default `false` | `files`: array of `{path, changed: bool}`; `written`: bool |

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-IPC-26 | The methods `conformance.call` and `conformance.bless`, and the library function `hook.decide`, shall be callable only on a connection with role `operator`. On a connection with role `agent` they shall be answered with `ipc_forbidden` (`-32013`). The one exception is the IPC method `hook.decide` called by the hook process for its own session (3.5.3). | ADR-040 (d); NFR-SEC-07. | F: Given an agent connection When `conformance.bless` is sent Then `-32013` and no file changes. |
| IF-IPC-27 | `conformance.call` shall run the named operation through the same `plugness-api` function as every other surface and shall add no logic. `conformance.bless` shall rewrite only the `expected` member of the named vector files with the output of `conformance.call`, shall write nothing when `dry_run` is `true`, and shall report each file with `changed`. | ADR-040 (d); CON-1. | C: Given a vector whose expected output is stale When `conformance.bless` runs Then only `expected` changes; Given `dry_run` true Then no file changes. |

### 3.6 Events and streams

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-IPC-21 | `events.subscribe` with `{"session": SessionId, "from_seq": int\|null}` shall return `{"subscription": string}` and then the daemon shall send notifications `events.event` with `params: {"subscription": string, "event": Event}`. `from_seq: null` means "from now". `events.unsubscribe` with `{"subscription": string}` ends the stream. Closing the connection ends all its subscriptions. | Baseline. Method names PROPOSED. | E: Given a running fake-host session When a client subscribes Then it receives `decision` events in order of `seq`. |
| IF-IPC-22 | An `Event` shall have: `seq` (int, strictly increasing per session), `time` (RFC 3339 UTC), `domain`, `session`, `type`, `data`. `type` shall be one of `decision`, `approval_request`, `config_applied`, `turn_started`, `turn_ended`, `check`, `state_change`, `host_output`, `error`. | Field names PROPOSED. | U: Given any event When validated against the schema Then it passes. |
| IF-IPC-23 | The event `data` shapes shall be: `decision` `{tool, decision, rule_id, reason, live_revision}`; `approval_request` `{request_id, tool, summary, expires}`; `config_applied` `{revision, changes}`; `turn_started` `{turn}`; `turn_ended` `{turn, usage}`; `check` `{result: enum(pass,fail,error), detail}`; `state_change` `{from, to, reason}`; `host_output` `{stream: enum(stdout,stderr,message), text}`; `error` `{plg, reason, message}`. Termination confirmation of a stop or cancel shall be a `state_change` event. | Shapes PROPOSED. | U: Given a `stop` command When the host exits Then a `state_change` to `cancelled` is emitted after the `stopping` one. |
| IF-IPC-24 | A subscriber that cannot keep up shall not block the daemon. The daemon shall buffer at most 10 000 events per subscription (PROPOSED, [PD-C02]); on overflow it shall send one `error` event with reason `events_dropped` and end the subscription. A client may resume with `from_seq`. | PROPOSED backpressure rule. | F: Given a stalled client When 20 000 events are produced Then the subscription ends with `events_dropped` and the daemon stays responsive. |
| IF-IPC-25 | Secret values shall not appear in any event (AC-CRB-5). `host_output` text shall pass the same masking as the Trail. | AC-CRB-5. | P: Given random secret strings in host output When streamed Then none appears unmasked. |

### 3.7 Daemon-hosted services (informative)

The daemon hosts the Work Dispatcher, Agent Scaler, Hub, Egress Proxy, connector gateway, approval queue, and Agent Watch (FR-OPS-05). Their external interfaces are: Hub through `hub.send` and the Hub message schema (5.2.9); Egress Proxy and connector gateway in Section 10; approval queue through `approval.*`; Watch through `watch.metrics` and the `MetricsSink` backend (9.12).

---
## 4 Command-Line Interface (CLI)

Purpose. One program `plugness` offers every operator operation. Parent: EI-1, EI-2, EI-3, EI-4, FR-OPS-01. Source: Baseline. Milestones M0 to M3 (configuration), M2 (session), M4 (daemon, control, approval).

### 4.1 Global rules

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-CLI-01 | The system shall provide one executable `plugness` with the sub-commands listed in 4.3. Every sub-command shall be a thin call of the operation in 3.5; it shall add no operation logic. | EI-1 | C: Given the vector set When run by CLI and library Then outputs are equal. |
| IF-CLI-02 | The project root shall be found from the current directory upwards by the first directory that contains `plugness.yaml` or `plugness.onto.ttl`. `--root <dir>` and `PLUGNESS_ROOT` shall override the search (flag over variable). The search shall stop at the file system root and then fail with exit code 2. | The original design text names only `plugness.yaml`; `plugness.onto.ttl` is the ontology entry file (FR-ONT-01). Adding it is PROPOSED, see ISS-C-09. | U: Given an ontology project in a sub-directory When `plugness validate` runs there Then the root is found. |
| IF-CLI-03 | The global options shall be: `--root <dir>`, `--json`, `--domain <id>` (default from `PLUGNESS_DOMAIN`), `--help`, `--version`. `--help` and `--version` shall exit 0. | `--domain` follows `PLUGNESS_DOMAIN`. `--help` and `--version` are PROPOSED (standard). | U: Given `plugness --version` Then it prints the release semver and exits 0. |
| IF-CLI-04 | With `--json`, the command shall write exactly one envelope (1.6) to standard output, followed by `\n`, and nothing else on standard output. Log text may go to standard error. Without `--json`, data shall be written to standard output as human-readable tables or text and diagnostics to standard error in the EI-4 format. | EI-2, EI-4. The stream split is PROPOSED. | U: Given `validate --json` When piped to a JSON parser Then it parses as one value. |
| IF-CLI-05 | The CLI shall read only these environment variables: `PLUGNESS_ROOT`, `PLUGNESS_DOMAIN`, `PLUGNESS_SESSION`, `PLUGNESS_HOME`. Any other variable whose name starts with `PLUGNESS_` shall be ignored. | Baseline | U: Given `PLUGNESS_FOO=1` When any command runs Then behavior is unchanged. |
| IF-CLI-06 | The CLI shall not read user-global configuration files and shall not write outside the project (the daemon endpoint directory named by `PLUGNESS_HOME` excepted). | D8; CON-5 | I: Given strace or Process Monitor When `validate` runs Then no read of `~/.claude` or `~/.codex`. |
| IF-CLI-07 | A usage error (unknown command, missing required argument, invalid option value) shall print the synopsis to standard error and exit with code 2. | Baseline | U: Given `plugness plan` without `--host` Then exit code 2. |
| IF-CLI-08 | A command that changes files or state with a confirmation prompt (`apply`, `migrate --write`, `fmt`) shall refuse to run without a terminal and without `--yes` (where `--yes` exists), print "confirmation required", and exit with code 2. | Baseline. The non-terminal refusal is PROPOSED. | U: Given `apply` with stdin not a TTY and no `--yes` Then exit code 2 and no file changes. |
| IF-CLI-09 | When the selected frontend lacks the capability for `fmt`, `migrate`, `init`, `schema export`, `explain`, `pack`, or `convert`, the command shall print "not supported by this frontend" and exit with code 1. | FR-FEP-03 | C: see IF-FEP-11. |
| IF-CLI-10 | Operator-only commands (`apply`, `approve`, `deny`, `live`, `control`, `serve`, `task accept`, and all others marked "operator" in 4.3) that talk to a running daemon shall authenticate as role `operator` with the token (IF-IPC-08 to IF-IPC-10). Without a daemon they run in process; the denial of these commands to an agent shell then rests on the `starter` pack rule, the Fence, and the L3 option. `doctor` shall report `residual_risk: self_approval` in that case. | FR-ATT-03. | E: Given an agent shell at L1 When `doctor` runs Then `residual_risk` contains `self_approval`. |
| IF-CLI-11 | The exit codes of every command except `hook` and `mcp` shall be those of 4.2. | EI-3. | U: Given each failure class Then the specified code. |
| IF-CLI-12 | Output shall be identical on Linux and Windows except path separators, line endings, time values, and process IDs. | NFR-PORT-01. | C: Given the same project on both OS When `validate --json` runs Then equal after normalization. |

### 4.2 Exit codes

The mapping below is adopted (ADR-039, ISS-C-08).

| Code | Meaning (source) | Used by (summary) |
| --- | --- | --- |
| 0 | Success. | all |
| 1 | General error. Also: optional frontend op not supported; `trail verify` chain mismatch; `eject` target exists (ADR-039). | all |
| 2 | Usage error. | all |
| 3 | Configuration error (`PLG-1xxx` to `PLG-6xxx`). Also: frontend failure, frontend hash mismatch, ambiguous or missing frontend, and `PLG-8xxx` pinning errors (FR-FEP-12; ADR-039). `PLG-9xxx` appear in decisions, not in exit codes. | `validate`, `plan`, `apply`, `run`, `freeze`, `diff`, `convert`, `read`, `explain`, `fmt`, `migrate`, `init`, `schema export`, `pack`, `knowledge build` |
| 4 | Precondition not met: measured enforcement level lower than required (`PLG-7xxx`). Also: `doctor` found a failing component (ADR-039). | `plan`, `run`, `doctor`, `apply` |
| 5 | Host error: executable missing, version outside range, abnormal exit. | `run`, `serve` (host start), `doctor` |
| 6 | Aborted or timed out. Also: a run that ends with the task `waiting` and reason `budget_exhausted` (ADR-037, ADR-039). | `run`, `session.result` waits |
| 7 | Task failed: Output Check not passed. A task that is `waiting` with reason `budget_exhausted` is not failed; it exits with 6. | `run`, `task collect` (task `failed`) |
| 10 | `drift` found a difference. Also: `golden verify` difference and `pack lock --check` difference, reported as drift (ADR-039). | `drift`, `golden verify`, `pack lock --check` |

Exit codes 8 and 9 and codes above 10 are unassigned. A command shall not use an unassigned code. Codes returned by a hook process are defined in 7.1 and are not part of this table.

### 4.3 Command reference

Common conventions in the tables: "JSON `data`" refers to the operation result in 3.5; "Caller" is `operator` (a person, script, or CI), `developer`, `host` (started by a host), or `agent via MCP` (the CLI form exists but an agent uses MCP, 5). Operator-only means that the `starter` pack denies the sub-command to an agent shell (FR-YML-11) where the sub-command is in the list `approve, deny, live, control, apply, serve, task accept`.

#### 4.3.1 Start and configuration

##### `plugness init` (IF-CLI-13)

| Item | Specification |
| --- | --- |
| Requirement | The command shall create the files returned by the frontend `init` for the preset. |
| Synopsis | `plugness init [--preset <name>] [--frontend <name>] [--force]` |
| Options | `--preset` default `starter`; `--frontend` default: the only installed frontend, else required; `--force` overwrite existing files (default off: an existing file is a conflict, exit 1). |
| Human output | One line per written file. |
| JSON `data` | `init` result of 3.5.7. |
| Exit codes | 0; 1 (file exists, unsupported); 2; 3 (frontend failure). |
| Side effects | Writes files under the project root. A new project shall be at most 2 files and 20 lines for a preset (FR-YML-15); D1 8.1 lists the presets with other limits. |
| Caller / CI | operator. Not for CI. |

##### `plugness validate` (IF-CLI-14)

| Item | Specification |
| --- | --- |
| Requirement | The command shall compile and check the configuration and print the snapshot ID or the diagnostics. |
| Synopsis | `plugness validate [--frontend <name>\|ir] [--ir <file>] [--reproduce] [--set <key=value>]... [--blueprint <name>]` |
| Options | `--frontend` select a frontend; `ir` reads IR JSON from `--ir <file>` (IF-FEP-33). `--reproduce` compiles twice (IF-FEP-30). `--set` run-argument override (merge layer 5). |
| Human output | `Snapshot sha256:…` and the diagnostics list. |
| JSON `data` | `config.validate` result. |
| Exit codes | 0 no errors (warnings allowed); 3 any error diagnostic (including `PLG-8101`); 1; 2. |
| Side effects | None on the project files. May store the snapshot and its origin sidecar under `.plugness/state/snapshots/`. |
| Caller / CI | operator. CI: `plugness validate --json` in pre-commit and CI; exit code 3 fails the job. |

##### `plugness plan` (IF-CLI-15)

| Item | Specification |
| --- | --- |
| Requirement | The command shall compute the achievable enforcement level per component for a host and list the files `apply` would write, with no side effect. |
| Synopsis | `plugness plan --host <claude\|codex> [--blueprint <name>] [--set <key=value>]...` |
| Human output | The table of Example (non-normative) below, then the list of Plugness tools added to the effective tool list (IF-MCP-04). |
| JSON `data` | `config.plan` result. |
| Exit codes | 0; 3 (error diagnostics); 4 (a required level exceeds the achievable level, `PLG-7xxx`); 2. Warnings do not change the code. |
| Side effects | None. The plan shall state the mechanism for each control (FR-HST-05) and shall not count a control that relies only on the model following instructions. For Codex with argument-level control needed, it shall suggest turning off the shell tool and providing the actions as Private Connectors (FR-POL-06). |
| Caller / CI | operator. |

Example (non-normative):

```text
reviewer
  fence   required L3    achievable L3 (container)  ok
  egress  required L1    achievable L3 (container)  ok
  policy  required none  achievable L2 (decided by Plugness)  ok

Files that apply writes:
  create     .mcp.json
  create     .plugness/generated/bin/claude.exe
  create     .plugness/generated/bin/claude.launcher.json
  create     CLAUDE.md
Result: OK. Measure this host with: plugness doctor --host claude --probe
```

##### `plugness apply` (IF-CLI-16)

| Item | Specification |
| --- | --- |
| Requirement | The command shall write the managed host files for a host with backup, confirmation, hash record, and idempotence. |
| Synopsis | `plugness apply --host <claude\|codex> [--blueprint <name>] [--yes] [--dry-run]` |
| Options | `--yes` skips the prompt. `--dry-run` shows the change and writes nothing (PROPOSED). |
| Human output | The change (per file) and the final file list with hashes. |
| JSON `data` | `config.apply` result. |
| Exit codes | 0; 3; 4 (plan does not meet the required level); 2 (confirmation required); 1. |
| Side effects | Copies each target file to `.plugness/state/backups/` before writing; writes only managed parts (7.6); writes `.plugness/state/applied.json`; writes nothing outside the project; writes launcher shims (7.4) under `.plugness/generated/`. A second `apply` with unchanged configuration shall produce byte-identical files. |
| Caller / CI | operator only (denied to agent shells). Not for CI except in a reviewed deployment job. |

##### `plugness drift` (IF-CLI-17)

| Item | Specification |
| --- | --- |
| Requirement | The command shall compare the recorded hashes in `applied.json` with the files on disk and with the current snapshot. |
| Synopsis | `plugness drift [--host <claude\|codex>]` |
| Human output | One line per managed file with state `ok`, `modified`, `missing`, or `stale_snapshot`. |
| JSON `data` | `config.drift` result. |
| Exit codes | 0 no difference; 10 a difference; 3; 2. |
| Side effects | None. |
| Caller / CI | operator. CI: confirms generated files were not edited. |

##### `plugness explain` (IF-CLI-18)

| Item | Specification |
| --- | --- |
| Requirement | The command shall explain an error code, a rule's non-execution, or the compiled form of `rules:` shorthand. |
| Synopsis | `plugness explain <PLG-nnnn>` \| `plugness explain rule <rule-id> --session <id>` \| `plugness explain compile` |
| Human output | Cause, resolution, example. For `rule`: which of the three reasons applies (target differs, condition not met, capability unavailable) with Trail evidence. |
| JSON `data` | `config.explain` result. |
| Exit codes | 0; 1 (unknown code, unsupported); 3 (`compile` found errors); 2. |
| Side effects | None. Code ownership: `core` codes are explained by the core; frontend codes through the frontend `explain` method (2.4.8). |
| Caller / CI | operator. |

##### `plugness fmt` (IF-CLI-19)

| Item | Specification |
| --- | --- |
| Requirement | The command shall normalize key order and indentation of the frontend's source files. |
| Synopsis | `plugness fmt [<file>...] [--check] [--yes]` |
| Options | `--check` writes nothing and exits 1 when a file would change (PROPOSED, CI-friendly). |
| JSON `data` | `fmt` result. |
| Exit codes | 0; 1 (`--check` found changes, or unsupported); 3; 2. |
| Side effects | Rewrites listed files after confirmation. |
| Caller / CI | operator. CI with `--check` (PROPOSED). |

##### `plugness schema export` (IF-CLI-20)

| Item | Specification |
| --- | --- |
| Requirement | The command shall write one JSON Schema file per resource kind to `.plugness/schema/`. |
| Synopsis | `plugness schema export` |
| JSON `data` | `schema.export` result. |
| Exit codes | 0; 1 (unsupported); 3. |
| Side effects | Writes `.plugness/schema/*.json`. Editors link them with a first-line `# yaml-language-server: $schema=…` comment (YAML). |
| Caller / CI | operator. CI: regenerate and diff to detect stale schemas (FR-IR-12). |

##### `plugness migrate` (IF-CLI-21)

| Item | Specification |
| --- | --- |
| Requirement | The command shall print the migration plan for old `apiVersion` resources and shall write only with `--write`. |
| Synopsis | `plugness migrate [<file>...] [--to <apiVersion>] [--write] [--yes]` |
| Exit codes | 0; 1 (unsupported); 3; 2. |
| Side effects | With `--write`: rewrites files after confirmation. A migration shall not change meaning. |
| JSON `data` | `migrate` result. |
| Caller / CI | operator. |

##### `plugness pack` (IF-CLI-22)

| Item | Specification |
| --- | --- |
| Requirement | The command shall list, show, eject, and lock bundled packs. |
| Synopsis | `plugness pack list` \| `plugness pack show <name> [--version <n>]` \| `plugness pack eject <name> [--version <n>]` \| `plugness pack lock [--check]` |
| JSON `data` | `pack.list`, `pack.show`, `pack.eject`, `pack.lock` results. |
| Exit codes | 0; 1 (unsupported, target exists); 2; 3; 10 (`pack lock --check` found a difference). |
| Side effects | `eject` writes the pack content as project resources without overwriting; the project then no longer needs `use:` for that pack content. `lock` calls the frontend `packs.list` and `packs.show`, takes the `contentSha256` of each pack the project references, and writes the project's `packs.lock`. The core writes the file; a frontend never writes files (IF-FEP-29). With `--check` nothing is written (ADR-040). |
| Caller / CI | operator. |

##### `plugness freeze` (IF-CLI-23)

| Item | Specification |
| --- | --- |
| Requirement | The command shall compile the project and write the golden image `.plugness/golden/<id>.json` (IR, `packs.lock`, `frontends.lock`, host capability manifest version, pack contents), addressed by SHA-256. |
| Synopsis | `plugness freeze [--out <dir>]` |
| JSON `data` | `config.freeze` result. |
| Exit codes | 0; 3; 2. |
| Side effects | Writes one file. Works for YAML and ontology projects (IR based). |
| Caller / CI | operator. CI: produce the reviewed baseline. |

##### `plugness golden verify` (IF-CLI-24)

| Item | Specification |
| --- | --- |
| Requirement | The command shall recompile the sources and compare the result with the golden image. |
| Synopsis | `plugness golden verify <golden-id>` |
| JSON `data` | `golden.verify` result. |
| Exit codes | 0 equal; 10 different (drift); 3; 2. |
| Side effects | None. |
| Caller / CI | operator. CI: guard against unreviewed change. |

##### `plugness diff` (IF-CLI-25)

| Item | Specification |
| --- | --- |
| Requirement | The command shall show IR-level differences between two snapshots or golden images. |
| Synopsis | `plugness diff <a> <b>` (each a snapshot ID, golden ID, or golden file path) |
| JSON `data` | `config.diff` result. |
| Exit codes | 0 (also when differences exist; the output reports them); 1 (an input not found); 3; 2. |
| Side effects | None. |
| Caller / CI | operator. |

##### `plugness convert` (IF-CLI-26)

| Item | Specification |
| --- | --- |
| Requirement | The command shall compile the current project and write it as a project of another frontend, in expanded form. |
| Synopsis | `plugness convert --to <frontend> --out <dir>` |
| JSON `data` | `config.convert` result. |
| Exit codes | 0; 1 (target frontend lacks `export`, `--out` not empty); 3; 2. |
| Side effects | Writes files only under `--out`. The converted project shall compile to the same snapshot ID (FR-CNV-02); the command shall verify this by compiling the output and shall report `roundtrip_verified`. |
| Caller / CI | operator. |

#### 4.3.2 Query

##### `plugness read` (IF-CLI-27)

| Item | Specification |
| --- | --- |
| Requirement | The command shall call the Reader. |
| Synopsis | `plugness read <role\|effective_config\|provenance\|run_config\|diagnostics\|list> [--role <r>] [--phase <p>] [--condition <k=v>]... [--include <s>]... [--rule <id>] [--key <path>] [--attempt <id>] [--kind <kind>] [--filter <k=v>]... [--cursor <c>] [--snapshot <latest\|id>]` |
| Human output | A table of the result with `evaluation` and `runtime_application`. |
| JSON `data` | `reader.query` data (3.5.2). |
| Exit codes | 0 (`status` `ok` or `partial`); 3 (`cause` `config_error`); 1 (`absent`, `reader_failure`, `access_denied`); 2. |
| Side effects | None. It shall not call tools, run commands, or fetch remote data (FR-RDR-08). |
| Caller / CI | operator; agents use `plugness_read`. |

#### 4.3.3 Sessions and daemon

##### `plugness run` (IF-CLI-28)

| Item | Specification |
| --- | --- |
| Requirement | The command shall start (or resume) one session, wait for it to end, and print the result. |
| Synopsis | `plugness run <blueprint> --brief <file> [--domain <id>] [--host <claude\|codex>] [--golden <id>] [--set <key=value>]... [--timeout <duration>]` and `plugness run --resume <session-id>` |
| Options | `--brief` YAML or JSON Brief document (`from` and `values`, see ). `--golden` runs from the golden image and shall not read source files (FR-GLD-03). `--domain` is required unless `PLUGNESS_DOMAIN` is set or the Project has a default Domain. `--timeout` PROPOSED: stops waiting; the task continues. |
| Human output | Progress lines from events; at the end `status`, `evidence`, `artifacts`. |
| JSON `data` | `session.run` data plus `session.result` data (`status`, `evidence`, `artifacts`). |
| Exit codes | 0 task `done`; 7 task `failed` (Output Check not passed); 6 stopped, cancelled, `--timeout`, or task `waiting` with reason `budget_exhausted` (ADR-037); 5 host error; 4 measured enforcement below requirement; 3 configuration error; 2. |
| Side effects | The 15-step session start of FR-SES-01: Workcell, proxy, gateway, broker, host process, Ledger and Trail records, Artifact Store writes. On a failure in steps 1 to 5, no task is created or it stays `queued` (FR-SES-02). |
| Caller / CI | operator; CI for fixed tasks. |

##### `plugness serve` (IF-CLI-29)

| Item | Specification |
| --- | --- |
| Requirement | The command shall run the daemon in the foreground: Dispatcher, Scaler, Hub, Egress Proxy, connector gateway, approval queue, Agent Watch, and the IPC endpoint. |
| Synopsis | `plugness serve` |
| Human output | One line with the endpoint path and the pid, then log lines. |
| JSON `data` | `serve.start` result printed once at start. |
| Exit codes | 0 on SIGINT or SIGTERM after clean stop; 1 (endpoint in use, `already_running`); 5; 2. |
| Side effects | Creates the endpoint and `operator.token` (IF-IPC-09). |
| Caller / CI | operator only (denied to agent shells). |

##### `plugness live` (IF-CLI-30)

| Item | Specification |
| --- | --- |
| Requirement | The command shall read and change Live Config, and show its history. |
| Synopsis | `plugness live get [--scope <domain\|session>] [--id <id>]` \| `plugness live set <key-path> <json-value> [--scope …] [--id …] [--approval <request-id>]` \| `plugness live history [--scope …] [--from <rev>] [--limit <n>]` |
| Key form | `<key-path>` of `live set` is the Live key `<Kind>/<name>:<keyPath>` (for example `Egress/web-allow:spec.allow`) or the reserved key `control.<name>` (Annex B RS-LIVE-09). |
| JSON `data` | `live.get`, `live.set`, `live.history` results. |
| Exit codes | 0; 3 (rejected: `immutable_field`, `schema_invalid` for an unknown field, `relaxation_beyond_start`); 2. |
| Side effects | `set`: validated against the Live Schema, atomic write, new revision, `config_change` Trail record (FR-LIV-02, FR-LIV-03). |
| Caller / CI | operator only. |

##### `plugness control` (IF-CLI-31)

| Item | Specification |
| --- | --- |
| Requirement | The command shall send one Control command to a session after checking the issuer against `Project.control.allow`. |
| Synopsis | `plugness control stop\|pause <session>` \| `plugness control resume <session> [--clear-steer <id>]` \| `plugness control steer <session> <text>` \| `plugness control change-class <session> <class>` |
| JSON `data` | `control.send` result. |
| Exit codes | 0 accepted; 3 (issuer not in `control.allow`; `change-class` needs approval); 1 (session not found or terminal); 2. |
| Side effects | The command is written to the Trail and Live Config first, then applied (FR-CTL-01). `stop` is P1, shows `stopping` until termination is confirmed. `pause`, `steer`, `change-class` are P2. |
| Caller / CI | operator only. |

##### `plugness approve` and `plugness deny` (IF-CLI-32)

| Item | Specification |
| --- | --- |
| Requirement | The commands shall decide one pending approval request, or list pending requests. |
| Synopsis | `plugness approve <request-id> [--reason <text>]` \| `plugness deny <request-id> [--reason <text>]` \| `plugness approve --list [--session <id>]` |
| JSON `data` | `approval.decide` or `approval.list` result. |
| Exit codes | 0; 1 (request not found, already decided, or timed out); 2. |
| Side effects | The decision is written to the Trail. It is valid for that request only (AC-ATT-6). |
| Caller / CI | operator only. |

#### 4.3.4 Ledger, delegation, hub

##### `plugness ledger` (IF-CLI-33)

| Item | Specification |
| --- | --- |
| Requirement | The command shall list and show tasks and attempts. |
| Synopsis | `plugness ledger ls [--state <s>] [--parent <task-id>] [--limit <n>] [--cursor <c>]` \| `plugness ledger show <task-id>` |
| JSON `data` | `ledger.list`, `ledger.show` results. |
| Exit codes | 0; 1 (not found); 2. |
| Side effects | None (read only). |
| Caller / CI | operator; agents use `plugness_status`. |

##### `plugness task` (IF-CLI-34)

| Item | Specification |
| --- | --- |
| Requirement | The command shall perform the delegation operations on behalf of the operator. |
| Synopsis | `plugness task submit --text <text> [--task-type <type>] [--input <ref>]... [--done <criterion>]... [--base-commit <ref>]` \| `plugness task delegate --blueprint <name> --goal <text> [--input <ref>]... --done <criterion>... [--scope <json>] [--budget <json>] [--base-commit <ref>]` \| `plugness task collect <task-id>` \| `plugness task accept <task-id> --attempt <attempt-id> --rationale <text>` \| `plugness task changes <task-id> --mode <add\|replace> --changes <json-or-@file>` \| `plugness task cancel <task-id>` |
| JSON `data` | `task.delegate`, `task.collect`, `task.accept`, `task.request_changes`, `task.cancel` results. |
| Exit codes | 0; 1 (not found, rejected by a delegation rule, invalid state); 3; 7 (`collect` on a `failed` task); 2. |
| Side effects | `delegate` creates a Ledger task and renders the Brief. `accept` moves `checking` to `done` only when Output Check is `pass` and the artifact version matches (5.3). `cancel` is a request: state `cancelling`; `cancelled` follows termination. |
| Caller / CI | `accept`: operator only (denied to agent shells). The others: operator, scripts; agents use the MCP tools. |

##### `plugness hub send` (IF-CLI-35)

| Item | Specification |
| --- | --- |
| Requirement | The command shall put one message into the Hub queue. |
| Synopsis | `plugness hub send --to <handle> --type <assign\|amend\|question\|progress\|submit\|cancel> (--payload <json>\|--payload-file <file>) [--task <task-id>]` |
| JSON `data` | `hub.send` result. |
| Exit codes | 0; 1 (schema invalid, routing denied, queue full `backpressure`); 2. |
| Side effects | Enqueue (QueueStore). Delivery is at least once. |
| Caller / CI | operator. |

#### 4.3.5 Trail, check, operations

##### `plugness trail` (IF-CLI-36)

| Item | Specification |
| --- | --- |
| Requirement | The command shall verify the Trail chain, query records, and replay decisions. |
| Synopsis | `plugness trail verify [--domain <id>] [--head <hash>]` \| `plugness trail query [--domain <id>] [--type <t>] [--session <id>] [--task <id>] [--from-seq <n>] [--limit <n>]` \| `plugness trail replay <session-id>` |
| JSON `data` | `trail.verify`, `trail.query`, `trail.replay` results. |
| Exit codes | 0; 1 (chain mismatch at a sequence number, replay mismatch; ADR-039); 2. |
| Side effects | None. |
| Caller / CI | operator. CI: `plugness trail verify` checks the audit chain. |

##### `plugness doctor` (IF-CLI-37)

| Item | Specification |
| --- | --- |
| Requirement | The command shall check readiness and report declared and measured enforcement per component and mode. |
| Synopsis | `plugness doctor [--probe] [--require <L1\|L2\|L3>] [--host <claude\|codex>]` |
| Human output | A table: component, mode, mechanism, declared level, measured level, probe state (`measured`, `failed`, `declared_only`), plus the residual-risk list, unmanaged sessions, extension and frontend privilege warning (NFR-SEC-08), network file system warning, instruction-block size warnings. |
| JSON `data` | `doctor.run` result. |
| Exit codes | 0; 4 (a measured level is below `--require`, or a component has no mechanism that passes its probe); 5 (host missing or out of range); 1; 2. |
| Side effects | With `--probe`: creates a temporary Workcell, tries forbidden writes, commands, and URLs, and removes it. It shall not need model calls (G0-08 plans A and B) `[UNVERIFIED:G0-08]`. |
| Caller / CI | operator. CI: `plugness doctor --probe --require L2`. |

##### `plugness cache purge` (IF-CLI-38)

| Item | Specification |
| --- | --- |
| Requirement | The command shall invalidate cached results. |
| Synopsis | `plugness cache purge [--blueprint <name>] [--older-than <duration>]` |
| JSON `data` | `cache.purge` result. |
| Exit codes | 0; 2. |
| Side effects | Deletes `result_cache` rows (CacheStore) for the Domain. |
| Caller / CI | operator. |

##### `plugness knowledge` (IF-CLI-39)

| Item | Specification |
| --- | --- |
| Requirement | The command shall build a knowledge index and search it. |
| Synopsis | `plugness knowledge build [<name>]` \| `plugness knowledge search <query> [-k <n>] [--index-version <v>]` |
| JSON `data` | `knowledge.build`, `knowledge.search` results. |
| Exit codes | 0; 3 (`Knowledge` resource invalid); 1; 2. |
| Side effects | `build` writes a new index version (IndexStore). A new version applies from the next session (FR-KIX-01). |
| Caller / CI | operator; agents use `plugness_knowledge_search`. |

##### `plugness watch` (IF-CLI-40)

| Item | Specification |
| --- | --- |
| Requirement | The command shall print the current metrics and alarm states. |
| Synopsis | `plugness watch [--name <metric>]... [--window <duration>]` |
| JSON `data` | `watch.metrics` result. |
| Exit codes | 0; 2. |
| Side effects | None. OTLP export happens only if a `Watch` resource enables it (EI-15). |
| Caller / CI | operator. |

#### 4.3.6 Development and integration

##### `plugness backend test` and `plugness ext test` (IF-CLI-41)

| Item | Specification |
| --- | --- |
| Requirement | The commands shall run the conformance suite of a backend adapter or an extension. |
| Synopsis | `plugness backend test <name> [--interface <Interface>]` \| `plugness ext test <name>` |
| JSON `data` | `backend.test`, `ext.test` results. |
| Exit codes | 0 all pass; 1 any failure; 3 (adapter not declared); 2. |
| Side effects | Runs against a scratch store; an adapter that fails shall not be loaded (FR-OPS-07). The suites are in 9 and 8. |
| Caller / CI | developer. CI for adapter repositories. |

##### `plugness hook` (IF-CLI-42)

| Item | Specification |
| --- | --- |
| Requirement | The command shall implement the hook contract of 7.1. |
| Synopsis | `plugness hook <host> <event>` (`host` is `claude`; `event` is the host's event name). |
| Behavior | Reads the host JSON on standard input, writes the host-defined output on standard output, and exits as the adapter requires `[UNVERIFIED:G0-01]`. |
| Exit codes | Not the codes of 4.2; see 7.1. |
| Side effects | Trail writes only (FR-HST-09). |
| Caller / CI | host only. Agent shells shall not need it. |

##### `plugness mcp` (IF-CLI-43)

| Item | Specification |
| --- | --- |
| Requirement | The command shall run the MCP server on standard input and output until end of input. |
| Synopsis | `plugness mcp` |
| Behavior | Tools of Section 5. Session context from `PLUGNESS_SESSION`, `PLUGNESS_DOMAIN`, `PLUGNESS_ROOT`. |
| Exit codes | 0 at end of input; 3 (cannot load snapshot; the server then exposes no tools and reports the failure on its first call); 1. |
| Side effects | Per tool. |
| Caller / CI | host only. |

##### `plugness shell-env` (IF-CLI-44)

| Item | Specification |
| --- | --- |
| Requirement | The command shall print the environment settings that bring a host started by the user under the Plugness integration. |
| Synopsis | `plugness shell-env <claude\|codex> [--shell <sh\|powershell\|cmd>]` |
| Output | One assignment per line in the chosen shell syntax. Content: a `PATH` prefix that puts the launcher shim directory first (7.4); for Codex, the variable that selects the Plugness-generated configuration `[UNVERIFIED:G0-06]`; for L2 egress, the proxy variables of Section 10 when a daemon proxy is running. No secret value shall be printed. |
| JSON `data` | `{"shell": string, "variables": object<string,string>, "unset": array<string>}` (PROPOSED). |
| Exit codes | 0; 5 (host not found); 2. |
| Side effects | None. |
| Caller / CI | operator (evaluated by the shell). |

##### `plugness conformance` (IF-CLI-47)

| Item | Specification |
| --- | --- |
| Requirement | The command shall run one operation of the common list and print its normalized envelope (`call`), and shall regenerate the expected outputs of conformance vector files (`bless`). |
| Synopsis | `plugness conformance call <operation> (--params <json>\|--params-file <file>) [--clock <rfc3339>] [--no-normalize]` \| `plugness conformance bless <vector-file>... --reason <text> [--dry-run]` |
| JSON `data` | `conformance.call`, `conformance.bless` results (3.5.8). |
| Exit codes | 0 (the operation ran; the envelope may carry `status: error`; `bless` finished); 1 (a vector file is unreadable); 3 (configuration error); 2. |
| Side effects | `call`: none beyond the called operation. `bless`: rewrites only the `expected` member of the named files; nothing with `--dry-run`. |
| Caller / CI | developer. `bless` is not for CI; CI runs `call` and compares. Source: ADR-040 (d). |

### 4.4 CI recipes and caller matrix

| ID | Requirement | Source | Verification |
| --- | --- | --- | --- |
| IF-CLI-45 | The CLI shall support these CI steps without extra modes: `plugness validate --json` (exit 3 fails); `plugness drift` (exit 10 fails); `plugness trail verify` (exit 1 fails); `plugness doctor --probe --require L2` (exit 4 fails). | Baseline | E: Given a project with a hand-edited generated file When `drift` runs Then exit code 10. |
| IF-CLI-46 | The caller matrix shall be: operator-only commands are `apply`, `approve`, `deny`, `live`, `control`, `serve`, `task accept` (denied to agent shells by the `starter` pack and `limits`); host-only commands are `hook` and `mcp`; every other command may be run by an operator, a script, or CI; agent-facing operations are reached through MCP (Section 5). | FR-YML-11. | I: Given the `starter` pack When read Then it contains deny rules for the seven sub-commands and they sit under `limits`. |

---
## 5 MCP Tools (agent-facing)

Purpose. The only operations an agent can call are these thirteen MCP tools (ADR-023). Parent: EI-14, FR-OPS-03, FR-DLG-01 to FR-DLG-05, FR-LDG-02, FR-LDG-03, NFR-SEC-01, NFR-SEC-07. Source: Baseline. Milestone M2 (read, status, report_done), M4 (delegation, hub), M5 (knowledge search).

### 5.1 Server contract

The MCP wire protocol is an external standard. This annex specifies only tool names, input and output JSON Schemas, semantics, and authorization. Transport details, the way a host prefixes tool names, and the host's handling of structured results are adapter input `[UNVERIFIED:G0-11]`.

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-MCP-01 | `plugness mcp` shall serve exactly these tools: `plugness_read`, `plugness_status`, `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, `plugness_control`, `plugness_report_done`, `plugness_hub_send`, `plugness_knowledge_search`, `plugness_link`, `plugness_note_append` (accepted by ADR-023). It shall serve no tool for an operator operation (`apply`, `approve`, `deny`, `live`, `serve`, `trail`, `doctor`, `cache`, `watch`, `backend`). | FR-OPS-03 | I: Given the tool list When compared with the operation table Then no operator operation is exposed. |
| IF-MCP-02 | The server shall derive the caller context from `PLUGNESS_SESSION` and `PLUGNESS_DOMAIN`: Domain, Blueprint, task (if any), and the Main Agent `epoch`. The tool inputs shall not carry Domain, session, handle, or epoch. The server shall pass `epoch` of the session to every mutating delegation call. | Server-side injection is PROPOSED because the original design text lists no `epoch` input. | U: Given a stale `epoch` in the session context When `plugness_accept` is called Then error `stale_coordinator`. |
| IF-MCP-03 | A tool shall be listed to a session only when the exposure rule of the table below holds. A tool that is not listed shall not be callable; a call by name shall be rejected with `not_authorized`. | Baseline | E: Given a Blueprint without `delegate` When tools are listed Then `plugness_delegate` is absent. |
| IF-MCP-04 | Every MCP call shall pass through the decision pipeline as a tool call (Domain, Tool Port, Policy) and shall be recorded in the Trail before execution. The build shall add the Plugness tools that the exposure rule grants to a session to the effective tool list of that session (explicit names, no wildcard) so that the Tool Port comparison passes, and `plan` shall show them (`config.plan` data `plugness_tools`). The Blueprint author does not list them. | FR-DEC-02, FR-TPT-01. Accepted (ADR-023, ISS-C-05). | E: Given a denying Policy rule for `plugness_read` When the tool is called Then the call is denied and recorded. U: Given a Blueprint with `delegate` When `plan` runs Then the delegation tools are listed in `plugness_tools`. |
| IF-MCP-05 | A tool failure shall be returned as an MCP tool result flagged as error whose structured content is `{"error": {"plg": string\|null, "reason": string, "message": string}}`. A denial by policy is a result, not a transport error. | PROPOSED, aligned with The flag name is host/MCP side `[UNVERIFIED:G0-11]`. | U: Given an unknown task_id Then `error.reason` is `not_found`. |
| IF-MCP-06 | Tool results shall contain no secret value and no raw input of other sessions. Results that include external text (knowledge snippets, collected submissions) shall be wrapped in `<plugness-data …>` delimiters with a source tag (AC-ISH-1) before they reach the model. | AC-CRB-5, AC-ISH-1, | E: Given a snippet that contains `<plugness-` When returned Then it is escaped inside a data block. |

Exposure rule:

| Tool | Listed to a session when | Caller role |
| --- | --- | --- |
| `plugness_read` | always | any agent |
| `plugness_status` | always | any agent |
| `plugness_hub_send` | always | any agent |
| `plugness_knowledge_search` | the session's Blueprint has a `knowledge` reference (PROPOSED: search without an index has no meaning) | any agent |
| `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, `plugness_control` | the session's Blueprint has a non-empty `delegate` table | Main Agent |
| `plugness_link` | the session's Blueprint has a non-empty `links.allow` | any agent |
| `plugness_report_done` | the session is bound to a Ledger task (a Sub-agent session or any task-run session) | Sub-agent |
| `plugness_note_append` | the session's Blueprint has a `shared` setting (Shared Workspace) | any agent with a `shared` setting |

### 5.2 Tool definitions

Schemas use JSON Schema 2020-12. Length limits marked (P) are PROPOSED, [PD-C05]. `additionalProperties` is `false` everywhere; a call with an unknown key shall fail with `invalid_input`. `plugness_note_append` is defined by IF-MCP-28 (5.3). The schemas of `plugness_control` and `plugness_link` are in `spec/api/mcp-tools.json`; 5.2.11 and 5.2.12 state what they do.

#### 5.2.1 `plugness_delegate` (IF-MCP-07)

Creates a task, renders the Brief, hands it to the Dispatcher. Operation `task.delegate`.

Input schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["blueprint", "task"],
  "properties": {
    "blueprint": {"type": "string", "pattern": "^[a-z0-9-]{1,64}$"},
    "task": {
      "type": "object",
      "additionalProperties": false,
      "required": ["goal", "done_criteria"],
      "properties": {
        "goal": {"type": "string", "minLength": 1, "maxLength": 8000},
        "inputs": {"type": "array", "maxItems": 100, "items": {"type": "string", "maxLength": 1024}},
        "done_criteria": {"type": "array", "minItems": 1, "maxItems": 50, "items": {"type": "string", "maxLength": 2000}},
        "scope": {
          "type": "object",
          "additionalProperties": false,
          "properties": {
            "paths": {"type": "array", "items": {"type": "string"}},
            "tools": {"type": "array", "items": {"type": "string"}},
            "web": {"type": "boolean"}
          }
        },
        "base_commit": {"type": "string", "default": "HEAD", "maxLength": 128}
      }
    },
    "budget": {
      "type": "object",
      "additionalProperties": false,
      "properties": {
        "session_usd": {"type": "number", "exclusiveMinimum": 0},
        "task_usd": {"type": "number", "exclusiveMinimum": 0},
        "day_usd": {"type": "number", "exclusiveMinimum": 0}
      }
    }
  }
}
```

Field notes: `blueprint` shall be a Sub-agent Blueprint named in the caller's `delegate` table. `goal`, `inputs`, `done_criteria`, `base_commit` fill the Brief fields `goal`, input list, `done_criteria`, `base_commit` (the Brief requires `task_id`, `goal`, `done_criteria`, `base_commit`, FR-BRF-02; `task_id` is assigned by the Ledger). An entry of `inputs` that names an artifact key of the same Domain gives the content of that artifact to the Sub-agent in its first turn; a key that `plugness_request_changes` adds is given in the next turn. The key may stand next to a remark (`default/t-1/workcell.diff (version 1)`): the core then lists the key itself before the entry. An entry that starts with `<domain>/<existing task>/` and names no artifact is rejected with `artifact_not_found`. `scope` shape (`paths`, `tools`, `web`) is PROPOSED from the term "scope" in the original design text. `budget` keys follow the `Budget.spec.limits` names of Annex B (`session_usd`, `task_usd`, `day_usd`); the core converts them to integer micro-dollars (no floating point in decisions).

Output schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["task_id", "handle", "contract_version", "state"],
  "properties": {
    "task_id": {"type": "string"},
    "handle": {"type": "string", "pattern": "^[a-z0-9-]+@[a-z0-9-]+$"},
    "contract_version": {"type": "integer", "minimum": 1},
    "state": {"const": "queued"}
  }
}
```

Errors: `not_authorized`, `blueprint_not_delegable` (not in the delegate table), `scope_exceeds_caller`, `budget_exceeds_caller`, `depth_limit` (the caller is itself a Sub-agent), `stale_coordinator`, `invalid_input`, `domain_mismatch`, `backpressure`.

Example (non-normative):

```json
{"blueprint":"coder","task":{"goal":"Fix the failing test in src/a.test.ts","done_criteria":["npm test passes"],"base_commit":"HEAD"},"budget":{"task_usd":2.0}}
```

#### 5.2.2 `plugness_status` (IF-MCP-08)

Reads task state. Operations `ledger.list`, `ledger.show`.

Input schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "properties": {
    "task_id": {"type": "string"},
    "state": {"enum": ["queued","claimed","running","waiting","checking","reconcile","cancelling","done","failed","cancelled"]},
    "limit": {"type": "integer", "minimum": 1, "maximum": 100, "default": 20}
  }
}
```

With `task_id`: one task (`ledger.show`). Without it: the tasks of the caller's own subtree (the caller's task and its descendants, PROPOSED), optionally filtered by `state`.

Output schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["tasks"],
  "properties": {
    "tasks": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["task_id", "state", "contract_version", "attempts", "progress"],
        "properties": {
          "task_id": {"type": "string"},
          "state": {"type": "string"},
          "reason": {"type": ["string", "null"]},
          "contract_version": {"type": "integer"},
          "attempts": {
            "type": "array",
            "items": {
              "type": "object",
              "required": ["attempt_id", "contract_version", "started"],
              "properties": {
                "attempt_id": {"type": "string"},
                "contract_version": {"type": "integer"},
                "started": {"type": "string"},
                "ended": {"type": ["string", "null"]},
                "outcome": {"enum": ["submitted", "aborted", "lost", null]}
              }
            }
          },
          "progress": {"type": "string", "maxLength": 2000}
        }
      }
    }
  }
}
```

`progress` is a summary line built by the core from the Ledger and Trail (no model text). Errors: `not_found`, `not_authorized` (task outside the caller's subtree), `invalid_input`.

#### 5.2.3 `plugness_collect` (IF-MCP-09)

Returns the submission of the latest attempt. Operation `task.collect`.

Input schema: `{"type":"object","additionalProperties":false,"required":["task_id"],"properties":{"task_id":{"type":"string"}}}`

Output schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["task_id", "attempt_id", "state", "stale", "submission", "artifacts", "check", "unchecked"],
  "properties": {
    "task_id": {"type": "string"},
    "attempt_id": {"type": "string"},
    "state": {"type": "string"},
    "stale": {"type": "boolean"},
    "stale_detail": {"type": "object", "properties": {"attempt_contract_version": {"type": "integer"}, "current_contract_version": {"type": "integer"}}},
    "late": {"type": "boolean"},
    "submission": {"type": "object", "properties": {"summary": {"type": "string"}, "evidence": {"type": "array"}}},
    "artifacts": {"type": "array", "items": {"type": "object", "required": ["key", "checksum"], "properties": {"key": {"type": "string"}, "checksum": {"type": "string"}, "version": {"type": "string"}}}},
    "check": {"type": "object", "required": ["result"], "properties": {"result": {"enum": ["pass", "fail", "error", "pending"]}, "detail": {"type": "string"}}},
    "unchecked": {"type": "array", "items": {"type": "string"}}
  }
}
```

Fields follow the Output Check contract: submission, artifact locations, Output Check result, unchecked scope. `stale` is `true` when the attempt's `contract_version` is lower than the task's current one; `late` is `true` for results that arrived after a cancel request. A stale or late result shall not be treated as an acceptance candidate. Errors: `not_found`, `not_authorized`, `no_attempt` (no attempt has submitted).

#### 5.2.4 `plugness_accept` (IF-MCP-10)

Accepts one attempt. Operation `task.accept`.

Input schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["task_id", "attempt_id", "rationale"],
  "properties": {
    "task_id": {"type": "string"},
    "attempt_id": {"type": "string"},
    "rationale": {"type": "string", "minLength": 1, "maxLength": 4000}
  }
}
```

Output schema: `{"type":"object","additionalProperties":false,"required":["state"],"properties":{"state":{"const":"done"},"trail_seq":{"type":"integer"}}}` on success. On refusal the tool returns the error form with reasons: `check_not_passed`, `artifact_version_mismatch`, `stale_attempt`, `invalid_state` (the task is not in `checking`), `stale_coordinator`, `not_authorized`, `not_found`.

#### 5.2.5 `plugness_request_changes` (IF-MCP-11)

Changes the task's conditions. Operation `task.request_changes`.

Input schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["task_id", "changes", "mode"],
  "properties": {
    "task_id": {"type": "string"},
    "mode": {"enum": ["add", "replace"]},
    "changes": {
      "type": "object",
      "additionalProperties": false,
      "properties": {
        "goal": {"type": "string", "maxLength": 8000},
        "done_criteria": {"type": "array", "items": {"type": "string"}},
        "inputs": {"type": "array", "items": {"type": "string"}},
        "scope": {"type": "object"},
        "budget": {"type": "object"}
      }
    }
  }
}
```

`mode` is required: `add` adds to the existing conditions, `replace` replaces them; there is no "reset all". The `changes` keys are PROPOSED (the sources say "changes"). A change shall not exceed the caller's own authority (same rule as delegate). Output: `{"contract_version": integer}` (new, strictly greater than the previous). Errors: `invalid_state` (task is terminal), `scope_exceeds_caller`, `budget_exceeds_caller`, `stale_coordinator`, `not_found`, `not_authorized`.

#### 5.2.6 `plugness_cancel` (IF-MCP-12)

Requests cancellation. Operation `task.cancel`.

Input schema: `{"type":"object","additionalProperties":false,"required":["task_id"],"properties":{"task_id":{"type":"string"}}}`. Output: `{"state":"cancelling"}`. Cancel is a request. The state becomes `cancelled` only after the host driver confirms termination; a workcell is not deleted by cancel. Errors: `invalid_state` (already terminal), `stale_coordinator`, `not_found`, `not_authorized`.

#### 5.2.7 `plugness_report_done` (IF-MCP-13)

A Sub-agent reports completion. Operation `task.report_done`.

Input schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["summary", "artifacts", "evidence"],
  "properties": {
    "task_id": {"type": "string"},
    "summary": {"type": "string", "minLength": 1, "maxLength": 16000},
    "artifacts": {"type": "array", "maxItems": 200, "items": {"type": "string", "maxLength": 1024}},
    "evidence": {"type": "array", "maxItems": 100, "items": {"type": "object", "required": ["kind"], "properties": {"kind": {"enum": ["command", "file", "note"]}, "ref": {"type": "string"}, "result": {"type": "string"}}}},
    "uncertain": {"type": "array", "items": {"type": "string"}},
    "next_step": {"type": "string", "maxLength": 2000}
  }
}
```

`task_id` is optional; when given it shall equal the session's own task. `artifacts` are workcell-relative paths or artifact references to deliver; delivery into the Artifact Store is performed by Plugness code, never by the agent (FR-ART-01). `evidence.kind` values are PROPOSED. `uncertain` and `next_step` feed items 5 and 6 of `handoff.md`. Output: `{"state":"running"}` with `task_id`. The report is recorded in the Trail (`plugness_collect` does not return it), and the Agent then ends its turn with the final result; Plugness captures that result and the files, moves the task to `checking`, and runs the Output Check. A report is not an acceptance: the task moves to `done` only after Output Check `pass` and a valid acceptance (FR-LDG-02). Errors: `invalid_state` (the task is not `running`), `invalid_input` (format check failed), `not_authorized`, `not_found`.

#### 5.2.8 `plugness_read` (IF-MCP-14)

Reader access for agents. Operation `reader.query`.

Input schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["operation"],
  "properties": {
    "operation": {"enum": ["role", "effective_config", "provenance", "run_config", "diagnostics", "list"]},
    "role": {"type": "string"},
    "phase": {"enum": ["before_assignment","before_turn","on_input","before_tool","after_tool","on_complete","on_period"]},
    "task_conditions": {"type": "object"},
    "include": {"type": "array", "items": {"type": "string"}},
    "rule_id": {"type": "string"},
    "key_path": {"type": "string"},
    "attempt_id": {"type": "string"},
    "kind": {"type": "string"},
    "filter": {"type": "object"},
    "cursor": {"type": "string"}
  }
}
```

Output: the Reader response of 3.5.2 (`status`, `cause`, `snapshot_id`, `complete`, `cursor`, `diagnostics`, `runtime_application`, `result`). The agent's queries use the snapshot of its own run (`snapshot` is not an input). `run_config` is limited to attempts of the caller's subtree. Errors: the Reader `cause` values are returned inside the response (`status: error`), not as tool errors.

#### 5.2.9 `plugness_hub_send` (IF-MCP-15)

Sends one Hub message. Operation `hub.send`.

Input schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["to", "type", "payload"],
  "properties": {
    "to": {"type": "string", "pattern": "^[a-z0-9-]+@[a-z0-9-]+$"},
    "type": {"enum": ["question", "progress"]},
    "payload": {"type": "object"}
  }
}
```

Output: `{"message_id": string}`. The Hub message has the fixed fields `from`, `to`, `task_id`, `type`, `payload`, `chain` (AC-HUB-2) plus `message_id` (AC-HUB-6). The server fills `from` (the session's Handle), `task_id` (the session's task), and `chain` (the incoming call chain plus the sender); the caller supplies only `to`, `type`, `payload`. For an agent caller the tool accepts `type` values `question` and `progress` only (PROPOSED: `assign`, `amend`, and `cancel` are the delegation tools, and `submit` is `plugness_report_done`; those types map to state changes that only Plugness code may cause). Errors: `routing_denied` (no route or Link), `loop_detected` (the sender's Handle already in `chain`), `depth_limit`, `schema_invalid` (the message goes to the dead-letter queue), `backpressure` (queue length limit reached), `domain_mismatch`.

#### 5.2.10 `plugness_knowledge_search` (IF-MCP-16)

Keyword search in the session's fixed index version. Operation `knowledge.search`.

Input schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["query"],
  "properties": {
    "query": {"type": "string", "minLength": 1, "maxLength": 1000},
    "k": {"type": "integer", "minimum": 1, "maximum": 50, "default": 5}
  }
}
```

Output schema:

```json
{
  "type": "object",
  "additionalProperties": false,
  "required": ["index_version", "results"],
  "properties": {
    "index_version": {"type": "string"},
    "results": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["doc_id", "version", "location", "snippet", "score"],
        "properties": {
          "doc_id": {"type": "string"},
          "version": {"type": "string"},
          "location": {"type": "object", "required": ["file", "line_start", "line_end"], "properties": {"file": {"type": "string"}, "line_start": {"type": "integer"}, "line_end": {"type": "integer"}}},
          "snippet": {"type": "string", "maxLength": 2000},
          "score": {"type": "integer", "minimum": 0}
        }
      }
    }
  }
}
```

The index version is the one fixed at session start (FR-KIX-01). Results carry document ID, version, and source location (file and line range). `score` is an integer (thousandths). Snippets pass through the Input Shield (FR-KIX-01). Errors: `index_unavailable`, `invalid_input`, `not_found` (no `Knowledge` reference).

#### 5.2.11 `plugness_control`

Sends one Agent Control command to the running session of a delegated task. Operation `task.control`. The task must be a Sub-agent task of the calling Main Agent, and `Project.spec.control.issuers` must contain `main_agent` (DR-CTL-07, DR-CTL-09). `text` belongs to `steer`, `class` to `change-class`, and `clear_steer` to `resume`. A change of Class that needs an approval creates the request; a person decides it.

#### 5.2.12 `plugness_link`

Calls one Agent of `links.allow` and waits for its answer (at most five minutes). Operation `link.call`. The called Agent runs its own session with its own tools and boundary. The server adds the call chain; a target outside the list, a Handle that is already in the chain, and a chain deeper than `links.max_depth` are refused. The answer is returned after it passed the Output Check of the called Blueprint; nobody has to accept it.

### 5.3 Delegation rules

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-MCP-17 | The delegation tools shall be listed only to sessions whose Blueprint has a `delegate` table. | Baseline | E: see IF-MCP-03. |
| IF-MCP-18 | `plugness_delegate` shall create the task in the Ledger, render the Brief, and pass the task to the Dispatcher. The contract shall be recorded as a Brief version (`contract_version`, starting at 1). | FR-DLG-02. Start value 1 is PROPOSED. | E: Given a delegation When listed Then `contract_version` is 1 and a Brief is stored. |
| IF-MCP-19 | A delegation shall not exceed the caller's authority: `scope` and `budget` shall be less than or equal to the caller's values. A larger value shall be refused with `scope_exceeds_caller` or `budget_exceeds_caller`. | Baseline | U: Given a caller budget of 2 USD When a delegation asks 3 USD Then `budget_exceeds_caller`. |
| IF-MCP-20 | Two-level delegation is the default: a Sub-agent shall not create Sub-agents. If it needs another agent it shall ask the Main Agent through `plugness_hub_send` (type `question`). The tools of 5.2.1 to 5.2.6 are not listed to a Sub-agent session, and a call by name shall be refused with `depth_limit`. | Baseline | E: Given a Sub-agent session When it calls `plugness_delegate` Then `depth_limit`. |
| IF-MCP-21 | `plugness_accept` shall succeed only when (a) the task is in `checking`, (b) the Output Check result of the named attempt is `pass`, (c) the artifact version of the attempt matches, and (d) the attempt's `contract_version` equals the task's current one. A Sub-agent report or a passing automatic check alone shall not make the task accepted. The core shall write an `acceptance` Trail record that links attempt ID, artifact version, and check result. | FR-LDG-02 | E: Given a report with a failing check When accept is called Then `check_not_passed`. |
| IF-MCP-22 | A task with `Check.auto_accept: true` shall move from `checking` to `done` on a passing check without an accept call; the acceptance shall be recorded as delegated policy with the policy ID. | Baseline | E: Given `auto_accept: true` When the check passes Then `done` and an `acceptance` record with the policy ID. |
| IF-MCP-23 | `plugness_request_changes` shall increase `contract_version` by 1. A result whose attempt has an older `contract_version` shall be reported by `plugness_collect` with `stale: true` and shall not be merged automatically. | FR-DLG-02 | U: Given a change request after a submission Then `collect` shows `stale: true`. |
| IF-MCP-24 | `plugness_cancel` shall set the state to `cancelling` and shall not set `cancelled` until the host driver confirms termination. A tool result or artifact that arrives between the request and the confirmation shall be kept with a `late` mark and not merged. External writes started before the request are not undone; if the Trail shows a `write_intent` without a `write_result`, the task shall pass through `reconcile` before `cancelled`. | FR-DLG-03 | F: Given a late result When it arrives Then `late: true` and no merge. |
| IF-MCP-25 | Every mutating delegation call (`delegate`, `accept`, `request_changes`, `cancel`) shall carry the coordinator `epoch` of the calling session. A call with an epoch different from the task tree's current epoch shall be refused with `stale_coordinator`. | FR-DLG-05 (priority S). | F: Given a restarted Main Agent When the old one calls Then `stale_coordinator`. |
| IF-MCP-26 | A Sub-agent's Handle, tool set, and Fence shall come from the Blueprint named in the delegation and shall not be changed by the delegation input. | AC-DSP-1, AC-DSP-5. | U: Given a delegation with extra tools in `scope.tools` Then the tools are intersected with the Blueprint's set. |
| IF-MCP-27 | When the host offers sub-agent definition files, `apply` may generate them from the delegate table; when it does not, Plugness shall start the Sub-agent as a separate host process. The delegation tools are the same in both cases. | G0-04. | E: Given each path When a task is delegated Then the same tool results are returned. `[UNVERIFIED:G0-04]` |
| IF-MCP-28 | `plugness_note_append` shall append one entry to a shared note. Input: `{name: string (note file name under the caller's own `shared` sub-directory, `^[a-z0-9][a-z0-9._-]{0,63}$`), text: string (1 to 65536 bytes UTF-8)}`. Output: `{index: integer, entry_hash: string, bytes: integer}`. The tool shall hash-chain the entry to the previous one (DR-SWS-02), shall refuse a name outside the caller's own sub-directory with a denial, and shall write a Trail record. Existing entries shall never change. | DR-SWS-02; ADR-023 | U: Given a note with 3 entries When called Then index 3 and the hash covers entry 2. E: Given a name that points into another Agent's sub-directory Then denied. |

---

## 6 Library API (LIB)

Purpose. Application code opens a project, plans, runs sessions, and receives events from TypeScript and Python. Parent: FR-OPS-04 (priority S), FR-OPS-01, FR-OPS-02, CON-1. Source: Baseline. Milestone M7 (S), minimal bindings if time allows (DQ-6).

### 6.1 Packages

| Package | Registry | Content | Source |
| --- | --- | --- | --- |
| `plugness` | npm | TypeScript wrapper, type declarations, CLI entry (`bin`) | Baseline |
| `@plugness/native-<os>-<arch>[-<libc>]` | npm | napi-rs add-on and CLI executable; `optionalDependencies` of `plugness` | Baseline |
| `@plugness/connector` | npm | Helper to write connectors and extensions in TypeScript | Baseline |
| `plugness` | PyPI | Python wrapper, type stubs, abi3 wheel (PyO3 module, CLI executable included) | Baseline |
| `plugness-connector` | PyPI | Helper to write connectors and extensions in Python | Baseline |

Registry packaging is deferred in this release (NFR-OTH-05); the source build shall provide the same API. Both registries and the CLI share one version.

### 6.2 Operation to function map

TypeScript is camelCase and Python is snake_case. The dot in an operation name becomes an object path. Every function takes one object (dictionary) argument and returns the `data` of the envelope typed from the schema; it does not take a positional argument list.

| Operation | TypeScript | Python | Notes |
| --- | --- | --- | --- |
| open | `Plugness.open({root, daemon?, tokenPath?})` | `plugness.open(root=…, daemon=…, token_path=…)` | Validates the configuration and builds the snapshot. `daemon`: `"auto"` (default, use if reachable), `"never"`, `"require"` (PROPOSED). |
| `config.validate` | `pg.validate({...})` | `pg.validate(...)` | |
| `config.plan` | `pg.plan({host, blueprint?})` | `pg.plan(...)` | |
| `config.apply` | `pg.apply({host, confirmed})` | `pg.apply(...)` | |
| `config.drift` | `pg.drift({...})` | `pg.drift(...)` | |
| `config.explain` | `pg.explain({...})` | `pg.explain(...)` | |
| `config.diff`, `freeze`, `convert`, `golden.verify` | `pg.diff`, `pg.freeze`, `pg.convert`, `pg.goldenVerify` | `pg.diff`, `pg.freeze`, `pg.convert`, `pg.golden_verify` | PROPOSED names (FR-OPS-01 lists the operations, |
| `reader.query` | `pg.reader.query({operation, ...})` | `pg.reader.query(operation=…, …)` | |
| `session.run` | `pg.run({blueprint, domain, brief, onApproval?, signal?})` returns `Session` | `await pg.run(blueprint=…, domain=…, brief=…, on_approval=…)` | |
| `session.resume` | `pg.resume({sessionId})` | `pg.resume(session_id=…)` | |
| `live.*` | `pg.live.get/set/history` | `pg.live.get/set/history` | |
| `control.send` | `session.control.stop/pause/resume/steer/changeClass` | `session.control.stop/pause/resume/steer/change_class` | |
| `approval.*` | `pg.approvals.list/decide` | same | `onApproval` callback is the in-process form (6.3). |
| `ledger.*` | `pg.ledger.list/show` | same | |
| `task.*` | `pg.tasks.delegate/collect/accept/requestChanges/cancel` | `pg.tasks.delegate/collect/accept/request_changes/cancel` | `task.report_done` and `note.append` are internal and have no library function. `hook.decide` is a test-support function (IF-LIB-14). |
| `hub.send` | `pg.hub.send({...})` | same | |
| `knowledge.*` | `pg.knowledge.build/search` | same | |
| `trail.*` | `pg.trail.verify/query/replay` | same | |
| `doctor.run` | `pg.doctor({probe?, require?})` | same | |
| `cache.purge` | `pg.cache.purge({...})` | same | |
| `watch.metrics` | `pg.watch.metrics({...})` | same | |
| `serve.start` | `pg.serve()` | same | |
| `pack.lock` | `pg.packs.lock({check?})` | `pg.packs.lock(check=…)` | Refreshes `packs.lock` (ADR-040). |
| `hook.decide`, `conformance.call`, `conformance.bless` | `pg.hook.decide`, `pg.conformance.call`, `pg.conformance.bless` | `pg.hook.decide`, `pg.conformance.call`, `pg.conformance.bless` | Test support (IF-LIB-14). |
| extensions | `pg.extensions.rule(name, fn)`, `pg.extensions.scanner(...)` | same | 6.5 |
| backends | `pg.backends.use(name, impl)` | same | 6.5 |

### 6.3 Types, events, errors

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-LIB-01 | The library shall expose the types generated from the operation schemas of Section 3 and Annex B. Input errors shall appear at compile time (TypeScript) or as an immediate exception (Python) before any call into the core. | Baseline | U: Given a missing required field When calling `pg.run` Then `PlugnessError` with `PLG-` code `invalid_params` is raised synchronously. |
| IF-LIB-02 | `pg.run` shall return a `Session` object with: `id`, `events()` (async iterator of the events of 3.6), `result()` (resolves to `{status, evidence, artifacts}`), `control` (`stop`, `pause`, `resume`, `steer`, `changeClass`), and `cancel()` (a termination request). | Baseline | E: Given a fake-host session When iterated Then events arrive and `result()` resolves. |
| IF-LIB-03 | The event types shall be exactly: `decision`, `approval_request`, `config_applied`, `turn_started`, `turn_ended`, `check`, `state_change`, `host_output`, `error`; shapes as IF-IPC-22 and IF-IPC-23. | Baseline | C: see IF-IPC-22. |
| IF-LIB-04 | The `onApproval` callback shall receive an `ApprovalRequest` with fields `requestId`, `tool`, `command` (string|null; the command line for shell tools), `summary`, `expires`, and methods `allow()` and `deny(reason)`. Not answering before `approvals.timeout` (default 15 min) shall be a denial. An answer shall apply to that request only. | `, `req.deny(…)`); AC-ATT-2, AC-ATT-6. Field list PROPOSED. \| E: Given a callback that never answers When 15 min pass (fake clock) Then the decision is `deny` and a Trail record exists. |
| IF-LIB-05 | An operation failure shall raise `PlugnessError` with fields `code` (`PLG-nnnn`), `message`, `diagnostics` (array of Diagnostic). A decision of `deny` or `ask` shall not be an exception: it is an event and a return value. | Baseline | U: Given an invalid project When `Plugness.open` runs Then `PlugnessError` has `code` starting `PLG-` and a non-empty `diagnostics`. |
| IF-LIB-06 | Every long-running function shall accept a cancellation token (`AbortSignal` in TypeScript; `asyncio` task cancellation in Python). Cancellation is a termination request. Termination shall be confirmed by a `state_change` event. | Baseline | F: Given a cancelled `pg.run` When the host exits Then `state_change` to `cancelled` arrives. |
| IF-LIB-07 | The core call shall not block the caller thread. The Python binding shall release the GIL during a core call. | Baseline | M: Given 8 Python threads When each calls the core Then they run in parallel (CPU time sums above wall time). |

### 6.4 Sync and async rules

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-LIB-08 | The TypeScript API shall be asynchronous (every operation returns a `Promise`; events are an async iterator). It shall offer no synchronous variant. | Baseline. The absence of a sync TypeScript API is PROPOSED. | I: Given the type declarations Then no operation returns a non-Promise value. |
| IF-LIB-09 | The Python API shall be asynchronous (`async def`, async iterator). `plugness.open_sync` shall provide a synchronous variant that is a thin wrapper over the asynchronous API (it runs the same coroutine on a private event loop) and shall not reimplement any operation. | Baseline | U: Given `open_sync` When an operation runs Then the result equals the async result. |
| IF-LIB-10 | A callback (`onApproval`, extension functions) may be synchronous or asynchronous. A callback that throws or exceeds its timeout shall give `deny` for an approval or extension decision. | D9, FR-POL-04, | F: Given a callback that throws When a decision needs it Then `deny`. |

### 6.5 Extension and backend registration; no decision logic

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-LIB-11 | `pg.extensions.rule(name, fn)`, `pg.extensions.scanner(...)`, and `pg.backends.use(name, impl)` shall register in-process callbacks. A registered function shall follow the extension contract of Section 8 (request JSON in; `decision` and `reason` out) and shall be subject to the extension timeout. A registered backend shall pass the conformance suite of Section 9 before it is used. | FR-OPS-06, FR-OPS-07. | E: Given a callback rule that returns `allow` for a denied rule Then the final decision stays `deny`. |
| IF-LIB-12 | The TypeScript and Python code shall contain only: type declarations, marshalling of JSON to and from the core, asynchronous wrappers, event streams, and extension helpers. It shall contain no decision logic: no evaluation of policy, no merging of configuration, no state-machine transition, no schema validation beyond the type-level shape. | CON-1 | I: Given a code review of `bindings/` When searched Then no import of rule-evaluation or transition logic exists; C: Given the conformance vectors When run through each binding Then the decisions equal those of the Rust core. |
| IF-LIB-13 | If the in-process binding cannot be built for a platform, the binding shall call the bundled executable over the IPC protocol of Section 3 using a private endpoint (`PLUGNESS_HOME` set to a temporary directory owned by the caller) and shall keep the same API. | G0-10 plan B. The use of the IPC protocol for that path is PROPOSED, see ISS-C-10. | E: Given the subprocess mode When the vector set runs Then results equal the in-process mode. |

Example (non-normative), TypeScript:

```ts
import { Plugness } from "plugness";

const pg = await Plugness.open({ root: "." });
const session = await pg.run({
  blueprint: "coder",
  domain: "default",
  brief: { from: "review-task", values: { task_id: "t-001", goal: "Fix the failing test", done_criteria: ["npm test passes"], base_commit: "HEAD" } },
  onApproval: async (req) => (req.command?.startsWith("git push") ? req.deny("push is done by a person") : req.allow()),
});
for await (const ev of session.events()) {
  if (ev.type === "decision") console.log(ev.data.tool, ev.data.decision, ev.data.rule_id);
}
const result = await session.result();
```

Example (non-normative), Python:

```python
import plugness

async def main():
    pg = await plugness.open(root=".")
    session = await pg.run(blueprint="coder", domain="default",
                           brief={"from": "review-task", "values": {"task_id": "t-001", "goal": "Fix the failing test",
                                                                   "done_criteria": ["npm test passes"], "base_commit": "HEAD"}})
    async for ev in session.events():
        if ev.type == "decision":
            print(ev.data["tool"], ev.data["decision"], ev.data["rule_id"])
    result = await session.result()
```

### 6.6 Test-support functions

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-LIB-14 | The library shall expose `pg.hook.decide`, `pg.conformance.call`, and `pg.conformance.bless` (Python: same names). Each shall call the same `plugness-api` function as the IPC method of 3.5.8, shall require the operator role, and shall return the `data` of the envelope. They shall contain no decision logic (IF-LIB-12). | ADR-040 (d). | C: Given a vector When run by `pg.conformance.call` and by IPC Then the envelopes are equal. |

---
## 7 Host Integration (HOST)

Purpose. The Plugness side of the integration with Claude Code and Codex: the hook command, the event tables, the Codex App Server client, the launcher, and the generated files. Parent: EI-10, EI-11, FR-HST-01 to FR-HST-12, FR-SES-04, FR-OPS-08, NFR-AVL-01. Source: Baseline. Milestones M2, M3, M4.

Rule for this section: the host side (hook payload fields, hook output format, settings keys, Codex message fields not stated in this annex) is **adapter input**. This annex states what the Plugness adapter shall do with it and tags the unknown part `[UNVERIFIED:G0-nn]`. The closure rule (`docs/design/SRS.md` B.1) applies: where a host lacks a mechanism, Plugness supplies one; the plan A, B, C of each G0 item is the candidate list.

Host identifiers (ADR-038): `claude` and `codex` everywhere, that is CLI `--host claude`, `plugness hook claude <event>`, operation parameters, and file names. `plugness hook codex <event>` is not defined in this release, because Codex has no pre-call hook path; the hook command accepts the host `claude` only (ISS-C-11).

### 7.1 Hook command contract (`plugness hook <host> <event>`)

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-HOST-01 | `plugness hook <host> <event>` shall read the host's JSON from standard input until end of input, write the host-defined output to standard output, and exit with the code the adapter requires for that decision. The input shall be treated as adapter input; the adapter normalizes it into the Plugness request `{domain, session, role, host, phase, tool, tool_input, call_chain}` (the `decide` input). `[UNVERIFIED:G0-01]` | Baseline | E: Given a fake Claude host When it sends a `PreToolUse` payload Then stdout holds a deny or allow output in the fake host's format and the exit code is the adapter's. |
| IF-HOST-02 | The adapter shall not rely on any host field name that this annex has not listed as verified. Until spike G0-01 passes, the names used in the adapter shall be kept in one table in the host capability manifest (`hosts/*.yaml`, FR-HST-08) so that they can be corrected without code change. | FR-HST-08; Appendix B. | I: Given the adapter source When searched for payload field names Then they occur only in the manifest. |
| IF-HOST-03 | A hook call shall process in this order: (1) read and parse stdin (input size at most `hook.max_input`, 8 MiB, PROPOSED, [PD-C03]); input that is not valid JSON, lacks a required field, is larger than `hook.max_input`, or names an unknown event is denied with `PLG-9074` (reason `invalid_hook_input`) or `PLG-9075` (reason `unknown_event`) (ADR-087); (2) freshness check of the snapshot (compare size and modification time of every file in `inputs[]`; no hash recomputation); (3) load the snapshot; (4) if a daemon endpoint exists, connect with role `agent` and call `hook.decide`, else call the core in process; (5) obtain the decision; (6) write the Trail record; (7) only if the record is stored, return the decision. | FR-DEC-06. Step numbering PROPOSED. | F: Given a Trail write that fails When a `PreToolUse` call runs Then the result is `deny` and no `allow` is returned. |
| IF-HOST-04 | A hook call shall not start a frontend, shall not write any file other than Trail records (and the first-call attach records, IF-HOST-09), and shall not execute the tool. | FR-HST-09, FR-FEP-10 | E: Given a monitor When 100 hook calls run Then the only writes are to `plugness.db`. |
| IF-HOST-05 | Each hook call shall be independent. Shared state shall be only SQLite and the Live Config files. | FR-HST-09 | U: Given two calls in reverse order When run Then each result depends only on stored state. |
| IF-HOST-06 | Each hook call shall have a total time budget `hooks.timeout` (default `2s`, `Project.spec.hooks`). A watchdog inside the hook process shall fire at the budget and shall produce the denial output of IF-HOST-08 before the process exits. The host-side timeout configured by `apply` shall be larger than `hooks.timeout`, so that the watchdog fires first. `[UNVERIFIED:G0-01]` | G0-01 plan B (watchdog shorter than the host timeout). | F: Given a decision that sleeps 5 s When `hooks.timeout` is 2 s Then the output is a denial with `PLG-9001` after about 2 s. |
| IF-HOST-07 | The fail-closed table below shall hold for every security event. A security event is: session start, `UserPromptSubmit`, `PreToolUse`, `Stop`, and compaction (event names of session start and compaction `[UNVERIFIED:G0-02]`). `PostToolUse` is an observation event except for its Trail write. | ADR-007; FR-HST-06. The classification of `UserPromptSubmit`, `Stop`, session start, and compaction as security events is PROPOSED: See ISS-C-06. | F: see the table; each row is one fault-injection case. |
| IF-HOST-08 | A denial output shall include a message that starts with the code and states the reason, for example `PLG-9001 plugness hook unreachable; denied by fail-closed`. The message shall not contain a secret value or raw tool input. | Only `PLG-9001` is named in the sources; the other numbers are assigned in Annex B, [PD-C06]. | U: Given an unreachable daemon and failing direct call Then the message starts with `PLG-9001`. |
| IF-HOST-09 | The first hook call of a session shall attach it: (1) fix `PLUGNESS_SESSION` from the session ID the host reports; (2) run session start steps 1 to 4 (snapshot, Blueprint and Domain check, plan, enforcement measurement, Fingerprint); (3) if the measured level is below the required level, deny every call of the session; (4) create the Ledger task with `origin: host` in state `running`; (5) skip the steps the host already performed and record `workcell: none` and `launched_by: host` in the Fingerprint. A hook call that arrives for a session without an attach record shall be denied. | FR-SES-04; FR-HST-12 (Claude). | E: Given a fake host When the first call arrives Then one task with `origin: host` exists and the Fingerprint has `launched_by: host`. |
| IF-HOST-10 | A decision in headless mode shall be the same as in library, CLI, and daemon modes for equal inputs. | FR-DEC-08. | C: Given the vector set When run through `hook` Then the decisions equal the core's. |
| IF-HOST-11 | A single `plugness hook` call including snapshot load should meet p95 at most 50 ms. If the measured value misses it, the daemon path shall become the default for generated hook commands. | NFR-PERF-03 (S); G0-13. | M: Given 1000 calls on each platform When timed Then p95 is reported; if above 50 ms the generated hooks use the daemon. |

Fail-closed table:

| Case | Result | Reason code (symbolic) |
| --- | --- | --- |
| Stdin is not valid JSON, exceeds `hook.max_input`, or lacks a field the adapter needs | `deny` | `invalid_hook_input` |
| Event name unknown to the adapter | `deny` | `unknown_event` (PROPOSED) |
| `hooks.timeout` reached | `deny` | `hook_timeout` (`PLG-9001` text per Annex B [PD-C06]) |
| Internal error or panic | `deny` | `hook_internal_error` |
| Daemon unreachable and direct core call also fails | `deny` | `hook_unreachable`, text `PLG-9001` |
| Daemon unreachable and direct core call succeeds | normal decision | none |
| Snapshot missing or fails validation | `deny` every call | `snapshot_invalid` |
| Source files changed since the snapshot (size or modification time of `inputs[]`) | `deny`, message tells the user to run `plugness apply` | `snapshot_stale` |
| Live Config corrupt | `deny` | `live_corrupt` |
| Live Config read fails after bounded retries | `deny` | `live_unreadable` |
| Trail record cannot be written | `deny` | `trail_write_failed` |
| Measured level below required level at attach | `deny` every call | `enforcement_below_required` |
| Domain cannot be determined and no default Domain | `deny` every call | `no_domain` |
| Session without attach record (not the first call) | `deny` | `not_attached` |
| Observation event fails and `hooks.observe_fail_open` is `false` (default) | Denial output in the form the host accepts for that event (the adapter decides); the Trail records `hook_observe_failed` | `observe_failed` |
| Observation event fails and `hooks.observe_fail_open` is `true` | No denial; one Trail record `hook_observe_failed` if the Trail is writable | none |

For `Stop`, an internal failure of the Output Check is an `error` result, which is not a `pass` (FR-OCK-01): the adapter blocks the stop until the retry limit, after which the task becomes `failed`.

### 7.2 Event-to-handling tables

#### 7.2.1 Claude Code (hook path, `apply --host claude`)

Event names `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Stop` are the host hook events named in the design baseline. Session start and compaction events are `[UNVERIFIED:G0-02]`.

| ID | Host event | Plugness handling (order) | Components | Apply point | Mode applicability | Failure |
| --- | --- | --- | --- | --- | --- | --- |
| IF-HOST-12 | session start `[UNVERIFIED:G0-02]` | Record Fingerprint; fix Domain; inject Brief and the `<plugness-directive>` block. | FPR, DOM, BRF, WKC | at start | HL/CC: hook (G0-02 plan A); plan B: inject the block at each `UserPromptSubmit` (idempotent by revision); plan C: MCP resource required by the instruction block. LC/CC: core | deny (IF-HOST-07) |
| IF-HOST-13 | `UserPromptSubmit` | Input Shield check of the prompt; inject pending Steering as a `<plugness-directive rev="n" id="…" source="operator">` block. | ISH, CTL | P2 | HL/CC: hook. LC/CC: core before sending | deny: block the prompt |
| IF-HOST-14 | `PreToolUse` | 1. Trail pre-record (the Trail is written first); 2. Domain; 3. Tool Port and Fence; 4. Action Policy (plus extensions); 5. Web Gate; 6. delegation table; 7. return the decision. | TRL, DOM, TPT, FNC, POL, WEB, DSP, ATT | P1 | HL/CC and LC/CC: hook; plan B of G0-01: `plugness hook` guarantees a deny on any internal failure and host permission settings default to ask or deny; plan C: Agent SDK permission callback path | deny |
| IF-HOST-15 | `PostToolUse` | Input Shield check of the result; partial Output Shield check; Trail record; usage update. | ISH, OSH, TRL, BUD | P1 | hook; usage from payload (G0-03 plan A), from the host transcript in the per-session directory (plan B), or from a Plugness local gateway (plan C) | observation event: IF-HOST-07 |
| IF-HOST-16 | `Stop` | Run Output Check; if not `pass` and retries remain, block the stop and request the fix; at the retry limit allow the stop and set the task `failed`. | OCK, LDG | P1 | hook (HL/CC); LC/CC: turn loop | block stop (error is not pass) |
| IF-HOST-17 | compaction before/after `[UNVERIFIED:G0-02]` | Update the re-injection block (Brief, Ledger task summary, active Steering) in the form `<plugness-directive rev="r">`. | WKC | — | plan A: native events; plan B: re-inject at each prompt; plan C: MCP resource | deny |

Each row is one requirement: the adapter shall perform the stated handling for that event. Verification for IF-HOST-12 to IF-HOST-17: E: Given a fake Claude host When the event arrives with a crafted payload Then the stated handling occurs and the Trail has the matching records.

#### 7.2.2 Codex (Plugness-started, App Server client)

| ID | Host message | Plugness handling | Components | Apply point | Mode applicability | Failure |
| --- | --- | --- | --- | --- | --- | --- |
| IF-HOST-18 | Command execution approval request (`item/commandExecution/requestApproval`) | Action Policy decision: `allow` answers approve (one-time), `deny` answers refuse, `ask` creates a Human Attach request and answers on its result. The decision is recorded before the answer. | POL, ATT, TRL | P1 | LC/CX, HL/CX (launcher): approval path (G0-05 plan A); plan B: shell and file-write tools are off and the actions are Plugness MCP tools; plan C: read-only sandbox plus a Plugness-owned runner | answer refuse |
| IF-HOST-19 | File-change approval request (method name per the installed schema `[UNVERIFIED:G0-05]`) | Compare the changed paths with the allowed change paths; decide as above. | POL, OSH | P1 | as above | answer refuse |
| IF-HOST-20 | Item and turn events (`turn/started`, `item/started`, `item/completed`, `turn/completed`, deltas, `turn/diff/updated`) | Record in the Trail after execution; update usage. | TRL, BUD | — | LC/CX, HL/CX: events (usage per G0-03 plans) | record failure: stop the session (no `allow` is possible; later approvals are denied) |
| IF-HOST-21 | Before each `turn/start` (client side) | Input Shield check of the user input; attach active Steering. | ISH, CTL | P2 | LC/CX, HL/CX | do not start the turn |
| IF-HOST-22 | `turn/completed` | Run Output Check; if not `pass`, start the next turn with a fix request until the retry limit. | OCK | — | LC/CX, HL/CX | error is not pass |
| IF-HOST-23 | Stop request (Control `stop`) | Set the stop flag (all later decisions `deny`), send `turn/interrupt`, show `stopping` until `turn/completed` with status `interrupted`. | CTL | P1 | LC/CX, HL/CX (launcher) | stay `stopping`; deny every call |

Each row is one requirement. Verification: E: Given the fake Codex App Server When the message arrives Then the stated handling occurs and the response uses the same request `id`.

### 7.3 Codex App Server client responsibilities

Codex App Server concepts used by this annex: Thread (conversation), Turn (one user request and the agent work), Item (message, command, file change, tool call). The transport is stdio JSONL; the messages follow JSON-RPC 2.0 **without** the `jsonrpc` header. WebSocket transport is experimental and out of scope. Requests have `id`, `method`, `params`; responses have `id` and `result` or `error`; notifications have `method` and `params` and no `id`.

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-HOST-24 | The client shall start the Codex App Server as a child process on stdio and exchange JSONL. It shall not use the WebSocket transport. The command line that starts the server is adapter input `[UNVERIFIED:G0-06]`. | Baseline | E: Given the fake server When the client connects Then it uses stdin and stdout. |
| IF-HOST-25 | After connecting, the client shall send `initialize` with `clientInfo` (`name`, `version`) and, after the result, the notification `initialized` with empty `params`. It shall send no other request before that, and shall not send `initialize` twice on one connection. A new connection shall be initialized again. The client shall not enable experimental capabilities. | Baseline | U: Given a second `initialize` attempt Then the client refuses locally. |
| IF-HOST-26 | The receive loop shall classify each incoming message first as request (has `id` and `method`), response (has `id` and `result` or `error`), or notification (has `method`, no `id`). It shall answer every server-initiated request with a response of the same `id`, and shall never answer a notification. | Baseline | U: Given a notification Then no response is written. |
| IF-HOST-27 | The client shall keep separate state for Thread, running Turn, and Item. It shall treat the response of `turn/start` as "request accepted" and shall treat `turn/completed` with status `completed`, `interrupted`, or `failed` as the end of the Turn. It shall treat the final Item in `item/completed` as authoritative and delta events (`item/agentMessage/delta`, `item/commandExecution/outputDelta`) as provisional. It shall not conclude from the `items` array of a diff or plan update (`turn/diff/updated`) that no file change or tool run happened. | Baseline | E: Given a fake stream with deltas and a final Item When processed Then the stored Item equals the final one. |
| IF-HOST-28 | The client shall start a conversation with `thread/start` and continue one with `thread/resume`. It shall use `thread/read` only to read history. Each Plugness session shall use its own configuration directory and shall not read user-global settings. | FR-TPT-03; `[UNVERIFIED:G0-06]` for the directory mechanism. | E: Given a user-global config with a permissive setting When a session starts Then it is not applied. |
| IF-HOST-29 | The client shall start a Turn with `turn/start` carrying `threadId` and `input` as a list of items, for example `{"type":"text","text":"…"}`. | Baseline. | U: Given an input Then the message equals the reference form. |
| IF-HOST-30 | The client shall set the approval policy and sandbox mode at thread start so that every write and execution raises an approval request to the client (G0-05 plan A); if the spike shows this does not hold, the plans B and C of G0-05 apply and the client shall not run Codex with any built-in write or execution tool that bypasses the client. Plugness shall confirm the sandbox mode by measurement (`doctor --probe`). `[UNVERIFIED:G0-05]` | FR-HST-04; FR-FNC-02; B.1. | R: Given real Codex When a forbidden write is tried Then an approval request reaches the client or the tool is absent. |
| IF-HOST-31 | On a command-execution approval request the client shall answer with the decision pipeline result (7.2.2). It shall use one-time acceptance only and shall never choose a session-scope acceptance, even if the server offers one. It shall treat a managed-network approval request (it carries host and protocol information) as a network decision for the Egress rules, not as an ordinary command. After `serverRequest/resolved` it shall close the pending request; it shall not mark the command done until the Item reaches a final state. | AC-ATT-6. The answer's field names are adapter input `[UNVERIFIED:G0-05]`. | E: Given a server that offers session-scope acceptance Then the client answers one-time. |
| IF-HOST-32 | The client shall use `turn/interrupt` for `stop`. A successful response means "request received". The client shall show `stopping` until `turn/completed` reports `interrupted`. A lost connection shall not be treated as proof that started external actions were reverted. | FR-HST-04; AC-CTL-8. | F: Given a dropped connection after interrupt Then the state stays `stopping` until confirmed. |
| IF-HOST-33 | For `steer`, the client shall add the Steering block to the input of the next Turn after the Input Shield check (P2). When a Turn is running, it may deliver the check-passed block with `turn/steer`. | The mid-turn delivery rule is PROPOSED. | E: Given a `steer` during a Turn Then the block reaches the host after the shield check. |
| IF-HOST-34 | After a reconnect the client shall read or resume the stored Thread and compare the real state with the Ledger and the Trail intent records before any action. It shall not restart a write that already completed. | Baseline | F: Given a crash after `write_intent` Then the task goes to `reconcile`, not to a blind retry. |
| IF-HOST-35 | The client shall keep error categories and server messages distinct in events and the Trail: `ContextWindowExceeded`, `UsageLimitExceeded`, `Unauthorized`, `SandboxError`, `ResponseStreamDisconnected`, `BadRequest`, and any other category the server sends. | Baseline | U: Given each category Then the `error` event carries it unchanged. |
| IF-HOST-36 | The client shall generate or read the schema of the installed Codex version, record the host binary version in the Fingerprint, and refuse (exit code 5) a version outside the range of the capability manifest. The Class model and effort values shall be checked against `model/list` and shall not be hard-coded. | FR-FPR-01 | E: Given a version outside the range When `run` starts Then exit code 5. |
| IF-HOST-37 | Usage shall be obtained from the events. If an event carries no usage, the budget code shall record `usage_unknown` and use a conservative estimate flagged `estimated: true`. The event field names are adapter input `[UNVERIFIED:G0-03]`. | FR-BUD-03 | U: Given no usage Then `usage_unknown` is recorded. |

### 7.4 Launcher and shim contract (FR-HST-11)

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-HOST-38 | `apply --host <h>` shall generate a launcher: an executable shim named like the host command, placed under `.plugness/generated/bin/`, and the equivalent command `plugness run --host <h>`. The shim directory shall be put first on `PATH` by `plugness shell-env <h>`. | FR-HST-11. The directory is PROPOSED (it is inside the project, so apply writes nothing outside). | E: Given `apply` and the shell-env output When `codex` is typed Then the shim runs. |
| IF-HOST-39 | The shim shall find the real host executable by scanning the `PATH` entries, skipping its own directory. It shall not use an environment variable guard whose name starts with `PLUGNESS_` (the CLI ignores such variables, IF-CLI-05). | Baseline | U: Given a PATH with the shim first Then the real executable is found and no loop occurs. |
| IF-HOST-40 | The shim shall start the host through the Plugness integration: for Codex, the App Server client of 7.3 with a Plugness-managed configuration directory; for Claude Code, the Plugness-configured settings and, where required, the Agent SDK permission-callback path (G0-01 plan C). A session started by the shim shall have the same guarantees as a session started by `plugness run`. `[UNVERIFIED:G0-01]` `[UNVERIFIED:G0-06]` | FR-HST-11; FR-HST-05. | E: Given the fake host When started by the shim and by `plugness run` Then the decisions and Trail records are equal. |
| IF-HOST-41 | The shim shall write `launched_by: plugness` into the Fingerprint and shall perform session start steps 1 to 12 (FR-SES-01) except the steps the host owns. | FR-FPR-01. | U: Given a shim start Then the Fingerprint has `launched_by: plugness`. |
| IF-HOST-42 | If the shim cannot establish the guarantees (snapshot invalid, measured level below required, host version out of range), it shall refuse to start the host, print the reason code, and exit with code 4 (level) or 5 (host). It shall never execute the real host binary unwrapped. | NFR-AVL-01; ADR-007. | F: Given a missing snapshot When the shim runs Then the host is not started. |
| IF-HOST-43 | The shim shall reject user arguments that would override a Plugness-controlled option (sandbox mode, approval policy, configuration directory, Fence, model outside the Class), and shall pass through all others. The list of controlled options comes from the capability manifest. | PROPOSED: a shim that forwards an override would break the guarantee. | F: Given an override argument Then exit code 2 and the host is not started. |
| IF-HOST-44 | The shim shall return the exit code of the host session outcome using the mapping of `plugness run` (4.3.3). | PROPOSED consistent with `run`. | U: Given a failed task Then exit code 7. |
| IF-HOST-45 | A session started through the Plugness launcher (shim or `plugness run`) shall have the full guarantees (IF-HOST-40). A deliberate run of the unwrapped host binary shall be detected, not prevented: for Claude Code a hook call without an attach record is denied (IF-HOST-09); for Codex, `doctor` and the Trail audit shall list session files and host processes that have no attach record as `unmanaged_session`. Detection shall be reported as detection, not as prevention. | FR-HST-12; B.1 rule 6; ADR-029. The location of Codex session files is adapter input `[UNVERIFIED:G0-06]`. | E: Given a Codex session started without the shim Then `doctor` lists `unmanaged_session`. |

### 7.5 Generated file contracts

#### 7.5.1 What `apply` writes

| Host | File | Managed unit | Marker | Plugness content |
| --- | --- | --- | --- | --- |
| Claude Code | `.claude/settings.json` | Hook and permission entries | A hook entry is managed iff its command starts with `plugness hook`. A permission entry is managed iff it is listed in `applied.json` (PROPOSED, see ISS-C-04). | One hook entry per handled event of 7.2.1, command `plugness hook claude <event>`; permission entries that make "no hook answer" mean ask or deny (G0-01 plan B); the load scope that blocks local user settings (`[UNVERIFIED:G0-03]`). Key names of the file are adapter input `[UNVERIFIED:G0-01]`. |
| Claude Code | `.mcp.json` | The server entry named `plugness` | Server name `plugness` | Entry that starts `plugness mcp`. Key names `[UNVERIFIED:G0-11]`. |
| Claude Code | `CLAUDE.md` | Managed block | Markers (7.5.2) | Instruction block. |
| Claude Code | sub-agent definition files (optional) | Whole file | File header comment line | Generated from the delegate table only if the host supports it `[UNVERIFIED:G0-04]`. |
| Codex | `AGENTS.md` | Managed block | Markers (7.5.2) | Instruction block. |
| Codex | `.plugness/generated/codex/config.toml` | Whole file | The file is wholly generated | Sandbox mode, approval policy, MCP server entry for `plugness mcp`. Keys `[UNVERIFIED:G0-06]`. `plugness shell-env codex` prints the variable that makes Codex read this file. |
| both | `.plugness/generated/bin/*` | Whole files | Header comment | Launcher shims (7.4). |
| both | `.plugness/state/applied.json` | Whole file | — | Record (7.5.4). |

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-HOST-46 | `apply` shall change only managed parts. It shall leave every other byte of a shared file unchanged. It shall write nothing outside the project root and shall not write `~/.claude` or `~/.codex`. | FR-HST-02; CON-5 | E: Given a `CLAUDE.md` with user text around the block When `apply` runs Then the user text is byte-identical. |
| IF-HOST-47 | `apply` shall be idempotent: with unchanged configuration a second run shall produce byte-identical files and a byte-identical `applied.json`, and shall not create a backup. Generated content shall contain no time, session ID, or task state. | FR-HST-02. | U: Given two runs Then equal hashes and one backup set. |
| IF-HOST-48 | `apply` shall order its work: compute the change, show it, obtain confirmation (skipped by `--yes`), write backups, write files, write `applied.json`. A failure after the first file write shall leave the previous backups usable and shall report each file's state. | Failure rule PROPOSED. | F: Given a failure during the second file Then the first file has a backup and `drift` reports the partial state. |

#### 7.5.2 Instruction block (`CLAUDE.md`, `AGENTS.md`)

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-HOST-49 | The block shall be delimited by exactly the lines `<!-- plugness:begin -->` and `<!-- plugness:end -->`. The begin line shall carry no attribute. A file shall contain at most one block. | FR-OPS-08; ADR-038 (ISS-C-02). | U: Given a file with both marker lines Then the parser finds the block; Given a begin line with an attribute Then it is not a marker. |
| IF-HOST-50 | The block shall be static: no time, no session ID, no task state. It shall carry the snapshot ID on exactly one text line inside the block, of the form `plugness-snapshot: sha256:<64 hex>`, so that `drift` can check that the block was generated from the current configuration. | Baseline; ADR-038 (line form PROPOSED). | U: Given a block with a task state Then the generator test fails. |
| IF-HOST-51 | The block should be at most 40 lines and 4 KiB. Together with the user's own instructions it shall stay inside the combined limit of the host (Codex `project_doc_max_bytes`, documented default 32 KiB; the installed value is read by `doctor`). `doctor` shall warn when the path total exceeds 75 % of the limit. | Baseline | M: Given a 30 KiB `AGENTS.md` When `doctor` runs Then a warning is issued. |
| IF-HOST-52 | The block shall state what is enforced and what is advice, shall point agents to `plugness_read` for configuration, to `plugness_report_done` for completion, and to `plugness_status` for task state, and shall say that a denial reason code is to be reported and not worked around. It shall contain only project-wide guidance, not Blueprint-specific instructions. | Baseline. | I: Given the generated block Then it contains the three tool names and the enforced/advice split. |

#### 7.5.3 Backup format

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-HOST-53 | Before overwriting or creating a file, `apply` shall copy the current file into `.plugness/state/backups/<UTC time as YYYYMMDDTHHMMSSZ>-<first 8 hex of snapshot ID>/<path relative to the project root>` and write `backup.json` in that directory: `{"schema":1,"snapshot_id":Hash,"host":string,"files":[{"path":string,"existed":bool,"sha256_before":string\|null}]}`. A file that did not exist has `existed: false` and no copy. | The original design text states "copy into `.plugness/state/backups/`". The layout is PROPOSED. | U: Given an apply that changes two files Then the directory holds two copies and `backup.json` lists both. |

#### 7.5.4 `applied.json` format

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-HOST-54 | `.plugness/state/applied.json` shall be one JSON document (canonical JSON, RFC 8785, `\n` at end) with the shape below. Hashes shall be SHA-256 of the managed part after normalizing line endings to `\n`. | Baseline. Content PROPOSED. | U: Given an apply Then `applied.json` validates against the schema and its hashes match the files. |

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `schema` | int | Y | `1`. |
| `snapshot_id` | Hash | Y | Snapshot used by the last apply. |
| `hosts` | object | Y | Key: `claude` or `codex`. |
| `hosts.<h>.manifest_version` | string | Y | Host capability manifest version used. |
| `hosts.<h>.files` | array<object> | Y | One per managed file, sorted by `path`. |
| `files[].path` | string | Y | Relative, `/` separators. |
| `files[].kind` | enum(json_entries,block,whole) | Y | |
| `files[].managed_sha256` | Hash | Y | Hash of the managed part: for `block` the lines from the begin marker to the end marker inclusive; for `json_entries` the canonical JSON array of the managed entries; for `whole` the file bytes. |
| `files[].entries` | array<object> | N | For `json_entries`: `{"id": string, "sha256": Hash}` per managed entry (hook entry or permission entry). |
| `files[].block_lines` | int | N | For `block`. |

Example (non-normative):

```json
{"schema":1,"snapshot_id":"sha256:3f9c…a1","hosts":{"claude":{"manifest_version":"2026-10-01","files":[
 {"path":".claude/settings.json","kind":"json_entries","managed_sha256":"sha256:…","entries":[{"id":"hook:PreToolUse","sha256":"sha256:…"}]},
 {"path":"CLAUDE.md","kind":"block","managed_sha256":"sha256:…","block_lines":38}]}}}
```

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-HOST-55 | `drift` shall recompute the managed hash of each recorded file and report: `ok` (equal), `modified` (differs), `missing` (file or managed part absent), `stale_snapshot` (equal to the record but the block's snapshot ID differs from the current snapshot). Changes outside the managed parts shall not be reported. Any state other than `ok` shall give exit code 10. | Baseline. States PROPOSED. | E: Given a hand-edited hook entry When `drift` runs Then `modified` and exit code 10. |

---

## 8 Extension Protocol (EXT)

Purpose. Project-owned code extends rules, connectors, checks, scanners/classifiers, and backends. Parent: EI-17, FR-OPS-06, FR-POL-04, NFR-SEC-08. Source: Baseline. Milestone M2 (rule), M5 (others).

### 8.1 Declaration (`plugness_ext/<name>/extension.yaml`)

`Extension` is the 15th kind (Annex B owns the schema). The fields known from the sources, plus proposals:

| Field | Type | Req | Default | Constraints | Source |
| --- | --- | --- | --- | --- | --- |
| `apiVersion` | string | Y | | `plugness/v1alpha1` | Baseline |
| `kind` | string | Y | | `Extension` | Baseline |
| `metadata.name` | string | Y | | Lowercase letters, digits, hyphens, at most 64 characters; equals the directory name `<name>` (PROPOSED) | Baseline |
| `spec.type` | enum | Y | | `rule`, `connector`, `check`, `scanner`, `classifier`, `backend` (five kinds, with scanner and classifier written as two values, PROPOSED, ISS-C-13) | Baseline |
| `spec.run` | array<string> | Y | | Command and arguments (no shell string), for example `["python","-m","ticket_rules"]`; run with the project root as working directory | Baseline |
| `spec.timeout` | duration | N | `500ms` | Per call. `500ms` is the value in the source example; the default is PROPOSED. Range `10ms` to `60s` (PROPOSED) | Baseline |
| `spec.protocol` | int | Y | | Extension protocol version, this release `1` | Baseline |
| `spec.mode` | enum(command,resident) | N | `command` | PROPOSED name for the two execution methods of | Baseline |
| `spec.code_sha256` | Hash | N | | Declared code hash; if present the loader enforces it (8.3). PROPOSED field name, see ISS-C-14 | FR-OPS-06 |
| `spec.interface` | string | for `backend` | | The Backend interface name (Section 9) | PROPOSED |

Example (non-normative):

```yaml
apiVersion: plugness/v1alpha1
kind: Extension
metadata: {name: ticket-rules}
spec:
  type: rule
  run: ["python", "-m", "ticket_rules"]
  timeout: 500ms
  protocol: 1
```

`Policy.spec.extensions: [ticket-rules]` references a rule extension.

### 8.2 Execution methods and messages

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-EXT-01 | In mode `command` the core shall start `spec.run` once per call, write one request JSON line to standard input, close standard input, read one response JSON line from standard output, and wait for exit. An exit code other than 0 shall be a failure (`deny`). Standard error shall be ignored except for its first 4 KiB in the log. | Baseline. Details PROPOSED. | F: Given an extension that exits 1 Then the decision is `deny`. |
| IF-EXT-02 | In mode `resident` the core shall keep the process for the session, speak JSON-RPC 2.0 (one message per line) with method `extension.call` (params: the request object), and send `handshake` first with `{"protocol": int}`; the extension shall answer `{"protocol": int, "name": string}`. A protocol mismatch shall prevent loading. | Method names PROPOSED. | E: Given a resident rule extension Then the first call includes the handshake. |
| IF-EXT-03 | In callback mode (library only) the registered function shall receive the request object and return the response object; it is subject to `spec.timeout` or `ext.default_timeout`. | Baseline | E: see IF-LIB-11. |
| IF-EXT-04 | The request object for a `rule` extension shall be `{"protocol": 1, "extension": string, "call_id": string, "type": "rule", "request": {"domain", "session", "role", "host", "phase", "tool", "input", "chain", "snapshot_id", "live_revision"}, "clock": string}`, where `clock` is the RFC 3339 time that the caller passed to `decide`. | this object form is PROPOSED. | U: Given a decision Then the request validates against the schema. |
| IF-EXT-05 | The response of a `rule` extension shall be `{"decision": "deny"\|"ask"\|"allow", "reason": string}` and nothing else. The core shall treat any other shape, a missing key, an extra key, or an unknown `decision` value as malformed (`deny`). `reason` shall have at most 1024 characters (PROPOSED); longer text is truncated in the record. | FR-POL-04. | U: Given `{"decision":"maybe"}` Then `deny`. |
| IF-EXT-06 | The final decision shall be the strictest of the rule decision and all extension decisions (`deny > ask > allow`). An `allow` response shall not change the rule decision. A timeout, a crash, a non-zero exit, or a malformed response shall be `deny`. An extension shall not relax a decision. | FR-POL-04; AC-POL-5. | P: Given random combinations Then the combine function is commutative, associative, and never less strict than the rule decision. |
| IF-EXT-07 | Extension results shall be inputs to `decide` (the `extension_results` argument). The decision function shall not start extensions. The caller shall run them before `decide` and shall convert timeouts and errors to `deny` results. | CON-7. | I: Given the policy crate Then it has no process-spawn dependency. |
| IF-EXT-08 | The request and response objects for the other types shall be: `check`: request `{"protocol","extension","call_id","type":"check","workcell": string,"task_id": string,"attempt_id": string}`, response `{"result":"pass"\|"fail"\|"error","detail": string}`; `scanner`: request `{…,"type":"scanner","kind":"output"\|"diff","content_ref": string}`, response `{"findings":[{"rule": string,"location": string,"kind": string}]}`; `classifier`: request `{…,"type":"classifier","text": string}`, response `{"scores": object<string,int>}` with integer thousandths from 0 to 1000; `connector`: through the connector framework of Section 10; `backend`: through the backend protocol of Section 9. A classifier or scanner error or timeout shall block (fail-closed). | PROPOSED: the sources define only the `rule` contract. Classifier score unit follows AC-ISH-3. | U: Given each type Then request and response validate. |

### 8.3 Loading order and hash pinning

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-EXT-09 | Extensions shall be loaded in declared order: the order of the names in the referencing `Policy.spec.extensions` list; for the other types, the order in the referencing resource or, when several, ascending resource name. Loading shall compute the code hash. | The tie rule is PROPOSED, ISS-C-14. | U: Given two extensions listed in a Policy Then load order equals list order. |
| IF-EXT-10 | The code hash shall be SHA-256 over the canonical JSON array of `[relative path, SHA-256 of file bytes]` pairs for every regular file under `plugness_ext/<name>/`, sorted by path, with `/` separators and LF-normalized line endings for text files. The hash shall be recorded in the Run Fingerprint. | The algorithm is PROPOSED. | U: Given two checkouts on Windows and Linux Then equal hashes. |
| IF-EXT-11 | If `spec.code_sha256` is present and differs from the computed hash, the extension shall not be loaded, and a configuration error shall be reported (exit code 3; the numeric code is assigned in Annex B). A rule extension referenced by a Policy that cannot be loaded shall yield `deny` for every decision it would have evaluated and a `doctor` failure. | FR-OPS-06; NFR-SEC-08. The `deny` consequence is PROPOSED (fail-closed). | F: Given a modified extension file Then it is not loaded and decisions requiring it are `deny`. |
| IF-EXT-12 | Extensions run with the privileges of the Plugness process and are not sandboxed. `doctor` shall print this limit and the code hash of each extension. | NFR-SEC-08. | I: Given `doctor` output Then the warning appears. |
| IF-EXT-13 | `plugness ext test <name>` shall check: handshake (resident), a valid request gets a valid response, a malformed request is not crashing it, response time under `spec.timeout`, and exit code behavior. A type-specific suite (9) applies to `backend` extensions. | Test list PROPOSED. | E: Given a conforming and a nonconforming sample extension Then pass and fail respectively. |

---
## 9 Backend Interfaces (BKD)

Purpose. Replaceable interfaces to infrastructure, each with a default implementation. Parent: EI-16, FR-OPS-07, FR-HUB-01, FR-ART-02, FR-LDG-03, FR-KIX-02, FR-CRB-03, FR-OSH-01, FR-ISH-02, FR-ATT-02, NFR-REL-01. Source: Baseline (names, defaults, three provision methods, conformance rule). Milestone M2 (Ledger, Trail, Artifact, Live, Cache), M4 (Queue, Notifier), M5 (Secret, Index, Metrics, Scanner, Classifier).

**Scope of the sources.** The original design text names the 12 interfaces, their defaults and examples of replacements, the three provision methods, and the rule that every interface has a conformance suite and a failing adapter is not loaded. It lists no operations. **Every operation list in 9.3 to 9.14 is therefore PROPOSED.** The rationale for each list is the set of obligations stated in the ACs of the owning component, which the listed operations are the minimum to satisfy.

### 9.1 Common rules

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-BKD-01 | An adapter shall be provided by one of: (1) a Rust trait implementation compiled into the core (built-in implementations); (2) a child process that speaks JSON-RPC 2.0 over standard input and output, one message per line, in any language; (3) an in-process callback registered through the library (`pg.backends.use`). | Baseline | E: Given each method When the conformance suite runs Then it passes through the same test code. |
| IF-BKD-02 | Each interface shall have a default implementation that lets all services work: `LedgerStore` SQLite; `QueueStore` SQLite; `TrailStore` SQLite; `ArtifactStore` local directory; `CacheStore` SQLite; `SecretStore` environment variables and files; `IndexStore` SQLite FTS5 (keyword); `MetricsSink` memory plus OTLP export (off by default); `Notifier` standard output (also file, webhook); `Scanner` built-in secret-value comparison and PII regular expressions; `Classifier` none (rules only); `LiveStore` files. | Baseline | E: Given a project with no `backends` entry When all scenarios run Then they pass with defaults only. |
| IF-BKD-03 | Every operation of every interface that touches stored data shall take `domain` as a required argument. A call without `domain` shall fail with `invalid_params`. A call shall never return data of another Domain. | AC-DOM-5; FR-DOM-04 | P: Given random Domain pairs When data is stored in A and read in B Then it is never visible. |
| IF-BKD-04 | A subprocess or callback adapter shall start with the call `handshake` with params `{"protocol": int, "interface": string, "core": {"name":"plugness","version": string}}` and shall answer `{"protocol": int, "interface": string, "name": string, "version": string, "capabilities": array<string>}`. The backend protocol version is an integer (this release `1`). A different `protocol` or `interface` shall prevent loading. Method names shall be `<Interface>.<operation>`, for example `TrailStore.append`. | Baseline. Handshake and naming PROPOSED. | U: Given an adapter that reports protocol 2 When loaded Then it is refused. |
| IF-BKD-05 | Adapter errors shall be JSON-RPC errors with `data.reason` from: `not_found`, `conflict` (CAS or uniqueness failure), `invalid_argument`, `integrity_error` (checksum or chain failure), `backend_unavailable`, `unsupported`, `timeout`, and the interface-specific reasons named below. | PROPOSED | U: Given an unknown reason Then the core maps it to `backend_unavailable`. |
| IF-BKD-06 | When a backend is unavailable, write operations shall fail, a decision that needs the backend shall be `deny`, and read-only Reader queries shall continue from the local snapshot. | Baseline | F: Given a killed adapter When a decision needs a Trail write Then `deny`; When `reader.query role` runs Then it succeeds. |
| IF-BKD-07 | Each operation shall have a call timeout. Operations on the decision path (`TrailStore.append`, `TrailStore.head`, `LiveStore.read`, `LedgerStore.task.get`) shall time out within `backend.decision_timeout`, default 500 ms (PROPOSED, [PD-C07]), which is smaller than `hooks.timeout` (2 s); all other operations within `backend.call_timeout`, default 5 s (PROPOSED, [PD-C07]). A timeout shall be a failure of that operation. | PROPOSED: decision path must finish inside the hook budget (IF-HOST-06). | F: Given a stalled adapter When a hook call needs it Then `deny` within `hooks.timeout`. |
| IF-BKD-08 | A write operation that takes an idempotency key (`request_id`, `message_id`, `task_id`, `key`, or `id` as named below) shall return the result of the first successful call when called again with the same key and the same content, and `conflict` when called with the same key and different content. | NFR-REL-02; AC-PCN-7 | F: Given a repeated call after a lost response Then one effect. |
| IF-BKD-09 | `plugness backend test <name> [--interface <I>]` shall run the conformance suite of 9.15 and the suite of the named interface against a scratch store, print each test result, and exit with code 0 only if every test passes. The core shall record the adapter code hash, the suite version, and the result in `.plugness/state/backend-tests.json`, and shall load an adapter only if a passing record exists for its current hash. | FR-OPS-07 (S). Record file PROPOSED. | E: Given a failing adapter When the project is opened Then the adapter is not loaded and `doctor` reports it. |

### 9.2 Types used below

`Now` is the RFC 3339 UTC time that the core passes in; an adapter shall not read its own clock for decisions about leases or expiry. `Cursor` is an opaque string. Operation shapes use `name(args) -> result`.

### 9.3 LedgerStore (IF-BKD-10)

Default: SQLite tables `tasks`, `attempts`, `handles`, `leases`. Owner: LDG, DSC, HDL. Fields per NFR-DATA-01 and NFR-DATA-02. State machine and transitions: `docs/design/SRS.md` 3.4.3.

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `task.create` | `domain`, `task` (all NFR-DATA-01 fields; `state` = `queued`) | `task` | `conflict` (id exists with other content) | Idempotent by `task_id`. One transaction. |
| `task.get` | `domain`, `task_id` | `task` | `not_found` | Read. |
| `task.list` | `domain`, `filter` (`state`, `parent_task_id`, `blueprint`, `origin`), `limit`, `cursor` | `tasks`, `cursor` | | Consistent snapshot per page. |
| `task.transition` | `domain`, `task_id`, `from`, `to`, `reason`, `actor`, `expected_epoch`, `now` | `task` | `conflict` (current state is not `from`, or epoch differs), `invalid_transition` (pair not in the table) | Compare-and-set in one transaction. Undefined pairs are always rejected (AC-LDG-6). |
| `task.claim` | `domain`, `task_id`, `lease_owner`, `lease_seconds`, `max_running`, `now` | `task` | `conflict` (not `queued`), `concurrency_limit` | One transaction equivalent to `UPDATE tasks SET state='claimed', lease_owner=?, lease_expires=? WHERE task_id=? AND state='queued'` with affected rows = 1 and running count below `max_running`. |
| `lease.extend` | `domain`, `task_id`, `lease_owner`, `lease_seconds`, `now` | `task` | `conflict` (owner differs or lease expired) | CAS on `lease_owner`. |
| `lease.expire` | `domain`, `now` | `task_ids` | | Each expired `claimed` task returns to `queued` in its own transaction. |
| `attempt.create` | `domain`, `attempt` | `attempt` | `conflict` | Idempotent by `attempt_id`. Increments `attempt_count` in the same transaction. |
| `attempt.update` | `domain`, `attempt_id`, `patch` (`ended`, `outcome`, `artifact_keys`, `fingerprint`) | `attempt` | `not_found`, `conflict` (`outcome` already set) | `outcome` is write-once. |
| `attempt.list` | `domain`, `task_id` | `attempts` | | Read. |
| `handle.get` | `domain`, `handle` | `session_id` or null | | Read. |
| `handle.cas` | `domain`, `handle`, `expected` (SessionId or null), `new` (SessionId or null) | `ok` | `conflict` | Compare-and-set; at most one active session per Handle (AC-HDL-2, AC-HDL-4). |
| `contract.advance` | `domain`, `task_id`, `expected_version`, `brief_ref` | `contract_version` | `conflict` | CAS; version grows by exactly 1. |
| `epoch.bump` | `domain`, `root_task_id` | `epoch` | `not_found` | Atomic increment; never decreases. |

Conformance tests: `BT-LDG-01` create/get round trip; `BT-LDG-02` Domain isolation; `BT-LDG-03` every transition of the table succeeds from the right state and every other (from, to) pair is rejected; `BT-LDG-04` 16 concurrent `task.claim` calls on one task give exactly one winner; `BT-LDG-05` `lease.expire` returns only expired claims to `queued`; `BT-LDG-06` 16 concurrent `handle.cas` give one winner; `BT-LDG-07` `epoch.bump` is strictly increasing under concurrency; `BT-LDG-08` kill during `task.transition` leaves either the old or the new state; `BT-LDG-09` `create` idempotency and conflict; `BT-LDG-10` `outcome` is write-once; `BT-LDG-11` data survives restart; `BT-LDG-12` `contract.advance` CAS.

### 9.4 QueueStore (IF-BKD-11)

Default: SQLite tables `hub_queue`, `hub_dead`. Owner: HUB. Message fields: `message_id`, `from`, `to`, `task_id`, `type`, `payload`, `chain` (AC-HUB-2, AC-HUB-6).

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `enqueue` | `domain`, `message`, `max_length` | `accepted` (bool) | `queue_full` | Idempotent by `message_id`: a duplicate returns the existing entry and adds no copy. Rejects when length is at `max_length` (backpressure, AC-HUB-6). |
| `receive` | `domain`, `to`, `max`, `visibility_seconds`, `now` | `messages` | | A returned message is hidden for `visibility_seconds`, then redelivered if not acknowledged (at-least-once). |
| `ack` | `domain`, `message_id` | `ok` | `not_found` | Removes the message. Idempotent. |
| `nack` | `domain`, `message_id`, `delay_seconds`, `now` | `ok` | `not_found` | Makes the message visible after the delay; increments the delivery count. |
| `dead_letter` | `domain`, `message`, `reason` | `ok` | | Moves or inserts into the dead-letter queue in one transaction (AC-HUB-4). |
| `dead_list` | `domain`, `limit`, `cursor` | `messages`, `cursor` | | Read. |
| `length` | `domain`, `to` (optional) | `int` | | Read. |

Conformance tests: `BT-QUE-01` order per receiver is FIFO by enqueue; `BT-QUE-02` redelivery after visibility expiry; `BT-QUE-03` `ack` removes; `BT-QUE-04` duplicate `enqueue` is idempotent; `BT-QUE-05` `queue_full` at the limit; `BT-QUE-06` dead letter keeps the reason; `BT-QUE-07` Domain isolation; `BT-QUE-08` durability across restart; `BT-QUE-09` two concurrent receivers never hold the same visible message.

### 9.5 TrailStore (IF-BKD-12)

Default: SQLite table `trail`. Owner: TRL. Record fields: `seq`, `domain`, `type`, `time`, `session`, `task`, `attempt`, `actor`, `live_revision`, `payload`, `prev_hash`, `hash`. The core computes `hash`. One chain per Domain.

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `append` | `domain`, `record`, `expected_prev_hash` | `seq`, `hash` | `conflict` (head moved or `seq` is not head+1), `integrity_error` (stored hash not equal to the record's) | One transaction; the record is durable (committed) before return; no partial record is ever visible. |
| `head` | `domain` | `seq`, `hash` (empty chain: `seq` 0 and the genesis hash defined in Annex E) | | Read. |
| `read` | `domain`, `from_seq`, `limit` | `records` | | Ordered by `seq`. |
| `query` | `domain`, `filter` (`type`, `session`, `task`, `attempt`, `from_time`, `to_time`), `limit`, `cursor` | `records`, `cursor` | | Read. |
| `redact` | `domain`, `seq`, `payload_digest`, `redaction_record` | `ok` | `not_found`, `conflict` | One transaction: replace the payload body of record `seq` with its digest, keep the stored `hash`, append the `redaction` record. Chain verification shall still pass. |
| `verify` (capability `verify`) | `domain`, `from_seq`, `to_seq` | `ok`, `first_mismatch_seq` | | Optional server-side check. The core shall be able to verify from `read` alone. |

Conformance tests: `BT-TRL-01` append/read order; `BT-TRL-02` `prev_hash` continuity; `BT-TRL-03` stale `expected_prev_hash` gives `conflict`; `BT-TRL-04` kill during append leaves no partial record and an intact chain; `BT-TRL-05` per-Domain chains are independent; `BT-TRL-06` after `redact` the chain verifies; `BT-TRL-07` 8 concurrent writers produce a gap-free `seq` sequence (with retry on `conflict`); `BT-TRL-08` durability across restart; `BT-TRL-09` `append` returns only after commit (a kill right after return loses nothing).

### 9.6 ArtifactStore (IF-BKD-13)

Default: local directory `.plugness/state/artifacts/` plus table `artifact_index`. Owner: ART. Key `{domain}/{task_id}/{name}`; a new version uses the suffix `@v2` (FR-ART-01, FR-ART-02).

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `put` | `domain`, `key`, `content` (bytes or a reference to a local file), `sha256`, `media_type` | `key`, `sha256`, `size`, `location` | `conflict` (key exists with a different checksum), `integrity_error` (content does not match `sha256`), `invalid_argument` (bad key) | Write to a temporary location, verify the checksum, then commit. Same key and same checksum is idempotent. After commit the object is immutable. |
| `get` | `domain`, `key` | `content`, `sha256`, `size` | `not_found`, `integrity_error` (stored bytes do not match the recorded checksum) | The checksum shall be verified on every read. |
| `stat` | `domain`, `key` | `sha256`, `size`, `media_type`, `created` | `not_found` | Read. |
| `list` | `domain`, `prefix`, `limit`, `cursor` | `keys`, `cursor` | | Read. |
| `delete` | `domain`, `key`, `reason` | `ok` | `not_found`, `referenced` | Only after retention; the core refuses when another task references the key. |

Key validation (the adapter shall enforce): the first segment equals `domain`; no `..`, no absolute path, no empty segment, no Windows reserved names, total path within the platform limit; otherwise `invalid_argument`.

Conformance tests: `BT-ART-01` put/get with checksum; `BT-ART-02` rewrite with other content gives `conflict`; `BT-ART-03` same content is idempotent; `BT-ART-04` altered stored bytes give `integrity_error` on `get`; `BT-ART-05` key validation cases; `BT-ART-06` kill during `put` leaves no visible partial object; `BT-ART-07` Domain isolation; `BT-ART-08` `@v2` is a separate object; `BT-ART-09` `list` by prefix.

### 9.7 CacheStore (IF-BKD-14)

Default: SQLite table `result_cache`. Owner: RCH. Key: SHA-256 of Blueprint hash, normalized input, data version, Plugness version (FR-RCH-01).

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `get` | `domain`, `key`, `now` | `value`, `stored`, `expires` or miss | | Never returns an expired entry. |
| `put` | `domain`, `key`, `value` (JSON, at most 16 MiB, PROPOSED), `ttl_seconds`, `now`, `meta` (`blueprint_hash`) | `ok` | `invalid_argument` | One transaction; a second `put` of the same key replaces the entry. |
| `purge` | `domain`, `filter` (`blueprint_hash`, `older_than`) | `purged` (int) | | One transaction. |
| `stats` | `domain` | `entries`, `bytes` | | Read. |

Conformance tests: `BT-CCH-01` get/put; `BT-CCH-02` TTL expiry; `BT-CCH-03` purge by filter; `BT-CCH-04` Domain isolation; `BT-CCH-05` oversize value rejected; `BT-CCH-06` durability.

### 9.8 SecretStore (IF-BKD-15)

Default: environment variables and files. Owner: CRB. Callable only by the Credential Broker (never by an agent session).

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `get` | `domain`, `name` | `value`, `version` | `not_found` | Read; reads the current value at every call so that key rotation takes effect without restart (AC-CRB-4). |
| `list` | `domain` | `names` (names only) | | Never returns values. |
| `exists` | `domain`, `name` | `bool` | | Read. |

An adapter shall never write a secret value to its log, its standard error, or an error message. The core shall mask values before recording (AC-CRB-5).

Conformance tests: `BT-SEC-01` get returns the current value after the source changed; `BT-SEC-02` `not_found`; `BT-SEC-03` `list` returns no value; `BT-SEC-04` a sentinel secret does not appear in the adapter's output streams or error messages; `BT-SEC-05` Domain scoping; `BT-SEC-06` timeout behavior.

### 9.9 IndexStore (IF-BKD-16)

Default: SQLite FTS5 keyword search. Owner: KIX. Vector and hybrid search connect here (FR-KIX-02).

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `build` | `domain`, `index_version`, `sources` (array of `{file, content_ref, doc_version}`), `params` (chunking) | `documents`, `chunks` | `conflict` (version exists) | A built version is immutable. All-or-nothing: a failed build leaves no partial version. |
| `search` | `domain`, `index_version`, `query`, `k`, `params` | `hits` (`doc_id`, `doc_version`, `chunk_id`, `file`, `line_start`, `line_end`, `score` (integer thousandths), `snippet`) | `not_found` (version) | Deterministic order: score descending, then `doc_id`, then `chunk_id`. |
| `versions` | `domain` | `index_versions` | | Read. |
| `drop` | `domain`, `index_version` | `ok` | `not_found` | Retention only. |

The query is plain keywords; the adapter shall not interpret query-language operators as commands (PROPOSED).

Conformance tests: `BT-IDX-01` build/search; `BT-IDX-02` deterministic ordering with equal scores; `BT-IDX-03` an old version is unchanged by a new build; `BT-IDX-04` line ranges lie inside the source file; `BT-IDX-05` an empty result is not an error; `BT-IDX-06` `k` bound; `BT-IDX-07` Domain isolation; `BT-IDX-08` special characters in the query do not raise an error or change the meaning.

### 9.10 MetricsSink (IF-BKD-17)

Default: memory plus OTLP export, off unless a `Watch` resource enables it (EI-15). Owner: WCH. Metric names and units are fixed per Plugness version (FR-WCH-01); the list is in Annex E.

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `emit` | `domain`, `points` (array of `{name, unit, value, labels: {domain, blueprint, session}, time}`) | `accepted` (int) | `invalid_argument` (unknown name or wrong unit) | Non-blocking; a failure shall not affect decisions. |
| `flush` | `domain` | `ok` | | |
| `recent` (capability `query`) | `domain`, `name`, `window_seconds`, `labels` | `points` | | Read; used by `plugness watch`. |

Conformance tests: `BT-MET-01` emit and flush; `BT-MET-02` labels present; `BT-MET-03` unknown name rejected; `BT-MET-04` slow sink does not block the caller beyond the timeout; `BT-MET-05` no network connection unless export is enabled.

### 9.11 Notifier (IF-BKD-18)

Default: standard output; file and webhook are options (webhook sends data off the machine and is opt-in, NFR-SEC-09). Owner: ATT.

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `notify` | `domain`, `notification` (`id`, `kind` in `approval_request`, `alarm`, `task_event`; `session`; `summary`; `expires`; `ref`) | `delivered` (bool), `detail` | `backend_unavailable` | Idempotent by `id`: a repeated `id` is delivered at most once. |

A delivery failure shall not approve anything: the approval request still times out to `deny` (AC-ATT-2).

Conformance tests: `BT-NTF-01` stdout line contains id, session, summary; `BT-NTF-02` repeated id is delivered once; `BT-NTF-03` failure returns `delivered: false` or an error and never throws past the adapter; `BT-NTF-04` webhook adapter makes no call without configuration; `BT-NTF-05` no secret in `summary`.

### 9.12 Scanner (IF-BKD-19)

Default: built-in comparison with the secret values held by the broker, and PII regular expressions. Owner: OSH. An external scanner's version goes into the Fingerprint (AC-OSH-2).

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `info` | none | `name`, `version`, `kinds` | | Read. |
| `scan` | `domain`, `target` (`kind` in `text`, `diff`, `file_list`; `text` or `content_ref`), `context` (`secret_names`) | `findings` (array of `{rule, location, kind: secret\|pii\|other}`), `truncated` | `timeout`, `backend_unavailable` | Pure: the same input and version give the same findings. A finding shall not contain the matched secret value. |

A scanner error, timeout, or unavailability shall block the delivery (fail-closed; PROPOSED by analogy with AC-ISH-3).

Conformance tests: `BT-SCN-01` finds a planted secret and a planted PII sample; `BT-SCN-02` no finding on clean text; `BT-SCN-03` deterministic; `BT-SCN-04` the finding does not echo the value; `BT-SCN-05` `info.version` is stable between calls; `BT-SCN-06` timeout is reported as `timeout`.

### 9.13 Classifier (IF-BKD-20)

Default: none (rules only). Owner: ISH. The classifier gives a score only; the decision uses a fixed threshold (AC-ISH-3).

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `info` | none | `name`, `version`, `labels` | | Read. |
| `classify` | `domain`, `text`, `labels` | `scores` (object label to integer 0 to 1000) | `timeout`, `backend_unavailable` | Pure: same input and version give the same scores. No floating point. |

An error or timeout shall block the input (AC-ISH-3).

Conformance tests: `BT-CLS-01` scores are integers from 0 to 1000; `BT-CLS-02` deterministic; `BT-CLS-03` unknown label rejected; `BT-CLS-04` error is an error (not a zero score); `BT-CLS-05` timeout reported.

### 9.14 LiveStore (IF-BKD-21)

Default: files under `.plugness/live/` (`domain/<domain>.yaml`, `session/<session-id>.yaml`, `history.jsonl`). Owner: LIV. Write protocol of the Live store is Annex E (RT-DAT).

| Operation | Inputs | Outputs | Errors | Atomicity and idempotency |
| --- | --- | --- | --- | --- |
| `read` | `domain`, `scope` (`domain`, `session`), `id` | `revision`, `values`, `validator` (file size, modification time, and revision) | `integrity_error` (corrupt), `backend_unavailable` | Read; never returns a partially written document. |
| `write` | `domain`, `scope`, `id`, `values`, `expected_revision`, `history_entry` | `revision` | `conflict`, `integrity_error`, `timeout` (lock) | Lock, write temporary file, sync, atomic replace, append history. Visible change is all-or-nothing. A lock wait is bounded. |
| `revision` | `domain`, `scope`, `id` | `revision` | | Read; cheap cache validation. |
| `history_read` | `domain`, `from_revision`, `limit` | `entries` | | Read. |
| `recover` | `domain` | `removed_temp_files`, `repaired_entries` | | On start: delete temporary files; if the current document is ahead of `history`, append the missing entries. |

Revisions increase strictly by 1 per change within a Domain (PROPOSED; Annex E may refine the counter scope). Windows: `write` shall succeed while another process reads, with a bounded retry (G0-12).

Conformance tests: `BT-LIV-01` write/read round trip; `BT-LIV-02` stale `expected_revision` gives `conflict`; `BT-LIV-03` 1000 reads during writes never see a partial document; `BT-LIV-04` kill during write then `recover` gives a consistent state; `BT-LIV-05` history is gap-free and monotone; `BT-LIV-06` a corrupted document gives `integrity_error`; `BT-LIV-07` concurrent writers are serialized; `BT-LIV-08` write succeeds while a reader holds the file open (Windows case, `[UNVERIFIED:G0-12]`).

### 9.15 Conformance suite structure

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-BKD-22 | The suite shall contain, for every adapter, the common tests: `BT-ALL-01` handshake and protocol version; `BT-ALL-02` a call without `domain` is rejected; `BT-ALL-03` an unknown operation gives `-32601`; `BT-ALL-04` the timeout of IF-BKD-07 is enforced by the core when the adapter stalls; `BT-ALL-05` the error shape of IF-BKD-05; `BT-ALL-06` the adapter output contains no sentinel secret; `BT-ALL-07` restart persistence for stateful interfaces. | Baseline | C: Given the built-in default of each interface When the suite runs Then every test passes. |
| IF-BKD-23 | The suite output shall be: `{"interface": string, "adapter": string, "suite_version": string, "passed": bool, "tests": [{"id": string, "result": "pass"\|"fail"\|"skip", "message": string}]}`. A `skip` is allowed only for a test that requires a capability the adapter did not declare. | PROPOSED | U: Given a failing test Then `passed` is `false`. |
| IF-BKD-24 | Each built-in default implementation shall pass the suite for its interface in CI on Linux and Windows. | EI-16 | C: see IF-BKD-02. |

---

## 10 Egress Proxy and Connector Gateway (PRX)

Purpose. Network egress control for agent sessions and the narrow tool surface for internal services. Parent: EI-23, FR-WEB-01, FR-WEB-02, FR-EGR-01 to FR-EGR-06, FR-PCN-01 to FR-PCN-05, FR-CRB-01 to FR-CRB-03. Source: Baseline (AC-WEB, AC-EGR, AC-PCN). Milestone M5.

### 10.1 Egress Proxy

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-PRX-01 | Plugness shall start one local HTTP proxy per session, listening on the loopback address `127.0.0.1` on an ephemeral port, and shall put its address in the session environment. Without a daemon the proxy runs inside the `plugness run` process. | AC-EGR-1; FR-OPS-05. Address binding PROPOSED. | E: Given a session When started Then the proxy accepts connections only from loopback. |
| IF-PRX-02 | The session environment shall contain `HTTP_PROXY`, `HTTPS_PROXY`, `http_proxy`, `https_proxy` set to `http://127.0.0.1:<port>`, and `NO_PROXY`, `no_proxy` set to the empty string. All other variables shall come from the allow list of the Blueprint (AC-CRB-2). | AC-EGR-1 says the proxy address goes in the session environment; the variable names are the common convention and are PROPOSED. | U: Given the session env builder Then the six variables are set and no other proxy variable. |
| IF-PRX-03 | The proxy shall accept (a) HTTP requests with an absolute-form target (`GET http://host:port/path HTTP/1.1`) and (b) `CONNECT host:port` tunnels. It shall forward (a) after checking and shall open a TCP tunnel for (b) after checking. It shall not intercept TLS. | AC-EGR-7; EI-23. | E: Given an HTTPS client When it connects Then the proxy sees only `CONNECT host:port`. |
| IF-PRX-04 | The decision for every request shall use the tuple (scheme or tunnel, host, port): for `CONNECT` the target host and port; for HTTP the host and port of the absolute URI. The port shall be in `Egress.spec.ports` (default `[80, 443]`); an allow-list entry (a `HostPattern`) carries no port. | AC-EGR-7. The default ports are PROPOSED. | U: Given an entry `example.com` and `ports` `[80, 443]` Then `CONNECT example.com:443` is allowed and `CONNECT example.com:22` is denied. |
| IF-PRX-05 | The effective allow list shall be the intersection of the start value and the Live value; the effective response-size limit shall be the minimum of the two. The proxy shall read Live Config on every request (P1). A Live read failure shall deny. | AC-EGR-5; FR-EGR-04. | E: Given a Live tighten during a session When the next request arrives Then it is evaluated against the new list. |
| IF-PRX-06 | When the Blueprint has `web: off`, the proxy shall deny every request with reason `web_off`. `web: on` requires an `Egress` reference (PLG-6010). On the change `on` to `off` the effective allow list is empty from the next request. | AC-WEB-1, AC-WEB-3, AC-WEB-4. | E: Given `web: off` When any request arrives Then 403 `web_off`. |
| IF-PRX-07 | The proxy shall block by default requests whose destination address is private, loopback, link-local, or unspecified: IPv4 `0.0.0.0/8`, `10.0.0.0/8`, `100.64.0.0/10`, `127.0.0.0/8`, `169.254.0.0/16`, `172.16.0.0/12`, `192.168.0.0/16`; IPv6 `::`, `::1`, `fc00::/7`, `fe80::/10`, and IPv4-mapped forms of the IPv4 ranges. The check shall be applied to the resolved addresses after DNS resolution, and the proxy shall connect to the address it checked (no second resolution). A host given as an IP literal shall be allowed only by an explicit allow-list entry. | AC-EGR-6; The range list and "connect to the checked address" are PROPOSED concretizations. | P: Given random hosts that resolve to blocked addresses (including rebinding to a blocked address on the second query) Then all are denied. |
| IF-PRX-08 | The proxy shall return these status codes: `200` for an established `CONNECT` (`Connection Established`); `400` for a malformed request or target; `403` for every policy denial (not in allow list, blocked address, `web_off`, Live unreadable, Trail write failed, any fail-closed condition); `413` when a declared body length exceeds the size limit before forwarding (reason `size_limit`); `502` when the upstream cannot be reached (DNS failure, connect failure); `504` when the upstream times out; `503` when the session has ended. | AC-EGR-4 (403 for not on the list); other codes PROPOSED. | E: Given each case Then the code is as listed. |
| IF-PRX-09 | A denial response shall have `Content-Type: application/json` and the body `{"error":"plugness_egress_denied","plg":"PLG-nnnn","reason":"<reason>"}` with `reason` one of `not_in_allow_list`, `blocked_address`, `web_off`, `size_limit`, `live_unreadable`, `trail_write_failed`, `bad_target`; the response shall also carry the header `X-Plugness-Reason` with the same reason. The body shall contain no secret and no request content. | PROPOSED | U: Given a denial Then the body validates. |
| IF-PRX-10 | The proxy shall enforce the response-size limit: for HTTP by stopping at the limit and closing the connection when the response exceeds it; for a tunnel by closing the tunnel when the total bytes in both directions exceed the limit. It shall use connect timeout `proxy.connect_timeout` (10 s, PROPOSED, [PD-C04]). | AC-EGR-5 (limit field), AC-WEB. | F: Given an upstream that sends beyond the limit Then the connection is closed at the limit. |
| IF-PRX-11 | The proxy shall write a Trail record of type `egress` for every request **before** forwarding it. If the write fails, the request shall be denied (`trail_write_failed`). The record shall hold: `domain`, `session`, `time`, `method` (`CONNECT` or the HTTP method), `scheme`, `host`, `port`, `path_digest` (SHA-256 of path and query for HTTP; absent for `CONNECT`), `resolved_ip`, `decision`, `reason`, `rule` (allow-list entry that matched), `snapshot_id`, `live_revision`; and, after completion, `status`, `bytes_out`, `bytes_in`, `duration_ms` (a second record of type `egress` with `phase: complete`). Query strings and headers shall not be recorded in clear text. | AC-EGR-4; FR-EGR-03; NFR-OTH-03. Field list PROPOSED. | E: Given a request Then two `egress` records exist (decision then completion) and the first precedes the forward. |
| IF-PRX-12 | The proxy shall not follow redirects. A redirect response is passed to the client unchanged; the client's next request is evaluated again. | PROPOSED: every hop must be decided. | E: Given a 302 to a blocked host Then the next request is denied. |
| IF-PRX-13 | `doctor` shall measure the egress level: L0 none; L1 hook URL check (the `PreToolUse` hook denies a URL not on the list); L2 proxy environment variables; L3 network enforcement (container or equivalent). With `--probe` it shall try a direct connection that bypasses the proxy variables and a request to a forbidden host, and report `measured`, `failed`, or `declared_only`. A session whose measured level is below the required level shall not start. | AC-EGR-2, AC-EGR-3; FR-HST-07. | M: Given a host without network isolation Then L3 is `failed` or `declared_only`, and a Blueprint requiring L3 does not start. |
| IF-PRX-14 | HTTP responses to be given to the model shall pass the Input Shield. Because a `CONNECT` tunnel is opaque, the Input Shield for web content shall run on the tool result (the `PostToolUse` path for Claude Code; the connector framework or approval path for Codex), not inside the proxy. | AC-WEB-2; AC-ISH-4. The placement is PROPOSED, see ISS-C-17. | E: Given a web tool result with an injection pattern Then the Shield marks or blocks it. |

### 10.2 Connector gateway and call envelope

A connector is a narrow tool onto one internal service. Declarative types: `sql`, `http`, `command`, `file`; type `mcp` points to an external MCP server (AC-PCN-8). The gateway exposes each connector tool to the host as a tool; the transport used to present the tools (the Plugness MCP server or a gateway endpoint) is adapter input `[UNVERIFIED:G0-11]`. The tool name shall be `<connector>__<tool>` (PROPOSED: the double underscore avoids characters that hosts may reject).

Canonical call envelope (internal and in the Trail):

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `call_id` | string | Y | Unique per call. |
| `domain` | DomainId | Y | |
| `session` | SessionId | Y | |
| `task_id` | TaskId | N | |
| `connector` | string | Y | Name of a `Connector` resource. |
| `tool` | string | Y | Tool name declared in the Connector. |
| `input` | object | Y | Validated against the tool's `input` JSON Schema. |
| `idempotency_key` | string | N | Required for tools that declare `idempotency` (write tools). At most 128 characters. |

Response:

| Field | Type | Req | Constraints |
| --- | --- | --- | --- |
| `call_id` | string | Y | Echo. |
| `ok` | bool | Y | |
| `output` | object\|null | Y | Only the declared `returns` fields. `null` on failure. |
| `truncated` | bool | Y | `true` when the size limit or `max_rows` cut the result. |
| `replayed` | bool | Y | `true` when the result is the stored result of an earlier call with the same key. |
| `error` | object\|null | Y | `{"plg": string\|null, "reason": string, "message": string}`. |

Declared tool fields: `name`, `description`, `input` (JSON Schema), `query` (fixed text with `:name` parameters, for `sql`), `returns` (list of field names), `max_rows`; and for write tools `idempotency` and `status` (a fixed query or request that checks whether the effect exists). Annex B owns the full field schema.

| ID | Requirement | Source or proposal | Verification |
| --- | --- | --- | --- |
| IF-PRX-15 | The gateway shall process a call in this order and stop at the first failure: (1) decision (Domain, Tool Port, Policy; `ask` goes to Human Attach) with the Trail pre-record; (2) validation of `input` against the tool's JSON Schema; (3) rejection of free-SQL and free-URL arguments (IF-PRX-16, IF-PRX-17); (4) for write tools, idempotency-key check and replay lookup, then `write_intent` record; (5) fetch the secret from the Credential Broker for this call; (6) execute the fixed query or template with bound parameters and a timeout; (7) apply the returned-field allow list (effective value: start ∩ Live) and the size limit (effective value: min of start and Live), both read from Live Config for this call; (8) `write_result` record for write tools; (9) pass the result through the Input Shield; (10) record input digest, output digest, and error in the Trail; (11) return the response. | FR-PCN-01, 03, 04, 05; AC-PCN-1 to 8 | E: Given a call Then the Trail shows the records in this order. |
| IF-PRX-16 | Parameters shall be bound into value positions only. For `sql`: the query text is fixed in the resource and parameters are bound by name; a parameter shall never form identifiers, keywords, or fragments of the statement. For `http`: scheme, host, and port are fixed in the resource; parameters fill only path segments or query values after percent-encoding, and a value that would change the target (containing a scheme, `//`, `..`, or control characters) shall be rejected. For `command`: argv elements are fixed; parameters fill whole argv elements without shell interpretation. For `file`: the path template is fixed under an allowed root and the normalized result shall stay inside it. | AC-PCN-2; PLG-6007. Per-type rules PROPOSED. | P: Given random inputs with SQL or URL metacharacters Then the executed statement or target is unchanged in shape. |
| IF-PRX-17 | A tool whose `input` schema has a free-text parameter that is used as SQL text or as a URL shall be rejected at configuration time (`PLG-6007`). At run time the gateway shall reject input that does not validate (`invalid_input`). | FR-IR-08; AC-PCN-2. | U: Given such a Connector Then `PLG-6007`. |
| IF-PRX-18 | A call to a tool that declares `idempotency` shall carry `idempotency_key`; a missing key shall give `idempotency_key_required`. A repeated call with the same (connector, tool, key) shall return the stored response with `replayed: true` and shall not execute again. Stored responses shall be kept in the `CacheStore` under the key `idem/<connector>/<tool>/<key>` for the `retention.ledger` period. A write tool that declares no `idempotency` is allowed but `validate` shall warn and the generated Policy should start it at `ask`. | AC-PCN-7; Storage location PROPOSED, see ISS-C-21. | F: Given a repeated call after a lost response Then one effect and `replayed: true`. |
| IF-PRX-19 | If a write call has a `write_intent` record and no `write_result`, the task shall go to `reconcile`. The gateway shall then call the tool's `status` query if it exists and record `write_result` when the effect exists, or retry with the same key if it does not. With no `status` query, or no answer, the task stays in `reconcile`, an approval request is sent, and on timeout the task becomes `failed(reason=unreconciled)`. | FR-DLG-04 | F: Given a lost response Then the task passes through `reconcile`. |
| IF-PRX-20 | Secret values shall be delivered only to the connector process (or the framework's executor) for the call, shall not appear in the agent session environment, the response, the Trail, logs, or error messages, and shall be fetched from the Broker at every call so that rotation applies to the next call. | FR-CRB-01 to 03; AC-CRB-1 to 5. | E: Given a rotated secret Then the next call uses the new value and the Trail contains no secret text. |
| IF-PRX-21 | The tool list and the input schemas of a connector shall not change during a session. The returned-field allow list and the size limit may only be tightened. The code hash of each connector (the declared definition for declarative types; the file hashes for `mcp` helper code) shall go into the Run Fingerprint. | AC-PCN-4, AC-PCN-5; FR-PCN-05. | U: Given a Live relaxation attempt Then it is rejected. |
| IF-PRX-22 | A connector of type `mcp` shall be proxied by the gateway: the gateway forwards `tools/call` to the external MCP server after steps (1) to (3) and (7) to (10) of IF-PRX-15, and shall verify the external tool's schema against the declared one. How the gateway reaches the external server (stdio, HTTP) is adapter input `[UNVERIFIED:G0-11]`. | AC-PCN-8; G0-11 plan A. | E: Given an external MCP server Then both hosts can call its tool through the gateway and a schema violation is denied. |

---

## 11 Coverage Statement

| Area | Items in the sources | Covered here | Detail |
| --- | --- | --- | --- |
| FEP methods (FR-FEP-03, plus `query` of FR-ONT-12 by ADR-040) | 13 (`handshake`, `detect`, `compile`, `schema`, `fmt`, `migrate`, `init`, `explain`, `packs.list`, `packs.show`, `packs.eject`, `export`, `query`) | 13 / 13 | 2.4.1 to 2.4.11 (IF-FEP-17 to IF-FEP-28 and IF-FEP-34). Each has params, result, error rules, timeout, size limit, and an example. |
| FEP requirements | FR-FEP-01 to 12 | 12 / 12 | IF-FEP-01 to IF-FEP-35 (IF-FEP-17 to 28 and IF-FEP-34 are the method definitions). |
| Operations of the common list (table, 39 operation names, plus `config.diff`, `config.freeze`, `config.convert`, `ir.query` from FR-OPS-01, plus `pack.lock`, `conformance.call`, `conformance.bless`, `note.append` by ADR-040 and ADR-023) | 47 | 47 / 47 | Section 3.4 and 3.5. Further additions: `golden.verify`, `session.result`, `trail.replay`, `ext.test`, `pack.list`, `events.subscribe`, `events.unsubscribe`, `ipc.hello`, `ipc.cancel`. |
| IPC concerns (transport, framing, version, token, roles, events) | 6 | 6 / 6 | IF-IPC-01 to IF-IPC-27. |
| CLI commands named in the task (validate, plan, apply, drift, explain, read, run, hook, mcp, live, control, approve, deny, ledger, task, hub, knowledge, trail, doctor, cache, watch, serve, backend test, pack, schema, fmt, migrate, init, freeze, golden verify, diff, convert, shell-env) | 33 | 33 / 33 | IF-CLI-13 to IF-CLI-44 (32 blocks; `approve` and `deny` share one). Added: `ext test`, `trail replay`, `pack list`, `pack lock`, and the block `conformance` (IF-CLI-47). |
| Exit codes | 9 (0 to 7, 10) | 9 / 9 | 4.2. |
| MCP tools | 13 | 13 / 13 | 5.2.1 to 5.2.10 with input and output schemas; 5.2.11 and 5.2.12; `plugness_note_append` in IF-MCP-28 (ADR-023). |
| Delegation rules | 7 bullets | 7 / 7 | IF-MCP-17 to IF-MCP-27 (plus epoch). |
| Library operations and API rules (8 rules plus events, extension registration) | 9 | 9 / 9 | IF-LIB-01 to IF-LIB-14 (IF-LIB-14 is test support). |
| Claude Code host events (table) | 6 | 6 / 6 | IF-HOST-12 to IF-HOST-17. |
| Codex host messages (table) | 6 | 6 / 6 | IF-HOST-18 to IF-HOST-23. |
| Fail-closed rules (bullets) | 5 | 5 / 5 | IF-HOST-03, 06, 07, 08 and the table. |
| Generated files (table, 5 rows) | 5 | 5 / 5 | 7.5.1. Plus launcher shim files and `applied.json`. |
| `apply` rules (5 rules) | 5 | 5 / 5 | IF-HOST-46 to IF-HOST-48, IF-HOST-53, IF-HOST-54, IF-HOST-55. |
| Codex App Server concepts (topics: roles, flow, transport, message kinds, minimal example, events, approvals, model list, interrupt/resume/reconnect, errors, versions) | 11 | 11 / 11 | IF-HOST-24 to IF-HOST-37. |
| Extension protocol (6 rules; 3 methods) | 10 | 10 / 10 | 8.1 to 8.3. |
| Backend interfaces | 12 | 12 / 12 | 9.3 to 9.14; operation lists PROPOSED; 95 conformance tests named. |
| Egress/connector acceptance criteria (AC-EGR 7, AC-PCN 8, AC-WEB 4, AC-HUB 6, AC-ATT 7, AC-CTL 8) | 40 | 40 / 40 interface-relevant | EGR and WEB: IF-PRX-01 to 14. PCN: IF-PRX-15 to 22. HUB: IF-MCP-15, IF-BKD-11. ATT: IF-LIB-04, IF-BKD-18, IF-CLI-32. CTL: IF-CLI-31, IF-HOST-23, IF-HOST-32. |
| Interface requirement IDs | | 265 | FEP 35, IPC 27, CLI 47, MCP 28, LIB 14, HOST 55, EXT 13, BKD 24, PRX 22. |

---

## 12 Issues Found

IDs `ISS-C-nn`. Types: C = conflict between sources or with a parent, U = unknown (no source), T = provisional-default number (PD), V = UNVERIFIED host fact.

Disposition (2026-11-05, ADR-044): every issue below is closed. The resolution stated in its row is adopted, and the text of this annex already reflects it. Numeric `[PD-C*]` tags are provisional defaults (ADR-028). Items tagged `[UNVERIFIED:G0-nn]` are gates (ADR-045).

| ID | Type | Issue | Where | Resolution (adopted) |
| --- | --- | --- | --- | --- |
| ISS-C-01 | T | Numeric limits are not in the sources: `[PD-C01]` frontend timeouts and size limits (30 s, 10 s, 64 MiB); `[PD-C02]` IPC line limit, hello timeout, event buffer; `[PD-C03]` hook input limit; `[PD-C04]` proxy connect timeout; `[PD-C05]` MCP field length limits; `[PD-C06]` PLG numbers for the hook denial reasons; `[PD-C07]` backend call timeouts; `[PD-C08]` interactive front end of the launcher shim (ISS-C-18). | 1.7, 2.1, 3.1, 5.2, 7.1, 9.1, 10.1 | The stated values are the provisional defaults. They are configurable and are reviewed after the measurements of the verification annex. Annex B assigns the PLG numbers. Decision: ADR-028. |
| ISS-C-02 | C | The managed block markers differ: `docs/design/SRS.md` FR-OPS-08 gives `<!-- plugness:begin -->`, while the original design text gives a begin marker with a `snapshot=` attribute. | IF-HOST-49 | The markers are exactly `<!-- plugness:begin -->` and `<!-- plugness:end -->`. The snapshot ID is carried on one text line inside the block (IF-HOST-50). Decision: ADR-038. Decision: ADR-068. |
| ISS-C-03 | U | The `agent` role of the daemon is identified only by the session ID in `ipc.hello`. An agent with shell access that reaches the socket could claim another session (for example the Main Agent's) and call `task.accept`. The sources require a token only for `operator`. | IF-IPC-11 | A per-session capability token is issued at session start, stored in the Session Volume (readable by the host process only), and required in `ipc.hello` for role `agent`. At L3 the socket is not in the container. Decision: ADR-026. |
| ISS-C-04 | U | The original design text manages "hook and permission entries" in `.claude/settings.json` but identifies only entries whose command starts with `plugness hook`. Permission entries have no marker. | 7.5.1 | The entries written are recorded in `applied.json` and exactly those are managed. The settings schema is gate G0-01. Decision: ADR-044. |
| ISS-C-05 | C | FR-TPT-01 requires `Blueprint.tools` to be an explicit array. The Plugness MCP tools must also be in the Tool Port for the Tool Port comparison (FR-TPT-02) to pass. The sources do not say who adds them. | IF-MCP-04 | The build adds the granted Plugness tool names to the effective tool list, and `plan` shows them (`plugness_tools`). The Blueprint author does not list them. Decision: ADR-023. |
| ISS-C-06 | U | Which hook events are "security events" (fail-closed) and which are "observation" (`observe_fail_open`) is only partly stated: `PreToolUse` and the Trail part of `PostToolUse` only. | IF-HOST-07 | Session start, `UserPromptSubmit`, `Stop`, and compaction are security events. Decision: ADR-044. |
| ISS-C-07 | U | The `selector` of `compile` (Domain, Blueprint) is not defined: does it restrict the resources in the IR? A restricted IR would give a different snapshot ID from an unrestricted one, which conflicts with FR-IR-05 if snapshots are meant to be project-wide. | 2.4.3 | `selector` is a filter for diagnostics and `--set` scope only; the IR contains all resources. Decision: ADR-044. |
| ISS-C-08 | C | Exit codes: the original design text maps 3 to `PLG-1xxx`–`6xxx` and 4 to `7xxx`; `PLG-8xxx` (pinning, setup, `PLG-8101`) and `PLG-9xxx` have no code. `trail verify` failure and `golden verify` difference have no assigned code. | 4.2 | `PLG-8xxx` maps to 3 for configuration commands; `PLG-9xxx` appear in decisions, not in exit codes; `trail verify` failure maps to 1; `golden verify` difference maps to 10. Decision: ADR-039. |
| ISS-C-09 | C | The original design text finds the root by `plugness.yaml` only; ontology projects use `plugness.onto.ttl` (FR-ONT-01). | IF-CLI-02 | Either entry file is accepted. Decision: ADR-044. |
| ISS-C-10 | U | G0-10 plan B (subprocess binding) says "JSON-RPC" without naming the protocol or the process. | IF-LIB-13 | The IPC protocol of Section 3 is used against a private endpoint. Decision: ADR-044. |
| ISS-C-11 | C | The sources spell the Claude Code host identifier in two ways (a hyphenated long form for the apply option and `claude` for the hook argument); `plugness hook` for Codex is not defined (Codex headless has no pre-call path). | Section 7 | The host identifiers are `claude` and `codex` everywhere. `plugness hook` accepts `claude` only; `plugness hook codex` is not defined in this release. Decision: ADR-038. |
| ISS-C-12 | U | The original design text says "lifting a steering block is also a Control command" but gives no command or option. | 3.5.4 | The Control command `resume` takes the option `clear_steer` (CLI `--clear-steer <id>`). No command is added, so the list of AC-CTL-1 is unchanged. Decision: ADR-044. |
| ISS-C-13 | U | The extension `type` values: the sources say "rule, connector, check, scanner/classifier, backend" (five kinds) and show only `type: rule`. | 8.1 | `scanner` and `classifier` are separate values. Decision: ADR-044. |
| ISS-C-14 | U | `FR-OPS-06` says a hash different from the declared one prevents loading, but the original design text shows no hash field in `extension.yaml`. "Declared order" has no defined source. The hash covers the extension directory but not the interpreter named in `run`. | 8.1, 8.3 | The optional field `spec.code_sha256` is added (name fixed by Annex B RS-EXTENSION-08); the order is the referencing list; interpreter and dependencies are outside the hash (NFR-SEC-08 already says no sandbox). Decision: ADR-044. Decision: ADR-067. |
| ISS-C-15 | C | The original design text lists CLI forms of `task delegate`, `collect`, `accept`, `changes`, `cancel` with caller "Main Agent" while the same text says operations called by agents are MCP-only, and `task accept` is on the deny list for agent shells. | IF-CLI-34, IF-CLI-46 | The CLI forms are for operators and scripts; agents use MCP. Decision: ADR-044. |
| ISS-C-16 | U | Atomicity between the Ledger transition and its `state_transition` Trail record is not defined when Ledger and Trail are different adapters. NFR-REL-01 requires consistency after a kill. | 9.3, 9.5 | Each Ledger transition carries a `trail_seq` field filled after the Trail append; startup compares them. If both are in SQLite, one transaction suffices. The procedure is in Annex E (RT-LDG). Decision: ADR-044. |
| ISS-C-17 | V | AC-WEB-2 says all responses pass the Input Shield. A `CONNECT` tunnel is opaque to the proxy, so the shield cannot run in the proxy for HTTPS. | IF-PRX-14 | The shield runs on the tool result. It depends on G0-02 (marking results) and the host tool-result path, which are gates. Decision: ADR-045. |
| ISS-C-18 | U | The launcher shim for Codex starts the App Server client. How the user interacts (prompt, display, approvals) is not specified, because Codex's own interface is not the App Server. | 7.4 | A line-mode relay is the minimal front end; `[PD-C08]` is the provisional design at M3 after G0-06. Decision: ADR-028. |
| ISS-C-19 | U | `FR-ONT-12` requires a read-only SPARQL `query` in the ontology frontend; the frontend protocol has no such method. | Section 2 | The optional frontend method `query` is added (2.4.11, IF-FEP-34, IF-FEP-35), with the capability flag `query`; `ir.query` forwards to it. Decision: ADR-040. |
| ISS-C-20 | V | Host facts that block final interface details: hook payload and output formats, exit codes, and timeouts (G0-01); session-start and compaction events (G0-02); usage fields (G0-03); sub-agent definition files (G0-04); Codex approval policy and file-change approval message names (G0-05); Codex project config, config directory variable, session file locations, server start command (G0-06); direct tool execution for probes (G0-08); MCP gateway transports (G0-11); Windows replace-while-reading (G0-12); hook latency (G0-13). | Sections 7, 5, 9, 10 | These are gates, tagged where used. Section 7 tables are the adapter work list. Decision: ADR-045. |
| ISS-C-21 | U | Idempotent replay of connector results needs a durable store. The sources name none. | IF-PRX-18 | `CacheStore` is used under a reserved key prefix; entries are kept for the `retention.ledger` period and are not evicted earlier. No `LedgerStore` table is added. Decision: ADR-044. |
| ISS-C-22 | U | Annex B must assign `PLG-nnnn` to the symbolic reasons introduced here: `frontend_hash_mismatch`, `fep_version_mismatch`, `frontend_timeout`, `frontend_output_too_large`, `frontend_ambiguous`, `frontend_none`, `fep_protocol_violation`, `ipc_*`, the hook reasons of 7.1, `PLG-9001` text, and the proxy reasons of IF-PRX-09. | throughout | The Annex B error catalog assigns the numbers. Decision: ADR-044. |
| ISS-C-23 | V | L2 relies on proxy environment variables. A process can unset them or open sockets directly; only the probe shows whether that is blocked. The variable names are the common convention, not from the sources. | IF-PRX-02, IF-PRX-13 | The variable names are kept as written; the probe is the evidence, and L3 gives a hard guarantee. The probe result is a gate. Decision: ADR-045. |
| ISS-C-24 | U | `epoch` is required on every mutating Main Agent call but absent from the tool inputs of the original design text. | IF-MCP-02 | The MCP server injects the epoch from session context. FR-DLG-05 is priority S. Decision: ADR-044. |
| ISS-C-25 | C | The `hub.send` / `plugness_hub_send` input in the original design text allows any `type`, but the types `assign`, `amend`, `submit`, `cancel` change task state and are reserved to Plugness code (FR-LDG-02: an agent only calls report-done). | IF-MCP-15 | Agents may send `question` and `progress` only. Decision: ADR-044. |
| ISS-C-26 | U | Windows named pipe naming and the `PLUGNESS_HOME` default are not specified. | IF-IPC-02 | The names in IF-IPC-02 are adopted; the Windows behavior is checked at gate G0-12. Decision: ADR-044. |
| ISS-C-27 | U | Frontend execution environment allow list and the `ir_path` option for `--frontend ir` are not specified. | IF-FEP-03, IF-CLI-14 | The allow list of IF-FEP-03 and the option `--ir <file>` are adopted. Decision: ADR-044. |

*End of Annex C.*
