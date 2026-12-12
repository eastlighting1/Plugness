# SC-err-missing-reference
 · Y+O · M1 / M1b · PLG-4001, 4003, 4005
- *Intent.* References must resolve to the right kind, and a connector's secret needs a mapping in the Blueprint.
- *Exercises.* RBL, CRB. FR-YML-17, DR-CRB-03, RS-ENV-08, RS-CONNECTOR-51.
- *Input.* `policy: [nope]` (4001); `check: code-worker-policy` where that name is a Policy (4003); a Blueprint that lists tool `crm.lookup` but has no `secrets.crm` for the secret the Connector uses (4005).
- *Expected.* PLG-4001, PLG-4003, PLG-4005 with `compareLocation: true`.

