# SC-connector-sql-readonly
 · Y+O · M5
- *Intent.* A SQL connector with a fixed query, bound parameters, a returned-field allow list, and a row limit.
- *Exercises.* PCN. FR-PCN-01, FR-PCN-02, DR-PCN-01 to 03, DR-PCN-08, DR-PCN-11.
- *Input.* `Connector/orders` (type `sql`, driver `sqlite`, `target: secret://orders-db`), tool `order_status` with `query: "select status, eta from orders where id = :id"`, `input` schema with `id`, `returns: [status, eta]`, `max_rows: 10`, `max_bytes: 65536`.
- *Expected.* The Connector as written; no PLG-6007; `returns` sorted.

