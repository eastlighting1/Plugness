# SC-routes-hub
 · Y+O · M4
- *Intent.* Hub routes with message types, a cross-Domain flag, and queue and payload limits.
- *Exercises.* HUB. FR-HUB-01, FR-HUB-02, DR-HUB-02, DR-HUB-09, RS-ROUTES hub.
- *Input.* `hub {routes [{id: r1, from: "coder@main", to: "reviewer@main", types: [submit, question]}], queue_limit: 100, max_payload_bytes: 32768}`.
- *Expected.* Route list in source order; `cross_domain: false` filled; `types` sorted.

