# SC-workcell-config
 · Y+O · M2
- *Intent.* Workcell mode and root as configuration. An explicit mode `copy` and a defaulted root.
- *Exercises.* WCL. DR-WCL-01 to 03, RS-PROJECT-06, RS-PROJECT-07.
- *Input.* `workcell: {mode: copy}` with no `root`.
- *Expected.* `spec.workcell {root: ".plugness/state/workcells", mode: "copy"}`. A second source with no `workcell` member gives `{root: ".plugness/state/workcells", mode: "auto"}` (two expected files, `expected.ir.json` and `expected.ir.auto.json`, both listed in `scenario.json`).

