# SC-extension-backend
 · Y+O · M5
- *Intent.* All extension types are declared with hash pins and protocol version; a backend extension is bound in the Project.
- *Exercises.* RBL (Extension kind). FR-OPS-06, EI-17, IF-EXT, CHK-6021.
- *Input.* Six `Extension` resources, one for each `type` (`rule`, `connector`, `check`, `scanner`, `classifier`, `backend`), each with `run`, `timeout`, `protocol: 1`, `code_sha256`; `Project.backends.index.extension`.
- *Expected.* The six resources; `mode: command` and `startup_timeout: 5s` filled; no PLG-6021.


All six extension type declarations remain in this backend fixture. Only ext-backend is selected by Project.backends.index; the other five must emit PLG-6009 unused warnings (ext-check, ext-classifier, ext-connector, ext-rule, ext-scanner). This follows CHK unused-resource semantics and does not weaken the IR oracle.
