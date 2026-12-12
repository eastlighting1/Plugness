# M3 contract discrepancies retained for acceptance

Status: source decisions recorded; outstanding verification remains explicit. Updated: 2026-12-03.

## Single-domain YAML export: implemented decision, verification deferred

2026-12-03: RS-PROJECT-04 defines absence as no default (headless calls deny), while YF-MRG-18 derives the only Domain only when the authoring key is absent. Keep both behaviors. Add an explicit YAML-only `default_domain: null` representation of absent IR. Layer merging preserves this marker until the final derivation boundary; the marker is then removed without deriving. Export emits it for absent valid-IR fields. Core IR schema and snapshot semantics remain unchanged. The editor schema, compiler, exporter and regression source are updated together. This extends the authoring representation rather than broadening core normalization or restricting valid-IR conversion. Tests/builds have deliberately not been run after this decision, per the current user instruction.

## Validation publication

TC-CFG001 expects validation to publish and activate a snapshot. IF-CLI14 says
validation has no project-file side effects and may store snapshot artifacts.
The present CLI is read-only. The checked publication and measured apply paths
exercise durable publication separately. The catalogue assertion about activation
therefore remains a specification discrepancy rather than an asserted pass.

## Catalogue windows and later runtimes

WBS7.2.1/7.2.2/7.2.12 end in M3, but several associated cases explicitly require
M4/M5 live control, credentials, networking, knowledge and service runtimes.
Their schema and reusable primitives can be checked now; their integrated
behavior must be assessed when those prerequisites exist. See the M3 catalogue
and host-control ledgers for exact distinctions. This does not defer a currently
implementable M3 adapter merely by calling it an external gate.
