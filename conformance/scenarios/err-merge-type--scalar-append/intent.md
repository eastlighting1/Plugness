# SC-err-merge-type--scalar-append
 · Y · M1 · PLG-5001, 5002
- *Intent.* Merge faults in the YAML layers.
- *Exercises.* RBL. FR-YML-08, DR-RBL-18.
- *Input.* A pack sets `tools` as a list and `plugness.yaml` sets it as a map (5001); `$append:` applied to a scalar (5002).
- *Expected.* PLG-5001, PLG-5002.

