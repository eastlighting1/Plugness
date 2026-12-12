# M5 KnowledgeIndex / Watch implementation evidence

Updated: 2026-12-02. This is implementation and focused-test evidence, not blanket catalogue acceptance or a real-vendor certification.

## Implemented paths

- `knowledge_index.rs`: bounded glob source ingestion, exclusions and oversized-file reporting; lines/paragraphs/headings; atomic FTS5 version publication and audit; monotonic version IDs; immutable session pins; deterministic version-local ranking; active and unbound-pin retention protection.
- `service_knowledge_watch.rs`: strict C API argument validation, aggregate build result, configured top_k/min_score/snippet_max_chars, explicit index pin checking before mutation, retrieval InputShield delivery, distinct backend failure audit instead of empty hits. `session_preflight.rs` binds the selected actual version into the fingerprint. Startup cleanup and concurrent headless pin ownership are implemented by the boundary owner.
- `watch.rs`: fixed 16-metric catalog, bounded process observations and durable buffer, atomic collection checkpoints, exported/unexported retention, stable monotonic sample IDs, committed task/decision/usage observations, Live alarm thresholds, 60-second evaluation cycle, transactional transition and notification outbox. B alarm latency uses nearest-rank window p95 in integer milliseconds; success uses done/(done+failed) within the window, excluding cancellation.
- `watch_runtime.rs`: single active Watch resource, interval-gated isolated daemon export, authenticated Live thresholds, configured Notifier delivery. Query-triggered stdout notifications use stderr so CLI output remains a single JSON response.
- `watch_otlp.rs`: actual HTTP/protobuf transport, gRPC framing, partial-success rejection, bounded subprocess supervision and failure buffering. Runtime header credentials resolve through the actual Project env/file SecretStore and Broker; secret_use audit precedes delivery. Header values travel on stdin, not argv or temporary files.
- Schema 6 preserves schema 5 Trail rows/hashes while admitting alarm events and adding knowledge versions/current/pins, Watch state/checkpoints/outbox, and InputShield turn state. Released migration 5 was not changed.

## Focused validation

`m5-knowledge-watch-targeted.log`: 12 Rust tests passed, including the eight knowledge_watch_suite tests, pinned service retrieval/repin/failure test, two OTLP tests, and CLI argument test. The actual loopback collector fixture uses a file SecretStore credential, checks the received header, asserts safe secret_use audit with no sentinel leakage, and verifies successful export marking. Windows loopback tests require the scoped native-network test permission; sandbox socket denial is not interpreted as a product transport failure.

`m5-schema6-targeted.log`: 10 SQLite tests passed, including schema 5 to 6 existing Trail preservation and alarm append-only behavior. `m5-schema6-resume.log`: seven resume/migration integration tests passed.

The final focused alarm test additionally verifies 20 latency values yield p95 19 ms, and done/failed/cancelled yield success 500 permille. The default backend suites exercise eight BT-IDX and five BT-MET cases plus actual reopen; these case counts are distinct from Rust test counts. Parent owns final full Windows/Linux/MSRV/Clippy and product campaign after source freeze.

`tests/watch_cli.rs` additionally passed an actual executable test with an explicitly synthetic active Watch published through the production snapshot-publication helper. It parses stdout as exactly one JSON envelope, checks firing alarm state, and checks notification delivery on stderr. This does not bypass or certify vendor apply admission: unactivated product fixtures correctly return an alarm array without claiming an active alarm.

## Catalogue audit and remaining judgments

| Catalogue | Concrete M5 evidence | Remaining interpretation or external judgment |
| --- | --- | --- |
| TC-PRM (95) | Knowledge normalized defaults/ranges/source cap; Watch opt-out, interval and default window; focused source and alarm tests | The whole 95-row catalogue is not claimed passed. TC-PRM024's earlier 19+cache Trail vocabulary conflicts with subsequent ADR/A3 alarm additions; schema 6 follows later kinds. |
| TC-BND (102) | Retrieval shared InputShield boundary; immutable version precheck; atomic publication/collection/transition rollback; backend deadline and cap fixtures | Broader scrubber, scanner, PII, classifier and hook cases belong to the boundary owner's evidence. External scanner version negotiation is not invented from user text: built-in scanner_version remains absent per TC-CFG152; actual external code hashes are bound. |
| TC-SPC (104) | Native HTTP collector with actual file credential; no transport on opt-out; failure retains buffer; safe credential audit | Connector/egress cases belong to network evidence. TC-SPC059 actual Codex web-on to web-off sandbox recreation is a vendor/driver judgment; immediate proxy P1 enforcement alone does not certify it. Installed Windows curl lacks HTTP/2, so successful real gRPC collector acceptance remains unproved. |
| TC-OBS (109) | Fixed catalog golden bytes; collection idempotence and rollback; buffer cap/retention; next-cycle threshold; one alarm per transition; durable outbox; actual HTTP export | TC-OBS001/006 and A3 use catalog/series forms differing from closed C metrics/alarms and B alarm aliases. Runtime follows B/C and maps aliases. PD-A3-04 session-label cardinality remains explicitly undecided; no invented acceptance limit. No claim that all 109 rows ran. |
| TC-INF128–149,213 | Actual source strategies, explicit configured pin, stable old-version results after rebuild, shielding, invalid type rejection, backend error audit and durable reopen | A2/older tests mention max_k/snippet_bytes/score_milli/text; authoritative normalized B/C use top_k 1..50, snippet_max_chars and location/snippet/score. Default sqlite FTS5 is implemented; vector/hybrid require an admitted external adapter and fail explicitly when unavailable. |

Abrupt crashes can leave an unbound pin conservatively retained until recovery; normal startup failures are cleaned by the ownership guard. External adapter implementations, real vendor environments, gRPC transport availability, and the cited conflicting/undecided contracts must not be converted into passed rows by test-count arithmetic.
