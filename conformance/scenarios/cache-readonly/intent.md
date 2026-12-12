# SC-cache-readonly
 · Y+O · M4
- *Intent.* A result cache for read-only task types.
- *Exercises.* RCH. FR-RCH-01, DR-RCH-02, DR-RCH-04, CHK-6020.
- *Input.* `Cache/reviews`: `task_types: [review]`, `ttl: 1h`, `max_entries: 1000`; the read-only reviewer Blueprint with `cache: reviews`.
- *Expected.* As written; no PLG-6020.

