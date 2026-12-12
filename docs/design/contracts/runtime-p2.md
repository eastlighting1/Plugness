# Observed P2 differences

`plugness_ir::runtime_p2` captures normalized effective values from a bound
`live_binding::Catalog`, prepared outcomes, an actual captured revision, and
effective controls. `ObservedP2` is an observation, not proof of application,
host capability, approval, or a durable acknowledgement.

`diff` compares materialized effective values, including start values for omitted
overrides. Deleting a previously effective decrease therefore emits a restoration
to the start value. Equivalent parent/leaf representations produce no change;
Budget limits are represented by their P2 parent map. P1 fields are excluded.
Pause and steer are explicit core values, including false/empty withdrawal.
Directive ordering is deterministic by bytewise ID, and changed keys are sorted.

The catalogs must match; revision regression and changed P2 values at the same
revision fail closed. Invalid bindings, control data, and revisions are rejected.
Capture rechecks merge semantics: a caller cannot authorize an expanded value or
changed model by setting an approval flag. An unchanged prepared value may retain
its pending flag without producing an application change.

Every changed key requires an explicit strategy. Budget limits, Project class
max-turn counts, pause, and steer require core runtime change. Other P2 changes
require a host target with an explicitly selected runtime-change, resume, or
new-thread method. Missing or incompatible declarations fail; declarations do
not establish actual driver support, execute a method, or acknowledge success.

Annex E sections 5.1–5.2 describe `last_applied_rev` and P2 changes. A revision
alone cannot recover acknowledged effective values after an override is removed.
The caller must retain the previous view only after verified application/ACK and
compare it with the current observation. Constructing or retaining an arbitrary
view does not meet that requirement. This module supplies neither an ACK receipt
nor the complete turn planner, host scheduler, or `config_applied` Trail commit.

The integration tests cover restoration, equivalent representations, P1 exclusion,
revision and strategy refusal, deterministic control withdrawal, and forged model
approval. They are pure tests and make no production host-application claim.
