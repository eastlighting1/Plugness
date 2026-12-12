# SC-connector-secrets
 · Y+O · M5
- *Intent.* A secret reaches only the connector process through an immutable mapping in the Blueprint.
- *Exercises.* CRB, PCN. FR-CRB-01, FR-CRB-02, DR-CRB-03, RS-BLUEPRINT secrets, FR-YML-06.
- *Input.* `Connector/crm` (type `http`, `auth {scheme: bearer, secret: secret://crm-token}`); Blueprint `secrets: {crm: [secret://crm-token]}`.
- *Expected.* The mapping in the IR; no literal secret anywhere; no PLG-4005.

