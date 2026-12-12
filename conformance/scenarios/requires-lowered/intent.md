# SC-requires-lowered
 · PLG-6008
- *Intent.* A Blueprint may not lower the required enforcement level below the Project value.
- *Exercises.* EGR, FNC, POL. FR-IR-08, CHK-6008, DR-BPT-09.
- *Input.* `Project.requires.egress: L2`; Blueprint `requires.egress: L1`.
- *Expected.* PLG-6008 error naming both values.

