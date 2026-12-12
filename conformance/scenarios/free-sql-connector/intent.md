# SC-free-sql-connector
 · PLG-6007
- *Intent.* A connector tool that accepts free SQL or a free URL is rejected.
- *Exercises.* PCN. FR-PCN-01, CHK-6007, DR-PCN-02.
- *Input.* `Connector/db` (type `sql`) with a tool whose input schema has a property named `sql`; a second tool whose query text has `{{table}}` outside a quoted literal.
- *Expected.* Two PLG-6007 errors.

