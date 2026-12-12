# Pinned decision configuration

WBS 3.4 / 3.7.1 foundation. `pinned_decision::Pinned::load` loads an explicit snapshot digest through the existing artifact verifier, then builds one owned `decision_configuration::Config`. All start Policy, Port, Fence, delegation, Blueprint/Shield values and Live Catalog references come from that object. It never reads active.json or switches to a different generation to recover a failed load. The existing snapshot format hashes canonical resources; this layer does not introduce a different digest algorithm or claim a sidecar signature.

The selected Domain must be declared by Project and allowed by the normalized Blueprint. The caller supplies a typed session identity and role/task binding; task identifiers must parse as Name. Calls must match the pinned digest, session, Domain, role, task and supplied host manifest identity. Binding failures return an error without a decision or permission and without reading Live. After loading, Pinned must be consumed by admit before its public decision path is available. Admission compares an actually observed host inventory against the exact Tool Port and audits mismatches; mismatch remains failure even if audit cannot be written. Admitted privately owns the manifest and canonical existing Workcell/shared directory paths, preventing per-call replacement of this configuration. Accepted calls use the same Live-reading evaluator and commit boundary. The project root is fixed at load; cwd and Shield observations remain per-call inputs. Canonical paths are not race-proof filesystem handles.

This establishes internal configuration consistency, not external identity authentication. The launcher/IPC layer must authenticate Identity, authorize the snapshot selection and paths, verify semantic/capability acceptance and actual host enforcement, and map/audit binding errors at its admission boundary. Loading integrity-checked artifacts does not prove those gates. Startup control state defaults to no reserved controls; current controls are read from Live for each decision. Full production session lifecycle, recovery and host execution are still outstanding.

Admission implements the received-inventory comparison boundary, not report acquisition. Under Annex E RT-SES-12/13, the driver must obtain the actual list within 10 seconds (absence: host_start_failed), terminate/clean up a failed start and perform lease/Ledger transitions. No synthetic declaration or copied expected list proves actual host behavior. Tests explicitly use synthetic host reports to exercise the comparator and actual SQLite audit semantics. Session identity authentication, host capability acceptance and enforcing the recorded workspace remain separate requirements.

`Admitted::approval_timeout_ms()` captures current validated Live state using the
same pinned root, Domain, session and resource catalog. It selects the exact
`Project/<pinned-project-name>:spec.approvals.timeout` free/P1 override (session
before Domain) or the normalized pinned start value when that key is absent.
The parent approvals object is immutable, so no parent-object override is
silently ignored. Duration parsing returns exact milliseconds. Read failure,
corruption, recovery-required and active stop return errors without fallback.
Call this at new approval creation and persist requested+timeout once; later
settings changes do not update existing request deadlines (A3 DR-ATT-05).
