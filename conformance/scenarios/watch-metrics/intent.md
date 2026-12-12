# SC-watch-metrics
 · Y+O · M5
- *Intent.* Alarms on catalog metrics and an OTLP export that is off by default.
- *Exercises.* WCH. FR-WCH-01, FR-WCH-02, DR-WCH-03, DR-WCH-05, DR-WCH-06, EI-15.
- *Input.* `Watch/main`: `alarms [{id: a1, metric: <a metric name of DR-WCH-05>, op: gt, threshold: 1000, window: 5m}]`; a variant file with `export.otlp {enabled: true, endpoint: http://localhost:4318, headers: {authorization: secret://otlp}}`.
- *Expected.* Default file: `export.otlp.enabled: false`; the variant has `enabled: true` and the secret reference only.

