# M7 Reader measurements

Actual production-feature development bundle: `dist/m7-windows-x64-validated`.
The pilot completed 64 successful Reader queries over actual private IPC.
Each fixture/operation has 3 fresh-daemon first loads, 10 repeated queries after
one discarded pilot warmup and 3 queries after editing a source Brief.
This is explicitly **not** the full VT-PRF-09 sample budget or ENV-E qualification.
The 14-kind fixture includes the original fourteen resource kinds; the second
adds Blueprints to reach 500 roles. Source compilation is included in the current
Reader path. First-load timing excludes daemon startup and does not flush OS caches.

| Fixture | Operation | State | N | Observed p50 ms | Observed p95 ms | Max ms | Returned bytes |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- |
| 500-roles | effective_config | after-source-change | 3 | 4757.575 | 5060.723 | 5060.723 | 13066 |
| 500-roles | effective_config | first-load-process | 3 | 4895.853 | 4966.830 | 4966.830 | 13066 |
| 500-roles | effective_config | pilot-repeated | 10 | 4826.286 | 5917.510 | 5917.510 | 13066 |
| 500-roles | role | after-source-change | 3 | 5301.520 | 6021.730 | 6021.730 | 3827 |
| 500-roles | role | first-load-process | 3 | 5093.621 | 5324.037 | 5324.037 | 3827 |
| 500-roles | role | pilot-repeated | 10 | 5969.661 | 6123.544 | 6123.544 | 3827 |
| all-kinds | effective_config | after-source-change | 3 | 3147.508 | 3184.590 | 3184.590 | 13066 |
| all-kinds | effective_config | first-load-process | 3 | 2256.305 | 2271.403 | 2271.403 | 13066 |
| all-kinds | effective_config | pilot-repeated | 10 | 2413.836 | 3104.198 | 3104.198 | 13066 |
| all-kinds | role | after-source-change | 3 | 2076.905 | 2083.054 | 2083.054 | 3827 |
| all-kinds | role | first-load-process | 3 | 2008.453 | 2082.718 | 2082.718 | 3827 |
| all-kinds | role | pilot-repeated | 10 | 2110.499 | 2269.641 | 2269.641 | 3827 |

Raw observations: [measurements.json](m7-reader-3X3slQ/measurements.json).
All returned valid responses; the tool asserted Reader status `ok` for each.
No file-access counter exists on this production path: `file_reads` is null,
not zero. The requested 100 first-load / 10,000 repeated / 100 after-change
samples, at least 100 warmup, counter instrumentation and dedicated runner
conditions remain unfulfilled. These observations must not be represented as
NFR-PERF-05 p95 qualification or a full VT-PRF-09 pass.

## Release observations

The isolated clean release bundle `dist/m7-windows-clean/Implement/dist/cli-final-verified`
was then used for two queries on the same 500-role fixture. These are individual
observations, without a repeated-sample distribution or an improvement claim.
`role`: 1142.770 ms / 3827 returned bytes. `effective_config`: 1352.358 ms /
13066 returned bytes. Both returned the same current snapshot.
See [release probe](M7-reader-release-probe.json) for the executable SHA-256.

Inspection explains why this path is costly: `service_reader::latest_checked`
compiles and rechecks current source for each unpinned Reader query. The observed
latencies merit optimization investigation; this report does not hide them behind
a claim that a smaller in-memory projection represents product Reader latency.

The generated [reference](../guides/reference.md) was regenerated against this
clean release executable, SHA-256 `8997e29850f72b833a4cb39ed69e184b6f5bf32a268a0e2c605b1b38fbd65c4a`.
