# SC-control-approvals
 · Y+O · M4
- *Intent.* Which Agent Control commands and issuers are allowed, and the approval timeout and notifier.
- *Exercises.* CTL, ATT. FR-CTL-01, FR-ATT-01, DR-CTL-07, DR-CTL-09, DR-ATT-05, DR-ATT-14.
- *Input.* `control {allow: [stop, pause, resume], issuers: [operator, main_agent]}`, `approvals {timeout: 10m, notify: file, notify_target: .plugness/approvals.log}`.
- *Expected.* As written; `notify: file` without `notify_target` in a variant gives PLG-3114 (`expected.diagnostics.notarget.json`).

