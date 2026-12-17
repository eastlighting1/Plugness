## Reader aggregate and diagnostic catalog closure

The aggregate runner now executes all 60 Reader vectors using real pinned and
admitted-session materializers and verifies exact ID coverage across five surfaces.
The 21 runtime codes PLG-9001 through PLG-9021 were absent because the catalog
parser skipped Annex B's four-column runtime table. The generator and core explain
supplements now include them; the diagnostic corpus contains 221 codes.

Native hook transport now uses a bounded session-token daemon connection with
pre-send unavailable-endpoint fallback only. A native regression exercises direct
and daemon allow, corrupted token denial with no replay/Trail write, and fallback
after daemon termination. This is a targeted regression, not the full hook24 set.

# Conformance corpus changes

## Decision pipeline: command lists and link depth

`decision/posix-argv-021` to `-023` and `decision/powershell-argv-016` now expect
`allow`: a line joined by `;`, `&&` or `||` is decided per simple command (DR-POL-03),
and every part matches the rule. `decision/delegation-003` and `-004` measure the depth
limit with `plugness_link`, the tool that `links.max_depth` governs.

## snapshot-ID, Live, diagnostic and decision expansion — local implementation drafts

Added 60 independently hashed snapshot-ID vectors, 70 Live vectors, 200 diagnostic
code explanation vectors and all 36 decision combination pairs/triples. Snapshot-ID,
Live and combine passed all five production surfaces locally on Windows. Diagnostic
execution and the remaining decision/hook pipeline categories are still in progress.

Live covers the nine pure merge categories plus real authenticated revision,
bound/immutable rejection, approval request/operator decision/consumption, corrupt
file denial and history reconstruction. Pure merge's looser proposals clamp to the
start boundary; the write service separately rejects relaxation. These distinct
contracts are not conflated. Generic max/bool directions have no corresponding
published writable resource field, so their pure vectors do not prove a fabricated
Live annotation. Each sequence compares its complete array of results exactly.

The raw IR reader previously classified an unpaired UTF-16 JSON escape as ordinary
syntax PLG-3002 before canonical validation. It now preserves the specified
PLG-8001 classification; valid pairs, literal escaped backslashes and malformed
hex syntax have regression coverage.

The decision combine category uses five surfaces: Annex F's format permits the
hook surface only for `hook.decide`, while VT-CNF-15 also requests hook coverage for
the pure `combine` category. Native decision equivalence still needs to connect
the combination invariant to actual hook requests; no extra hook passes are claimed.

## cjson, fingerprint, cmp, ledger 1.0.0 — local implementation drafts

Added 40 canonical JSON cases, 34 fingerprint/Blueprint cases, 50 CMP cases, and 106 Ledger cases. Expected canonical bytes and arithmetic/hash values are authored independently of the production runner. The Ledger cases execute all 100 state pairs through the production backend dispatcher and six lease/check guards through the trusted core transition API, including actual artifact verification. Claim-order cases use the production SQLite dispatcher. Every execution validates raw corpus hashes before calling an operation; it never rewrites expected results.

The canonical JSON, fingerprint and CMP cases passed the Rust, Node, Python sync/async, CLI and daemon surfaces on the local Windows machine. Ledger cases passed their declared Rust and daemon surfaces. These results are local evidence, not Linux or released-version compatibility acceptance.

VT-CNF-19 says 22 sensitivity keys, while the authoritative fingerprint input has 21 keys. The 34 stored cases cover every actual key, the requested order/null/excluded-observation behavior and six Blueprint dependency cases; the additional baseline case is identified as a baseline, not a fabricated 22nd key. This wording discrepancy remains explicit.

## reader 1.0.0 — local implementation draft

Added 60 stored Reader requests with explicit expected results: ten cases for each of six operations. The values are authored from the operation contract and checked against the production implementation, including invalid input, absent/corrupt snapshots, stored warnings, rule conditions, provenance, secret references, paging and admitted attempt projections. Candidate snapshot IDs are stamped from the production canonical projection; expected values are never generated or rewritten by a test run.

The actual Rust, Node, Python sync/async, CLI and daemon paths must agree on the entire returned result. Additional native tests exercise six caller visibility denials with an admitted session's persisted token. Unsupported paging/pending combinations are represented by explicit errors where the operation contract has no such result.

Local execution is not a claim that a human reviewed a pull request or that a tagged release was published. The proposed VT-CNF-10 bless/PR acceptance remains separately identifiable.
