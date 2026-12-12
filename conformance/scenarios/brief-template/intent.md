# SC-brief-template
 · Y+O · M1 / M1b
- *Intent.* A template Brief with variables and a conditional, and an instance Brief that fills it. Template text is kept byte for byte.
- *Exercises.* BRF. FR-BRF-01, FR-BRF-02, DR-BRF-05, DR-BRF-06, IR-29, CHK-6017.
- *Input.* `Brief/task-template` with `required` (defaults), `optional: [hint]`, a template with a conditional block on `hint`; `Brief/task-1` with `from: task-template` and `values`.
- *Expected.* Both Briefs in the IR; the template string is identical to the source (including line ends normalized only by the frontend's declared rule); `types` defaulted; no PLG-6017.

