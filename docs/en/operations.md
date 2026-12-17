# Operations, Handover & Recovery Guide

> Languages: **English** | [한국어](../ko/operations.md) | [简体中文](../zh-CN/operations.md)

Always pair the `plugness` binary, both frontend executables, `frontends.lock`, and the host manifest from the same release bundle. Run commands from the project root or pass `--root`, and supply `--domain` whenever a project declares multiple Domains. Passing `--json` emits the shared operation envelope used across IPC and language bindings.

```mermaid
flowchart LR
  P["Plan (plan --host)"] --> B["Probe (doctor --probe)"]
  B --> A["Apply (apply --yes)"]
  A --> M["Monitor (drift, watch)"]
  M --> R["Recover (ledger, trail, resume)"]
```

For exact commands and resource fields, see [CLI & Schema Reference](../reference/cli-and-schema.md).

## 1. Planning, Probing & Applying

Before modifying host configuration, run `plugness doctor --json` and save the output of `plugness plan --host codex` or `plugness plan --host claude`. In the plan output, **Required** records the minimum enforcement level declared by your project, whereas **Achievable** shows what the selected host manifest can provide.

Because a declaration alone never proves live enforcement, run `plugness doctor --probe --host HOST --require L2` to verify actual blocking for that host version and configuration, and archive the resulting `measured` record alongside its binary, manifest, and configuration fingerprints. If a probe reports `failed` or `unknown`, do not lower the required level to bypass it; follow the closure plan for the failing control instead. Apply changes only after both `plan` and `probe` succeed (`plugness apply --host HOST --yes`), and monitor managed files continuously with `plugness drift`. Note that a refusal under `on_unavailable: reject_assignment` is an expected fail-closed rejection rather than a run success.

## 2. Knowledge Versions

Declare a `Knowledge` resource in `.plugness/knowledge/*.yaml` using project-relative source paths:

```yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: manuals}
spec:
  sources:
    - id: manuals
      paths: ["docs/**/*.md"]
```

Build the index with `plugness knowledge build manuals` and query it with `plugness knowledge search "deployment" -k 5` (pass `--index-version VERSION` to inspect a specific snapshot). Active sessions keep their pinned index version so rebuilding never mutates an in-flight session. Missing or failed indices fail closed with an error rather than returning empty results, and every retrieved chunk passes through the session's Input Shield before reaching an agent.

## 3. Metrics & Alarms (Watch)

Query stored metrics and alarm states with `plugness watch --name plugness.queue.length --window 15m`, repeating `--name` to inspect multiple series at once. The daemon evaluates Watch rules independently of request workers, and OTLP export is strictly opt-in; export failures buffer samples locally without ever altering security decisions.

Keep in mind that alarms and exports run only while `plugness serve` is active, using the configuration loaded when `serve` started. Merely building an index or inspecting configuration does not activate Watch rules.

## 4. Network, Egress & Private Connectors

To grant controlled outbound web access, reference an `Egress` resource from `Blueprint.spec.egress` and set `web: on`. Session startup owns the loopback proxy and passes proxy credentials solely to the host launch environment. An HTTP proxy alone does not prove OS-level network isolation, so direct bypass resistance still depends on the measured host sandbox level.

Private integrations are declared in `Connector` resources and granted in `Blueprint.spec.tools` using their exact `<connector>.<tool>` names (there is no `Blueprint.spec.connectors` field). The gateway validates pinned schemas, enforces Policy and Live Config restrictions, executes fixed templates, and filters responses through Input Shield. Never replace fixed endpoint or query templates with free-form URL or SQL inputs.

Mutating connector calls rely on idempotency keys, either supplied explicitly or generated deterministically from Domain, task, tool, input digest, and sequence number. When a write outcome is uncertain, the task enters reconciliation; resolve it via the declared status query rather than issuing a second write with a fresh key.

## 5. Credentials & Output Delivery

`Blueprint.spec.secrets` maps connector names to `secret://name` references. The Credential Broker resolves secrets only at call time and masks them in returned payloads and audit records. Store file-backed secrets privately outside workcells and shared directories; missing secrets always fail closed without fallback.

Before any artifact leaves a session, Output Shield inspects the result. Scanner errors, secret or PII detections, or modifications to disallowed paths block delivery even when the output satisfies its JSON Schema.

## 6. Incident Investigation & Recovery

When investigating a failure, narrow the cause in order:

1. Check task state and wait reason: `plugness ledger show TASK`
2. Inspect decision ordering: `plugness trail query --domain DOMAIN --task TASK`
3. Verify hash-chain integrity: `plugness trail verify --domain DOMAIN`
4. Narrow the rule or error cause: `plugness explain --rule RULE --session SESSION` and `plugness explain PLG-nnnn`

During recovery, **never edit a corrupted Action Trail** to make verification pass. Compare it against the last trusted external head and preserve the original evidence first. Retaining the session's snapshot, Run Fingerprint, host identity, and Brief digests lets you reconstruct the exact execution configuration.

Resume an interrupted session with `plugness run --resume SESSION`. Remember that `waiting` is not a failure: the task continues once you resolve the reason shown in parentheses (`approval`, `input`, `budget_exhausted`, or `paused`). Budget waits resume after an approved budget update, while approval requests are settled via `plugness approve` or `plugness deny` after verifying the request ID and reason.

After an abrupt shutdown, remaining Knowledge pins are retained conservatively. Never delete active snapshots, Workcells, SQLite databases, or lock files by hand; confirm process exit and ownership first, then apply retention and cleanup policies. You can also test built-in backend adapters in isolated scratch storage with `plugness backend test index|metrics|secret|scanner`. Production bundles disable fault injection, which you can confirm alongside last Trail write health via `doctor --json`.

## 7. Reproducible Verification & Release Gates

Run `pwsh -File tools/product-tests/test-m7-demo.ps1 -Bundle BUNDLE` to exercise both YAML and Ontology frontends across the synthetic fake-host lifecycle (snapshot parity, Brief injection and re-injection, Output Check, acceptance, and Trail verification). Synthetic observations validate deterministic wiring but do not replace real host measurements.

Real host G0 probes, live model evaluations (`eval/`), long-running fuzzing, and performance gates each require dedicated execution evidence in the release acceptance ledger (`tracking/M7-ACCEPTANCE.md`). Unexecuted checks remain `not_run` and are never treated as zero failures.
