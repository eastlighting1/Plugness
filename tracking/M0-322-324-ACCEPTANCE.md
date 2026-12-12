# WBS 3.2.2–3.2.4 requirement acceptance audit

2026-12-01. Scope: 87 IR/value-type requirements, 41 CHK requirements, 118 parameter requirements (246 total). This document does not replace the normative tables, certify these packages, or infer acceptance from source ID matches.

## Executed work and evidence limits

New `plugness/crates/plugness-ir/tests/m0_engine_acceptance.rs` has three tests, all executed successfully on Windows with Rust 1.94.1:

- `ir32_ir35_snapshot_identity_separates_transport_from_every_changed_spec`: transport/provenance, set order and equivalent duration do not alter the snapshot ID; four independent spec mutations do; mismatched digest and noncanonical stored bytes are rejected. This is a finite mutation set, not proof for every field.
- `ir21_sidecar_stamp_safe_integer_edges_and_tampering_are_checked`: missing stamp, safe-integer endpoints, out-of-range timestamps/sizes, negative size and string timestamp rejection through sidecar restoration.
- `rs_param_defaults_preserve_explicit_overrides_and_do_not_invent_example_limits`: ten default/explicit-override/idempotence cases across seven kinds; Budget example amounts are not filled as defaults.

Subsequent implementation closed two concrete local gaps and added three more tests (six total now):

- `fingerprint.rs` implements the exact 21-field Annex B 4.7 projection and prefixed canonical SHA-256. Every field is checked for exact name/value, individual omission, and individual mutation. Independent Node crypto golden evidence verifies a fixed fingerprint. Input is explicitly a pure projection of caller observations, not a session receipt or upstream ID/revision semantic validator.
- IR-56 two-level Brief commitment is implemented with an independent Node crypto golden. Name/template/value changes alter the hash. Fractional/unsafe integers, NUL keys/values and excessive depth reject through the canonical boundary. Actual step-1 values and step-4 scheduling remain the driver's obligation.
- IR-39 now has a normalized snapshot/index test with the exact expected transitive Extension+Policy closure, selected Class and requires mutations, and unreferenced Cache/Class and resource-order exclusions.
- `explain_catalog.rs` closes the 109 missing IR-52 entries. Existing 91 curated entries remain; the 109 explicit supplements use the normative catalog condition as cause with individually written fixes/examples. All 200 known codes have explanations; unknown codes do not acquire a generic fallback. A new unit test checks complete catalog equality, uniqueness and nonempty cause/fix/example. A Node set comparison found 200 unique codes, zero missing, zero duplicate.

Root executed the first five engine tests with Rust 1.85 successfully (`tracking/m0-engine-latest.log`) before the final mutation/rejection expansion and sixth test. Root subsequently reported the exact Rust 1.85 late acceptance run: engine **6 passed**, resource **6 passed**, limits **2 passed**. The full checker including the final explanation/native-process sources passed **991 tests, 16 ignored**, and strict all-target Clippy passed. This supersedes the earlier interrupted broad run for these final frozen sources. Ignored tests remain unexecuted; subsequent publisher changes require root's separate final rerun.

`node Implement/tools/parameters.mjs --check` passed: 117 parameter records plus the separate RS-PARAM-115 ownership requirement. This proves generated registry/default artifact drift consistency, not execution of every parameter at runtime.

The subsequent broader `cargo test --manifest-path Implement/plugness/Cargo.toml --offline --locked -p plugness-ir -p plugness-types` did **not** pass: parallel linking reported LNK1318 and disk-full `os error 112`. No passing total is claimed for that run. The following shell command's success must not hide the Cargo failure. Later read-only shell calls failed with `MXC launcher: native MXC is unavailable on this Windows build`. Root was notified; no caches were deleted by this agent. Existing test names below identify inspected evidence locations, not successful execution of those tests in this audit.

A concrete RS-PARAM-115 issue was found in `schema/resources.rs`: Knowledge cross-field checks duplicated `40` and `5` in `unwrap_or` instead of using the existing generated constants. The schema-owning agent reports the fix complete; this agent does not certify its execution here. After root recovered disk space, read-only shell access resumed and the new test was formatted with `rustfmt --edition 2024`. Root owns serialized final test execution.

## How to read the per-row register

Paths in the tables use `ir/` = `plugness/crates/plugness-ir/src/`, `types/` = `plugness/crates/plugness-types/src/`, and `core/` = `plugness/crates/plugness-core/src/`. `E` means an executed condition with the stated scope. `S` means implementation/evidence location was inspected, with full row acceptance still unverified. `R` means catalog metadata/drift verified only. `D` means the inspected remaining condition requires the named downstream production integration. No status means entire WBS completion, and no row is left unreviewed merely because its implementation is absent.

The normative content for all 246 IDs was read, including IR-01–05 and IR-16 after shell access recovered. Their document/origin validation branches were then inspected. The baseline locations for IR-03 also include repeated cross-reference rows from the frontend annex: those are not additional requirements or independent definition evidence. No literal ID occurrence was promoted to acceptance.

## 3.2.2 — IR and value types (87)

| ID | Status / evidence | Remaining acceptance scope |
| --- | --- | --- |
| IR-01 | S; document schema_errors version check | Exact unsupported-version PLG-3001 across ingress |
| IR-02 | S; document exact_keys/name/version/hash checks | Direct-IR binarySha256 must reflect actual file; real frontend metadata |
| IR-03 | S; document input path/hash/count/UTF-16 sort checks | Actual opened-file inventory and pack content hash evidence |
| IR-04 | S; document resources identity/count/Project checks | All resource-count boundaries and canonical ordering |
| IR-05 | S; document exact resource envelope and origin requirement | Every resource-specific spec and non-IR leaf provenance |
| IR-06 | S; ir/document.rs schema_errors | Unsupported version exact diagnostic test re-execution |
| IR-07 | S; ir/document.rs schema_errors | All top-level unknown-key diagnostics |
| IR-08 | S; ir/document.rs | Nested null corpus and all ingress paths |
| IR-09 | S; ir/canonical.rs numeric_boundaries_and_lexical_forms; document visitor | Fraction/exponent rejection at every ingress, safe integer edges |
| IR-10 | S; ir/validation.rs schema stage | Complete multi-resource expected diagnostic corpus; real frontends |
| IR-11 | S; ir/snapshot.rs verify_bytes | Document zero/two Project and exact PLG-3113 evidence |
| IR-12 | S; document limits and canonical depth guard | All byte/resource/depth boundaries and pipeline behavior |
| IR-13 | S; M0-31-AUDIT.md | Source audit is not transitive dependency/expanded macro proof |
| IR-14 | S; ir/validation.rs inspect_with_extractors | Stages 3/5/6 implemented; capability/pinning full production sequencing |
| IR-15 | S; ir/document.rs normalize_direct_ir | Production --frontend ir path and unreadable-file CLI behavior |
| IR-16 | S; origin record layer/source/derivation validation | Actual ontology inferred provenance, all layer-specific source forms |
| IR-17 | S; ir/key_path.rs / schema origin path normalization | Full escaping/list/set canonical-selector matrix |
| IR-18 | S; ir/snapshot.rs sidecar origin coverage | All schema branches and nearest-ancestor cases |
| IR-19 | S; document normalization default origin | Every default's origin and explicit/default distinction |
| IR-20 | S; core/snapshot_store.rs artifact persistence | Actual stage-8 invocation and error/fault coverage |
| IR-21 | E; ir21_sidecar_stamp_safe_integer_edges_and_tampering_are_checked | All frontend/input/origin fields; filesystem publication |
| IR-22 | S; snapshot sidecar separated from ID; snapshot_store replacement tests | Kill-during-write and old/new atomicity on both OSes |
| IR-23 | S; canonical.rs; prior m0_conformance golden | Broad RFC8785 integer/string corpus, all hash call sites |
| IR-24 | S; m0_conformance nested surrogate/NUL test | All callers' diagnostics and nested-key/value corpus |
| IR-25 | S; canonical.rs safe integer filter | All hash producers and lexical ingress forms |
| IR-26 | E; snapshot order/set-equivalence assertion | Every map/set-bearing hash input and all set sort keys |
| IR-27 | S; document/schema normalization | Complete stage-order and N1/N3/N4/N5/N2 composition evidence |
| IR-28 | E; explicit override normalization idempotence | Every resource/branch, property corpus |
| IR-29 | S; m0_conformance required-set/free-text assertion | All instructions/template/description/reason paths |
| IR-30 | E; reversed-resource snapshot identity | Complete canonical resource ordering table |
| IR-31 | E; 60s/1m equivalent duration | Duplicate detection after N3–N5 for every scalar/object set |
| IR-32 | E; hash of stored resources equals ID digest | Published cross-platform snapshot-ID vectors |
| IR-33 | E; transport/origin/order equivalence | Real frontend equivalence, OS/project path and all excluded fields |
| IR-34 | E; four spec mutations change ID | Every normalized field and every filled default |
| IR-35 | E; verify_bytes roundtrip, wrong digest, pretty bytes | Filename/runtime PLG-9002 path and corruption/fault matrix |
| IR-36 | S; snapshot_store persistence locations | Active-reference single atomic replacement and failure retention |
| IR-37 | E/D; frontend_process::reproduction_uses_independent_processes_and_rejects_changed_resources (frontend agent executed) | Two independent fake processes and PLG-8101 covered; actual YAML/ontology compiler integration remains |
| IR-38 | S; ir/freshness.rs caller observations | Hook no-hash guarantee and actual filesystem stale denial |
| IR-39 | E; ir39_blueprint_hash_exact_closure_selected_class_requires_and_exclusions; existing index transitive test | Exact projected closure/Class/requires and exclusion cases passed; production observed snapshot binding separate |
| IR-40 | E; fingerprint.rs and independent golden; 21-field omission/mutation expansion | Pure projection implemented and tested; authentic runtime observations belong to start driver |
| IR-41 | E; closed typed fingerprint Input and exact 21-field test | No dynamic top-level clock/process/session fields; actual driver must use this projection |
| IR-42 | S; validation limit stage | Every bound, no mutation, expected PLG-5101 |
| IR-43 | S; limits consume normalized IR | Actual frontend append/prepend resolution integration |
| IR-44 | S; limits::check(document) called before semantics | Unreferenced resource coverage corpus |
| IR-45 | S; diagnostic.rs limit diagnostics | Exact offending value/limit paths and both origins for all forms |
| IR-46 | S; validation returns limit error vector | Independent multi-resource/multi-bound exhaustive expectations |
| IR-47 | S; limits stage | Missing Blueprint budget bound PLG-5102 matrix |
| IR-48 | S; semantic blueprint_fence_errors and shadowed_rules | All contradictory rules and frontend/core diagnostics |
| IR-49 | S; diagnostic.rs family adapters | Full diagnostic shape, origin provenance and text formatter |
| IR-50 | S; semantic secret_findings and secret_scan redaction | Adversarial secret-bearing diagnostics from every family |
| IR-51 | D; common generated error catalog inspected | Both real frontends must execute shared expected diagnostics after compiler prerequisites |
| IR-52 | E; explain.rs + explain_catalog.rs; every_registered_code_has_explicit_cause_fix_and_example_without_duplicates | All 200 entries present and test passed; frontend-owned CLI explanations retain frontend-protocol routing |
| IR-53 | S; validation ordered error outcomes | All stages, warnings-only continuation, production boundary |
| IR-54 | D; decision engine returns reasons; runtime catalog mappings inspected | Actual host-visible denial formatting must be wired at host/decision boundary; pure formatter alone cannot certify that boundary |
| IR-55 | S/D; types/errors generated catalog and catalog_is_sorted_unique_and_unknown_codes_do_not_resolve inspected | Present catalog is shared/stable under drift checks; future release compatibility review must reject meaning reuse |
| IR-56 | E/D; fingerprint::brief_hash golden and malformed canonical-profile rejection tests | Pure commitment implemented and tested; resolved base_commit/accepted values and actual step-4 scheduling need start driver |
| IR-57 | S; schema engine list uniqueness | Every unique list key and exact later-element path |
| IR-58 | S; schema set normalization | Scalar/object normalized duplicate PLG-3110 exact selectors |
| IR-59 | S; Blueprint schema conditions | Self-delegation exact PLG-3107 constraint/path |
| IR-60 | S; scalar Glob grammar | All forbidden chars, balanced/unbalanced cases and diagnostic set |
| IR-61 | S; resource conditional checks | Every present-forbidden/absent-required branch and path |
| IR-62 | S; resource relational conditions | All field relations and exact PLG-3115 parent path |
| IR-63 | S; schema error families | Missing/type/null/enum distinction throughout field tables |
| RS-TYPE-01 | S; types/lib.rs Name | Entire length/leading hyphen/charset boundary corpus |
| RS-TYPE-02 | S; types/lib.rs DomainId | Same grammar validation and all callers |
| RS-TYPE-03 | S; types/lib.rs Handle | Both component limits, separator count and grammar |
| RS-TYPE-04 | S; scalar ToolName + semantic wildcard stage | Unicode character count, whitespace/control and wildcard staging |
| RS-TYPE-05 | S; scalar RuleId | Grammar and 1/64 length boundaries |
| RS-TYPE-06 | E; duration equivalence in snapshot | Every unit, 1ms/3650d boundary and normalization/divisibility |
| RS-TYPE-07 | S; types/quantity.rs | Micro-USD limits, six digits, trailing zeros, arithmetic bounds |
| RS-TYPE-08 | S; scalar SecretRef | Grammar and no secret value disclosure |
| RS-TYPE-09 | S; types ProjectPath | Full Windows reserved names/extension/case/path-length corpus |
| RS-TYPE-10 | S; scalar FileUri | Prefix/path grammar and exclusion of file contents from snapshot |
| RS-TYPE-11 | S; scalar HostPattern | IDNA/lowercase/label and wildcard apex semantics |
| RS-TYPE-12 | S; scalar Glob | Matching grammar and every forbidden escape/bracket form |
| RS-TYPE-13 | S; regex/regex-syntax dependency and scalar rules | Entire allowed dialect, bounds and linear-time evidence |
| RS-TYPE-14 | S; capability Level comparisons | Enumeration order and invalid value corpus |
| RS-TYPE-15 | S; snapshot::verify_bytes Sha256 parser | 64 lowercase hex boundaries |
| RS-TYPE-16 | S; scalar Permille | 0/1000 endpoints and wrong types |
| RS-TYPE-17 | S; scalar TaskType | Initial lower letter, remaining charset, length |
| RS-TYPE-18 | S; scalar MimeType | Exact lowercase MIME grammar |
| RS-TYPE-19 | S; scalar Url | Absolute http(s), userinfo rejection and parser corner cases |
| RS-TYPE-20 | S; m0_conformance nested required-set test | All allowed/forbidden schema keywords, depths and 65536 bytes |
| RS-TYPE-21 | S; canonical arrays preserve order | All list-containing resource schemas |
| RS-TYPE-22 | E; snapshot Cache task-type order | All set fields and duplicate diagnostics |
| RS-TYPE-23 | S; canonical UTF-16 object sorting | All map-backed schema fields |
| RS-TYPE-24 | S; scalar on/off enums | Boolean rejection plus actual YAML1.2 frontend behavior |

## 3.2.3 — semantic/capability/pinning (41)

These locations expose implemented checks, but they do not authorize sessions. `validation::Outcome::Incomplete` and `semantic::PartialReport` expressly keep later gates separate. The existing function/test pairs were inspected as evidence locations; this audit's broader execution failed before a valid overall test result.

| ID | Evidence location | Remaining acceptance scope |
| --- | --- | --- |
| CHK-6001 | S; semantic::blueprint_fence_errors / fence_conflicts_respect_manifest_extensions_and_egress_requirement | Negative/positive and host-extended write classes through production stage |
| CHK-6002 | S; references::additional_wildcard_errors, blueprint_tool_errors | All four declared wildcard locations and exact diagnostics |
| CHK-6003 | S; semantic::shadowed_rules / shadowing_cfg_055_056_matrix_survives_validation_with_warning_diagnostics | Complete condition-coverage table and all evaluation orders |
| CHK-6004 | S; broad_shell_warnings / broad_shell_warning_tracks_positive_position_and_literal_any_tokens | Nested positive/negative conditions, all shell extensions |
| CHK-6005 | S; secret_findings / secret_cfg_058_errors_and_public_diagnostics_are_collected_without_values | Entire secret corpus, exemptions, entropy and no-disclosure matrix |
| CHK-6006 | S; link_cycles / link_sccs_match_reachability_oracle_for_every_three_node_graph | Re-execute independent graph oracle and maximum-resource test |
| CHK-6007 | S; connector_and_ip_errors | Every SQL a–e, HTTP, command and file positive/negative case |
| CHK-6008 | S; requirement_level_errors / blueprint_requirement_levels_cannot_weaken_project_requirements | Every level pair and missing-level semantics |
| CHK-6009 | S; unused_resource_warnings / unused_resources_follow_named_edges_not_reachability | Every named reference family and exempt resource kind |
| CHK-6010 | S; blueprint_fence_errors | Both web-on and net-egress triggers, explicit reference negatives |
| CHK-6011 | S; domain_overlap_errors / domain_roots_overlap_only_on_complete_path_segments | Equal/root/ancestor and disjoint segment cases |
| CHK-6012 | S; blueprint_fence_errors | Built-in/manifest extended shell classes |
| CHK-6013 | S; extractor_warnings / supplied_extractor_table_finishes_static_check_without_assuming_support | Host extractor evidence and pending-to-known transition |
| CHK-6014 | S; execution_warnings / missing_pins_and_write_reconciliation_are_warnings | Each missing declaration independently, read-only negatives |
| CHK-6015 | S; handle_errors / handles_are_unique_and_scoped_to_blueprint_domains | Duplicate and out-of-domain exact diagnostics |
| CHK-6016 | S; budget_model_errors / budget_prices_must_cover_the_selected_class_model_exactly | Every class selection and missing pricing case |
| CHK-6017 | S; brief_variable_errors / brief_declarations_cover_block_variables_but_not_loop_binding | Template syntax and instance declarations across all variable forms |
| CHK-6018 | S; is_ip_literal / egress_ip_literals_get_specific_diagnostic_before_host_grammar | Entire IPv4 numeric/IPv6 zone/bracket/port corpus and staging |
| CHK-6019 | S; lease_errors / lease_ratio_checks_exact_boundary_after_default_filling | Defaults/explicit duration units and 3x boundary |
| CHK-6020 | S; cache_readonly_errors / cache_requires_both_readonly_fence_and_no_write_tools | All read-only conditions and host extended write tools |
| CHK-6021 | S; execution_warnings | Missing code pin warning versus actual digest mismatch failure |
| CHK-6022 | S; singleton_errors / singleton_and_alarm_checks_have_exact_boundaries | Both Operations/Watch multiplicity diagnostics |
| CHK-6023 | S; delegation_errors / delegation_and_adapter_requirements_follow_exact_declarations | Exact subset per delegate target, no target omission |
| CHK-6024 | S; required_backend_errors | Both vector/hybrid modes and declared index extension |
| CHK-6025 | S; required_backend_errors | Classifier present/absent and exact backend declaration |
| CHK-7001 | S; capability::required_levels / requirements_take_maximum_across_project_blueprint_and_egress | Required/Achievable matrix plus actual start refusal |
| CHK-7002 | S; compare_levels / level_comparisons_cover_all_declared_and_measured_levels | Authentic measurement and runtime refusal |
| CHK-7003 | S; compare_levels | Required/Achievable/Measured mismatch warning matrix |
| CHK-7004 | S; host_version_check / version_policy_distinguishes_manifest_warning_project_error_and_unknown | Production manifest/project version inputs |
| CHK-7005 | S; capability::assess | Missing real host manifest error at plan boundary |
| CHK-7006 | S; host_constraint_errors / host_constraints_check_exact_tools_and_inclusive_timeout | Actual hook-timeout manifest and explicit Project override |
| CHK-7007 | S; host_constraint_errors | Builtin versus connector exact tool classification |
| CHK-7008 | S; connector_proposals / codex_proposals_follow_nested_matchers_and_exact_builtin_names | Real Codex manifest, info serialization and proposal semantics |
| CHK-7009 | S; instruction_size_warning / instruction_warning_counts_utf8_bytes_and_strict_threshold | Actual generated block/host limit, G0 evidence |
| CHK-7010 | S; check_control / control_probes_distinguish_enforcement_advice_failure_and_unknown | Real mechanism probes and required-control runtime denial |
| CHK-7011 | S; pure capability assessment functions | Entire production plan command must perform no writes |
| CHK-7012 | S; Assessment diagnostic inventory | Exact normative JSON/text plan structure and command integration |
| CHK-7013 | S; check_control instruction_only exclusion | Every actual control mechanism; instructions cannot grant authority |
| CHK-8001 | S; core/snapshot_store.rs retains artifact integrity | All six ordered pinning steps and fault injection/active reference |
| CHK-8002 | E/D; frontend_process::wrong_locked_hash_prevents_any_child_request (frontend agent executed) | Hash mismatch rejects before child request; real product frontends integration later |
| CHK-8003 | E/D; frontend_process::handshake_identity_versions_and_capabilities_are_bound_to_lock (frontend agent executed) | Five identity/version/protocol/IR/capability mismatch cases; real compiler integration later |

## 3.2.4 — parameter catalog (118)

Every R row below has exact catalog metadata in `types/parameters/generated.rs`, generated from Annex B section 8; generated defaults are in `types/parameters/defaults.rs`. `parameters.mjs --check` verifies those files and separate ownership metadata against the source. This is recorded independently from behavioral acceptance. A record with prose value, example-only value, runtime mechanism, or performance target is **not** an executable default. The following column records the specifically identified remaining behavior, so catalog presence cannot be counted as row completion.

**M0 versus later runtime:** the table's runtime rows record downstream integration obligations, not a demand to implement all M2–M5 features before closing M0 parameter work. The M0 scope here is correct catalog extraction, single-source executable constants, default application, explicit override preservation, and parameter ranges/constraints. Actual connector/network/cache/session/scale/metrics behavior belongs to its corresponding runtime WBS. The schema agent's 3.2.1 field/range matrix is separate evidence for schema consumers. A runtime gap alone does not invalidate a locally verified parameter default; conversely generated metadata alone does not verify that default's consumer or boundary.

| ID | Evidence/status | Remaining behavior or boundary |
| --- | --- | --- |
| RS-PARAM-01 | R; API_VERSION generated | Resource envelope actual frontend validation |
| RS-PARAM-02 | R; IR_VERSION generated | Unsupported version all ingress |
| RS-PARAM-03 | R | Actual frontend handshake integer 1 |
| RS-PARAM-04 | R | Extension handshake/version enforcement |
| RS-PARAM-05 | R | All 14 kinds plus Extension acceptance |
| RS-PARAM-06 | R | Name grammar all boundaries |
| RS-PARAM-07 | R | Handle grammar and both component lengths |
| RS-PARAM-08 | R; canonical SHA-256 inspected | Every hash producer |
| RS-PARAM-09 | R; canonical integer profile inspected | Every hash input canonicalization |
| RS-PARAM-10 | R; snapshot ID and digest test | Every ID/filename conversion |
| RS-PARAM-11 | E; Project hooks timeout default+override | Timeout runtime propagation and range |
| RS-PARAM-12 | R; generated bool | Observe-fail-open actual mode boundaries |
| RS-PARAM-13 | E; approvals timeout default+override | Approval timer actual expiry |
| RS-PARAM-14 | R; generated stdout | Notifier runtime selection |
| RS-PARAM-15 | R | Trail retention execution |
| RS-PARAM-16 | R | Ledger retention execution |
| RS-PARAM-17 | R | Session retention execution |
| RS-PARAM-18 | R | Payload redaction/full/hash_only runtime |
| RS-PARAM-19 | R | Workcell root actual resolution |
| RS-PARAM-20 | R | Auto/worktree/copy runtime selection |
| RS-PARAM-21 | R | Workcell domain/task path safety |
| RS-PARAM-22 | R | Default L1 effective capability gate |
| RS-PARAM-23 | R | Actual enforcement levels/probes |
| RS-PARAM-24 | R | Control allow list authorization |
| RS-PARAM-25 | R | Operator issuer authorization |
| RS-PARAM-26 | R | Starter pack presets; values intentionally not invented |
| RS-PARAM-27 | R | Starter pack L1 integration |
| RS-PARAM-28 | R | Six bundled packs actual payload/frontends |
| RS-PARAM-29 | R | Starter deny rules and subcommand parsing |
| RS-PARAM-30 | R | Standard class contextual availability |
| RS-PARAM-31 | R | Fence default propagation to host mechanisms |
| RS-PARAM-32 | R | Shield-basic pack resolution |
| RS-PARAM-33 | R | Web off actual tool exposure |
| RS-PARAM-34 | E; Blueprint links max_depth default+override | Runtime recursion/depth ceiling |
| RS-PARAM-35 | R | on_unavailable effective assignment handling |
| RS-PARAM-36 | R; ToolClasses defaults inspected | Host manifest extension and G0 evidence |
| RS-PARAM-37 | R; ToolClasses defaults inspected | Write-tool classification and G0 evidence |
| RS-PARAM-38 | R | Same-call threshold runtime |
| RS-PARAM-39 | R | Idle-turn threshold runtime |
| RS-PARAM-40 | R | Check retry count runtime |
| RS-PARAM-41 | R | Command timeout kill behavior |
| RS-PARAM-42 | R | Exit status result classification |
| RS-PARAM-43 | R | pass/fail/error wire mapping |
| RS-PARAM-44 | R | Brief required variable fill/validation |
| RS-PARAM-45 | R | Template UTF-8 byte boundaries |
| RS-PARAM-46 | R | Instructions UTF-8 byte boundaries |
| RS-PARAM-47 | R | Default deny on no matching rule |
| RS-PARAM-48 | R | Effective strictness aggregation |
| RS-PARAM-49 | R | Depth/nodes/argv/rule limits separately |
| RS-PARAM-50 | R | Allowed regex dialect and repetition limits |
| RS-PARAM-51 | R | Shield on_flag runtime handling |
| RS-PARAM-52 | E; input max_bytes default+override | Real input byte check and 0/max boundaries |
| RS-PARAM-53 | R | MIME allow-set input enforcement |
| RS-PARAM-54 | R | Output path allow-list enforcement |
| RS-PARAM-55 | R | Integer score units across classifiers |
| RS-PARAM-56 | R | Wrapper metadata and embedded-tag escaping |
| RS-PARAM-57 | R | Directive revision/source/ID rendering |
| RS-PARAM-58 | R | Connector timeout runtime |
| RS-PARAM-59 | R | Connector response byte cap |
| RS-PARAM-60 | R | Connector row cap |
| RS-PARAM-61 | R | All five connector implementations |
| RS-PARAM-62 | R | 64-tool boundary |
| RS-PARAM-63 | R | Default ports enforcement |
| RS-PARAM-64 | E; response cap default+override | Actual response stream cap |
| RS-PARAM-65 | E; request cap default+override | Actual request stream cap |
| RS-PARAM-66 | R | DNS rebinding/address-class recheck |
| RS-PARAM-67 | R | Actual HTTP 403 blocked response |
| RS-PARAM-68 | R | No TLS interception transport behavior |
| RS-PARAM-69 | R | Hub queue effective cap |
| RS-PARAM-70 | R | Hub payload effective byte cap |
| RS-PARAM-71 | R | Message member protocol and ID handling |
| RS-PARAM-72 | R | Six message types and state effects |
| RS-PARAM-73 | R | Router precedence and model fallback |
| RS-PARAM-74 | R | No-match human review behavior |
| RS-PARAM-75 | R | Four budget accounting units |
| RS-PARAM-76 | R | Integer micro-USD ceil arithmetic bounds |
| RS-PARAM-77 | R | waiting/budget_exhausted actual transition |
| RS-PARAM-78 | E; Budget normalized waiting_timeout | Runtime waiting timer |
| RS-PARAM-79 | E; example limits not invented | Every optional budget limit remains absent |
| RS-PARAM-80 | E; dispatch max_concurrent default+override | Actual concurrent admission cap |
| RS-PARAM-81 | R | Lease runtime and expiry |
| RS-PARAM-82 | R; semantic lease test location | Heartbeat timing and 3x relation |
| RS-PARAM-83 | R | Scale max runtime |
| RS-PARAM-84 | R | Scale k runtime |
| RS-PARAM-85 | R | Scale polling interval runtime |
| RS-PARAM-86 | R | Idle timeout runtime |
| RS-PARAM-87 | R | Retry count runtime |
| RS-PARAM-88 | R | Base/cap/exponential retry schedule |
| RS-PARAM-89 | E; jitter default+override | Bounded jitter scheduling |
| RS-PARAM-90 | R | Ledger transition legality and all ten states |
| RS-PARAM-91 | R; duplicate fallback issue reported | Chunking runtime; generated constants in all consumers |
| RS-PARAM-92 | R | Search runtime scoring/top_k/snippets |
| RS-PARAM-93 | R | Knowledge file read cap |
| RS-PARAM-94 | E; Cache ttl default+override | Actual cache expiry |
| RS-PARAM-95 | E; Cache max_entries default+override | Actual eviction/cap behavior |
| RS-PARAM-96 | R | Cache input NFC/LF/trim/key hash profile |
| RS-PARAM-97 | R | OTLP disabled means no exporter activity |
| RS-PARAM-98 | R | OTLP interval and alarm window runtime |
| RS-PARAM-99 | R | All metric groups emission |
| RS-PARAM-100 | R | Extension command/resident execution |
| RS-PARAM-101 | R | Required timeout; example must not become default |
| RS-PARAM-102 | R | Resident startup timeout branch/runtime |
| RS-PARAM-103 | R | All backend facade contracts |
| RS-PARAM-104 | R | Actual default backend implementations |
| RS-PARAM-105 | R; capability instruction_size_warning | Combined limits and actual host G0 evidence |
| RS-PARAM-106 | R | Performance targets are not measurements |
| RS-PARAM-107 | R | Byte/resource/depth/input limits at ingress |
| RS-PARAM-108 | R | 240-character ProjectPath boundaries |
| RS-PARAM-109 | R; secret_scan fixed-point implementation location | Entropy corpus/length thresholds |
| RS-PARAM-110 | R; freshness::observe_at inspected | Actual readers enforce retries and total time |
| RS-PARAM-111 | R | Every actual state path and pack-lock ownership |
| RS-PARAM-112 | R | Managed block exact marker parsing |
| RS-PARAM-113 | R | Every reserved-name case/extension |
| RS-PARAM-114 | R | Event types emitted at real transitions |
| RS-PARAM-115 | S; separate ownership metadata; duplicate fallback found | All consumers use shared defaults; real frontends carry no core defaults |
| RS-PARAM-116 | R | Actual step-4 Brief hash ordering and values |
| RS-PARAM-117 | R | Both host identifiers in commands/files/requirements |
| RS-PARAM-118 | R | All five merge annotations and effective merge semantics |

## Remaining execution plan

The frozen expanded tests, full checker and strict Clippy passed as reported above. Further changes, including root's publisher integration, require the final root rerun. S/R rows retain their narrower audit meaning rather than converting a broad passing suite into per-clause proof. Actual frontend/host/session integration remains gated by the corresponding WBS predecessors; it must not be replaced with fake acceptance. The row register intentionally retains the scope boundaries of finite tests rather than asserting mathematical exhaustiveness from a green suite.

Final verification supersedes the interim 991 count: Windows stable and exact
Rust 1.85.0 each passed 999 ordinary workspace tests; Linux Rust 1.85.1 passed
511 tests in the pure/native/frontend/publication slice, including this engine
suite. All 200 explanations, six engine tests and the field/boundary tests
passed. Downstream producer/integration boundaries above are unchanged.
