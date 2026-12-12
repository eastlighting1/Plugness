# SC-all-kinds
 · Y+O · M3 (M5 for the last kinds)
- *Intent.* One project that holds a minimal valid resource of each of the 14 kinds and of `Extension`. It is the main input of the round-trip tests and the kind coverage proof.
- *Exercises.* RBL, all kinds. FR-IR-03, FR-ONT-05, FR-CNV-04, VT-SCN-05.
- *Input.* `Project`, `Blueprint`, `Policy`, `Shield`, `Brief`, `Check`, `Connector` (type `command`), `Egress`, `Routes`, `Budget`, `Operations`, `Knowledge`, `Cache`, `Watch`, `Extension` (type `rule`), each referenced by at least one other resource so that PLG-6009 does not fire.
- *Expected.* IR with 15 distinct `kind` values; zero diagnostics; snapshot ID fixed in `scenario.json`.

