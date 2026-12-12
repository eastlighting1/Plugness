# SC-shield-input-output
 · Y+O · M5
- *Intent.* Input Shield patterns with actions, size and MIME limits, a classifier with thresholds; Output Shield PII patterns and allowed change paths.
- *Exercises.* ISH, OSH. FR-ISH-02, FR-OSH-01, FR-OSH-02, RS-SHIELD, CHK-6025.
- *Input.* `Shield/strict`: `input.patterns` (one `flag`, one `block`), `max_bytes: 262144`, `allowed_mime`, `classifier {flag_threshold: 500, block_threshold: 800}`, `on_flag: ask`; `output.pii.patterns`, `allowed_paths: ["src/**"]`; `Extension/clf` (type `classifier`) and `Project.backends.classifier.extension: clf`.
- *Expected.* The Shield as written with thresholds as integers; no PLG-6025.

