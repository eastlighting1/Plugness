# SC-operations-dispatch-scale
 · Y+O · M4
- *Intent.* Dispatcher and Scaler parameters, including delegated dispatch policies.
- *Exercises.* DSC, SCL. FR-DSC-01 to 03, FR-SCL-01, DR-DSC-05, DR-SCL-04, CHK-6019, CHK-6022.
- *Input.* `Operations/ops`: `dispatch {max_concurrent: 4, lease: 10m, heartbeat: 1m, policies [{id: nightly, blueprint: reviewer, min_queue: 3}]}`, `scale {max: 4, k: 2, interval: 30s, idle_timeout: 10m, retries {max: 3, backoff_base: 5s, backoff_cap: 5m, jitter_permille: 100}}`.
- *Expected.* Values as written; durations canonical; one `Operations` resource.

