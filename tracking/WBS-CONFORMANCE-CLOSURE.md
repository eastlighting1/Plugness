# Local conformance closure evidence

The stored corpus contains 701 vectors in ten sets. Counts do not imply full
Annex F acceptance. Current evidence is Windows local execution, not Linux or
release acceptance.

| Set | Stored | Actual evidence |
| --- | ---: | --- |
| cjson | 40 | conformance-cjson/result.json (earlier run) |
| reader | 60 | conformance-reader-aggregate/result.json: exact60, five surfaces, 50 pinned +10 actual admitted session |
| fingerprint | 34 | conformance-fingerprint/result.json |
| cmp | 50 | conformance-cmp/result.json |
| ledger | 106 | conformance-ledger/result.json, declared Rust and daemon surfaces |
| snapshot-id | 60 | conformance-snapshot-id/result.json, five surfaces |
| live | 70 | conformance-live-677/result.json, five surfaces, strict whole-array matching |
| diag | 221 | conformance-diag-221/result.json: all221, five surfaces |
| decision | 36 | conformance-combine/result.json: combine only, remaining186 pipeline categories are not complete |
| hook | 24 | Authored native corpus; execution pending, first/second host attach must not reuse launcher admission |

Reader aggregate entry flags are `--reader-rust` and `--session-tests`. The
runner rejects missing fixture executables and checks exact stored ID coverage.
It preserves per-vector results for each declared surface.

`WBS-conformance-native-hook.log` records an actual CLI/native daemon regression:
direct allow, authenticated daemon allow, corrupted session token denial without
Trail mutation or direct replay, daemon termination followed by direct fallback.
This proves the transport branch is exercised rather than merely running a daemon
alongside calls that always execute directly.

The diagnostic generator now reads the Annex B four-column runtime error table.
PLG-9001 through PLG-9021 are included in the core-owned error catalog and curated
explanations. `author-diagnostic-vectors.py` writes code-presence expectations from
that catalog; the surface runner also requires nonempty cause/resolution/example
and compares complete normalized responses between independent product surfaces.

Remaining internal work: full decision pipeline fixture adapters and186 vectors,
full24 native hook execution, actual first-call host attachment, their actual hook-surface comparison, and full-set
aggregate execution. Positive exec policy vectors must not be obtained by
misclassifying shell tools as Other: Claude's production binding currently has no
per-invocation trusted exec/filesystem observation and fails closed at that boundary.
Snapshot metadata variation alone does not establish actual Y/O compiler parity;
the separate scenario matrix must supply those paired compiler observations.

The default aggregate runner now rejects incomplete required-set inventory before
execution. `conformance-full-inventory-check/result.json` records the expected
failure for decision36/222 and hook0/24. Targeted `--set` runs remain usable and
report these inventory gaps separately from their own execution verdict.

Focused checks passed: error catalog1, curated explanation6, native denial-prefix1,
and strict comparison2. The current default core used for Reader/Live/diag evidence
has SHA-256 f936f9298c7906445e9473bca94a13029c0a7dd1f48ac9e8b734d29a4df0bb0a.
