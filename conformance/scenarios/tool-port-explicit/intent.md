# SC-tool-port-explicit
 · Y+O · M2
- *Intent.* The Tool Port is an explicit list; a connector tool is bound by name `<connector>.<tool>`; the Project ceiling `limits.tools` contains all of them.
- *Exercises.* TPT, PCN. FR-TPT-01, DR-TPT-01, DR-TPT-06, DR-TPT-07, RS-BLUEPRINT-38, RS-BLUEPRINT-41.
- *Input.* `Blueprint.tools: [Read, Bash, orders.order_status]`, `Connector/orders` with tool `order_status`, `Project.limits.tools` listing the three names.
- *Expected.* `tools` sorted `[Bash, Read, orders.order_status]`; no wildcard; no PLG-5101.

