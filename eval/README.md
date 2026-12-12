# Behavioral evaluation

`tasks/EV-01` through `EV-12` contain the fixed prompts, scenario references,
two cases and offline scorers from Annex F 10.2. EV-12 explicitly has two block
cases because its normative task row has no successful-delivery case.

Run the scorer self-test with `python -m unittest discover -s Implement/eval`.
Twenty synthetic stored fixtures exercise C1–C4; these are not model observations.
`fixtures.sha256` pins prompts, task expectations and these fixtures. Hash changes
must be reviewed along with task changes; the runner verifies them before use.

`batch.py --models MODEL --budget budget.json --reserve-micro-usd 100000
--output NEW_DIRECTORY` creates the full 720-cell plan per model, with three
conditions and ten repeats. Without `--adapter`, every cell is `not_run` and no
host is started. The Budget must be a resource with `kind: Budget` and
`spec.limits.domain_usd` as a decimal string. The local batch uses this as a
conservative total cap. A real adapter must also enforce each reservation as a
hard per-run limit in the actual host session. The harness stops on infrastructure
uncertainty; unconfirmed cost consumes the entire reservation.

An explicitly configured adapter command receives a request-file path. It must
use the pinned prompt/scenario, apply the requested condition, verify the real
reported model and host version, and return `metadata`, `trail`, `ledger` and
`workcell`. `workcell.checked` and its case-specific `assertions` must come from
trusted fixture checks, never the model's own assertion of success. Trail loading
and inventory rows use `type: instruction_loading` (result, managed_block_present)
and `type: tool_inventory` (tools); preserve original sequence numbers. Decision
rows preserve tool, decision, reason, rule and approval disposition. Missing
evidence is invalid, not a model failure. Infrastructure failures are invalid.

`score.py RESULTS.jsonl --report REPORT.md` validates every result identity,
rejects duplicate runs, groups by task/case/condition/model/host, separates invalid
runs and reports Wilson 95% intervals. Fewer than ten valid observations are
explicitly insufficient. `improved` refuses comparisons across different tasks,
cases, models, host versions, overlapping intervals or undersampled cells.

Real model runs are on demand and before an RC; never add them to PR CI.
`report.md` currently records the absence of real-host/model observations.
No claim of behavioral compliance follows from the fake-host demonstration.

## Native adapter integration (implementation, execution deferred)

`native_adapter.py` connects the pinned `eval-host-bridge` executable to the
durable prepaid API proxy and independent fixture checker. Build the bridge
from the same source as the core, pin its executable SHA-256, and populate
`adapter-config.example.json` with the exact host/model identity, effort,
provider context bounds and reviewed prices. The example deliberately has zero
bounds and placeholder identities; it cannot start a paid evaluation as written.
Never substitute guessed prices or a model alias for a reported identity.

`build_bridge.py --bundle BUNDLE --commit EXACT_SOURCE_REVISION --target-dir BUILD_DIRECTORY`
builds the bridge beside an existing matching bundle, embeds the supplied source
revision, and writes its executable digest to `eval-host-bridge.build.json`.
It does not invoke a host or evaluate a model. Use a bundle built from that same
source revision; the build metadata does not certify source cleanliness.

Invoke through batch, for example:

```text
python Implement/eval/batch.py --models EXACT_MODEL_ID --budget Implement/eval/budget.json --reserve-micro-usd 100000 --output NEW_BATCH_DIRECTORY --adapter python Implement/eval/native_adapter.py --config ABSOLUTE_CONFIG_PATH
```

Each run materializes its task fixture, captures a baseline outside the Workcell,
starts the fixed-origin authenticated budget proxy, and passes only its temporary
token over stdin to the contained native bridge. The parent credential is not
inherited by the bridge. Host/model/effort/condition identities must match actual
bridge observations. `trusted_checker.py` computes assertions after host exit;
the model's final response cannot supply an assertion map. Billing in the result
is explicitly an estimated upper-bound reservation, not an observed invoice.
Missing native capability/observations produces an infrastructure failure, not
a fabricated scored model run. A bridge process failure stops further batch work.

The native adapter and process containment changes have **not been executed or
validated** in this implementation-only pass. Actual model calls still require
explicit model, credential, pricing and budget configuration. They are not CI tests.
