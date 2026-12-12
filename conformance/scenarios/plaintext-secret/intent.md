# SC-plaintext-secret
 · PLG-6005
- *Intent.* A secret must be a `secret://` reference; a literal in the configuration is an error, and the diagnostic must not repeat the value.
- *Exercises.* CRB. FR-IR-08, CHK-6005, IR-50, NFR-SEC-04.
- *Input.* `Connector/crm` (type `http`) with `auth.secret` holding the literal `sk-TESTSCENARIO000000000000` (a synthetic value that matches the pattern `sk-[A-Za-z0-9_-]{20,}`).
- *Expected.* PLG-6005 error for `Connector/crm`; the message, hint, and JSON output do not contain the literal (sentinel scan).

