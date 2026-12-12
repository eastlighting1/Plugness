# SC-backends-and-retention
 · Y+O · M2
- *Intent.* Backends default to the built-in implementations, with explicit retention and hook settings.
- *Exercises.* LDG, ART, TRL, SVL. FR-LDG-03, FR-ART-02, NFR-DATA-04, DR-SVL-06, DR-ART-04, DR-LDG-05.
- *Input.* `Project.spec`: `backends {notifier: {options: {...}}}` omitted for others; `retention {trail: 365d, ledger: 365d, sessions: 14d, payload: hash_only}`; `hooks {timeout: 2s, observe_fail_open: false}`.
- *Expected.* Retention as written, canonical durations; `backends` absent members mean built-in; `hooks` as written.

