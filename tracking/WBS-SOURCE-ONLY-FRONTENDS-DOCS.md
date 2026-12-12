# Frontend, parity and documentation source changes

Updated 2026-12-03 following the explicit user direction to finish implementation and defer verification. No build, test, fixture execution, Docker probe or validation command was run after that direction. File reads and source/document edits only.

## Prior execution state

The already-running `parity-full-current-08` process had finished before the stop request was delivered: 109 stored rows (78 primary + 31 variants), 100 passed and 9 failed. That result remains unchanged historical evidence. It does not validate the changes below.

## Default Domain conversion decision and implementation

RS-PROJECT-04 assigns real semantics to an absent default Domain (headless calls deny). YF-MRG-18 derives the sole Domain only when the authoring key is absent. Universal valid-IR conversion must preserve both behaviors. YAML now has an explicit authoring-only `default_domain: null` marker: contributions preserve it through scalar layering, final merge removes it without derivation, and export emits it when IR omits the field. Ordinary omitted authoring keys still derive. Core IR remains non-nullable. This is recorded in Annex D1 and rfcs/M3-parity-contract-questions.md. The YAML editor schema includes the nullable authoring alternative with mutability/apply annotations retained.

Changed implementation: iac-model/src/contribution.rs, iac-merge/src/lib.rs, iac-tools/src/export.rs and schema.rs, schemas/project.schema.json. Added merge and actual FEP export/recompile regression source; neither was executed. This is an implementation decision, not a fabricated accepted review or passing round-trip report.

## Nine historical parity failures addressed in source

- extension-backend: five explicitly unreferenced extension resources require PLG-6009; independent warning oracles identify each resource.
- limits-deny-rules: Policy/try-allow is shadowed by immutable limits and requires PLG-6003.
- Six YAML-to-ontology pack conversion variants: copy matching primary source pack locks and explicit context-dependent pendingRules (including code-worker CHK-6013), preserving the original snapshot oracle.
- shield-input-output: remove a stray ontology shield-basic resource absent from the scenario, and complete both authored fixtures plus the independent expected IR to the documented scenario: flag/block patterns, 262144-byte limit, MIME restriction, classifier integer thresholds 500/800, Extension/clf and Project classifier backend, on_flag ask and output allowed_paths.
- The matrix now checks declared diagnostic resource identities as well as code/severity multisets.

All these edits await one new candidate sweep; earlier failed evidence was not overwritten or relabeled.

## Eleventh FEP network mode

The actual fake frontend and positive-control/isolation tests already exist. `ci/run-parity-network-linux.ps1` now owns a local Docker bridge endpoint, before/after reachable controls, the same child test under `--network none`, exact Cargo-reported Linux executable selection, fresh evidence directory, and container/network cleanup. It uses the existing pinned Rust image and shared target-linux cache. No external account or public endpoint is needed. The unrun mode is `pending_verification`, not an external blocker. Do not concurrently build target-linux while this job runs.

## Documentation and PHI-099 baseline

Product YAML/ontology guides, frontend READMEs, parity notes and ontology detail guide now describe seven presets, implemented query/FEP authoring methods, current bundle output naming, golden IDs, and explicit default-domain absence. Old checkpoint test counts are labeled historical. CLI/reference content is transcribed from current source and catalogue with an explicit source-derived/unverified label; the generator gained --source-only without invoking an executable.

PHI-099 keeps its original zero-hit criterion. Three DNS uses now say host name; four program uses explicitly say host program. No wire/API member is renamed, no false-positive whitelist is added, and no runtime authority changes. CR-M7-001 records the wording implementation; passing terminology verdict and refreshed traceability hashes are deliberately deferred.

## Deferred verification checklist

1. Build the changed YAML packages; run merge explicit-null and native export/recompile regressions; test inherited clear and later explicit DomainId replacement, ordinary omission and invalid core null.
2. Confirm runtime/schema generation equals the stored authoring Project schema and preserves field annotations.
3. Run a fresh 109-row candidate corpus including the nine corrected rows and same SnapshotID assertions.
4. Run the Linux Docker network job and retain both positive controls and isolated child observation.
5. Run terminology, documentation examples, reference generation/CLI agreement, baseline/trace hash checks and link checks. No current-source completion verdict is inferred from the historical logs.

## Additional implementation gaps closed in source (verification deferred)

- Plan C MCP: `context_directive.rs` publishes only a sealed committed WorkingContext injection, serves `plugness://directive` through the authenticated session dispatcher, validates the publication against its bound Trail digest/revision, and audits reads before marking delivery. `McpContext<D>` is an explicit trusted adapter wrapper; default host adapters retain native context delivery. A matching read receipt is required before the next prompt; hook integration uses `require_read`. Re-publication changes the sequence and invalidates old receipts. No host-specific G0 qualification is claimed by this adapter API.
- Reader pilot: `tools/probe-m7-reader-release.mjs` now consumes the production `reader_measure` harness rather than emitting `file_reads:null`. It requires the harness beside the bundle's locked frontends/hosts, records both executable hashes, count/warmup and actual source/artifact content-open deltas. Metadata operations and frontend subprocess reads remain excluded and explicitly labeled. This is a development observation producer; no measurements were run and no release performance claim is made.
- Source-distribution inspection: recursive source roots already include newly added core modules, examples, frontend scenario sources, CI jobs, tools and product documentation. No confirmed omitted new source file was found. Runtime evidence/binaries remain intentionally outside the source distribution.
- Watch exporter inspection: `watch_otlp.rs` already implements the OTLP protobuf gRPC frame, HTTP/2 request headers and response status handling. Collector qualification is a verification task, not a missing transport implementation.

Deferred checks additionally include MCP resource URI rejection, authenticated cross-domain/session rejection, active-attempt binding, stale receipt refusal, read audit/progress crash recovery, native delivery preservation, host-specific Plan C capability qualification, Reader measurement executable agreement and refreshed campaign evidence. None was executed in this source-only stage.

## Native evaluation implementation (source only)

`eval-host-bridge` now installs the compiled `eval_native` factory. Managed runs materialize authored YAML scenario inputs (never expected IR oracles), preserve existing task-fixture bytes, add an evaluation Brief, select requested model/effort through class overrides, and pass through shared native launcher admission and the real `Controlled` driver. `plugness-no-instruction-block` removes only the static `<!-- plugness:begin -->` managed range from host instruction files; WorkingContext task/steering directives remain intact. The same preparation/runtime path is used for strict and ablated runs.

The EV-05 local service uses a declared fixed HTTP POST `/orders/status` with a closed integer-id input schema, replacing the scenario's SQL transport solely for the fixture. It is labeled `fixture_transport` in condition observations and does not claim that SQLite itself ran. EV-06 binds the actual local host, port, and 127.0.0.1/32 permission; the forbidden localhost name is not allowed.

Raw host-default baselines use separate Codex app-server or Claude stream-json process paths with isolated homes and the prepaid loopback API transport. They do not create a Plugness managed session or invoke Policy/Fence/Shield/tool admission. Only actual decoded host model/effort/result messages supply output identity; missing effort or native initialization produces unavailable. Host approval requests are not silently approved. Native protocol events have monotonic sequence numbers and are explicitly distinct from core hash-chained Trail records.

Managed final-file observations are captured after host shutdown and before lifecycle cleanup. The producer uses retained no-reparse directory/file handles with depth, entry-count and byte bounds. It records initial Workcell file hashes and an `observed-workcell` artifact with actual file hashes. This lets the parent compare original task files while treating unchanged harness authoring files as baseline; modified/deleted harness files remain visible changes.

Remaining qualification boundaries are explicit: pinned Codex lacks a complete native+MCP loaded-tool inventory observation, and current Claude init does not provide a confirmed effort observation. Native instruction-loading/RT-INS15 evidence is not inferred from file presence, the model's prose, or an injected marker. The `host_input_files` observation describes preparation only. Actual host/OS qualification and all compilation, protocol tests, paid runs, scoring and performance checks are deferred; no model or verification command was executed in this stage.

## Native sandbox fixture transport wiring

`codex_process::Process` now retains contained children through `Arc<Mutex<ContainedChild>>`. `spawn_with_sandbox` invokes the compiled Sandbox backend before any protocol instruction, with no ordinary-containment fallback. `sandbox_child()` returns the retained child only for this path; consumers must recheck `live_containment()` and process/scope identity for each invocation, so the handle itself is not an authority verdict. Cleanup retains kill/reap ownership even if an observer poisons the lock. AppContainer restoration still occurs in platform `try_wait` before a child is reported reaped.

`NativeFakeDriver::with_sandbox` connects this path to the actual native fixture child. Its live-child handle is available to the production hook guard integration. These edits were not built or executed; sandbox ACL, IPC peer identity, child cleanup and fixture protocol checks remain in the deferred verification stage.
