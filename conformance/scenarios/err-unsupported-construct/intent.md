# SC-err-unsupported-construct
 · O · M1b · PLG-5202
- *Intent.* A construct outside the inference profile in a policy or target position is an error, not ignored.
- *Exercises.* RBL. FR-ONT-07, ADR-014.
- *Input.* A rule target written as `owl:unionOf (...)`.
- *Expected.* PLG-5202. A second variant puts the same construct in a vocabulary-definition position and expects a warning (not an error), listed in `expected.diagnostics.vocab.json`.

