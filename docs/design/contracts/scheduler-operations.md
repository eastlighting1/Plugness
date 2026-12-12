# Managed scheduler Operations binding

`service_api::serve_foreground_with_hosts` receives an admitted host provider and a selected Operations resource. The caller binds that resource once with `OperationsPin::bind(root, domain, name)` and supplies `Scheduler { hosts, budget_open, operations: &pin }`.

This changes the previous public Rust API: `Scheduler.operations` now takes `&OperationsPin`, rather than an arbitrary `&serde_json::Value`. A caller must publish and select a valid snapshot before binding. The pin checks that the resource and Domain exist and retains the project path, Domain, resource name, and snapshot digest.

Recovery reads its retry limit from the effective configuration. Every subsequent coordinator tick reads authenticated Domain Live again and applies the selected resource's values through the existing Live catalog and Operations schema. A tick uses one captured value. A later snapshot publication does not replace the pin's immutable starting values; construct a new pin explicitly for a new scheduler instance.

Using a pin for another project or Domain, a missing pinned snapshot, invalid Live history, or invalid Operations values returns an error. The scheduler does not silently continue with stale values after a failed read.

The dedicated `ecosystem_operations_p3` test exercises a real published snapshot, authenticated operator writes, the same pin, and actual dispatch claims. It is not evidence that an installed CLI daemon launches vendor hosts; that integration remains a separate acceptance boundary.
