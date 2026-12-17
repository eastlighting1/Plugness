# Operations, Handover & Recovery Guide

> Languages: **English** | [한국어](../ko/operations.md) | [简体中文](../zh-CN/operations.md)

Use the `plugness` binary, both frontend executables, `frontends.lock`, and the host manifest from the same bundle. Run commands from the project root or pass `--root`; use `--domain` when a project defines multiple Domains. `--json` returns the shared operation envelope used by IPC and language bindings.

For exact commands and resource fields, see [CLI & Schema Reference](../reference/cli-and-schema.md).

## 1. Planning, Probing & Applying

Before changing host configuration, run `plugness doctor --json` and save `plugness plan --host codex` or `plugness plan --host claude`:

- **Required** is the minimum enforcement level declared in configuration; **Achievable** is what the selected host manifest can provide.
- Declaration alone is not measured enforcement. Run `plugness doctor --probe --host HOST --require L2` to verify actual blocking for that host version and configuration, and preserve the resulting `measured` record with its binary, manifest, and configuration fingerprints.
- If a probe returns `failed` or `unknown`, do not lower the required level to bypass it. Follow the closure plan for the failing control instead.
- Apply only after `plan` and `probe` succeed (`plugness apply --host HOST --yes`), and monitor managed files with `plugness drift`.
- A rejection under `on_unavailable: reject_assignment` is an expected fail-closed refusal, not a run success.

## 2. Knowledge Versions

Declare a `Knowledge` resource in `.plugness/knowledge/*.yaml` with project-relative source paths:

```yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: manuals}
spec:
  sources:
    - id: manuals
      paths: ["docs/**/*.md"]
```

Build with `plugness knowledge build manuals` and query with `plugness knowledge search "deployment" -k 5` (pass `--index-version VERSION` to target a specific version).

- Running sessions retain their pinned index version; rebuilding does not mutate an active session's index.
- Missing or failed indices fail closed (returning an error rather than an empty result). Retrieved content passes through the session's Input Shield before reaching an agent.

## 3. Metrics & Alarms (Watch)

- Query stored metrics and alarm states with `plugness watch --name plugness.queue.length --window 15m` (repeat `--name` for multiple metrics).
- The daemon evaluates Watch independently of request workers. OTLP export is opt-in; export failures buffer samples and never alter security decisions.
- Alarms and exports run while `plugness serve` is running, using the configuration that `serve` read when it started. Merely building an index or reading configuration does not activate Watch rules.

## 4. Network, Egress & Private Connectors

- Reference an `Egress` resource from `Blueprint.spec.egress` and enable `web: on`. Session startup owns the loopback proxy and passes proxy credentials only to the host launch environment. An HTTP proxy alone does not prove OS-level isolation; direct bypass resistance still requires the measured host sandbox level.
- Declare Connector tools in `Connector` resources and grant them in `Blueprint.spec.tools` using their exact `<connector>.<tool>` names (there is no `Blueprint.spec.connectors` field). The gateway validates pinned schemas, applies Policy and Live Config restrictions, executes fixed templates, and filters output through Input Shield. Never replace fixed endpoint or query templates with arbitrary free-form URL or SQL input.
- Write calls use idempotency keys (explicit or durably generated from Domain, task, tool, input digest, and sequence). If execution outcome is uncertain, the task enters reconciliation. Resolve it via the declared status query rather than issuing a new write with a fresh key.

## 5. Credentials & Output Delivery

- `Blueprint.spec.secrets` maps connector names to `secret://name` references. The Credential Broker resolves secrets only at call time and masks them in returned and audited data. Store file-backed secrets privately outside workcells and shared storage. Missing secrets fail closed without fallback.
- Output Shield checks run before artifact delivery. Scanner errors, secret/PII detections, or disallowed changed paths block delivery even when the output is schema-valid.

## 6. Incident Investigation & Recovery

Follow this sequence when investigating a failure:

1. Check task state and wait reason: `plugness ledger show TASK`
2. Inspect decision ordering: `plugness trail query --domain DOMAIN --task TASK`
3. Verify hash-chain integrity: `plugness trail verify --domain DOMAIN`
4. Narrow the rule or error cause: `plugness explain --rule RULE --session SESSION` and `plugness explain PLG-nnnn`

Recovery principles:

- **Never edit a corrupted Action Trail** to make verification pass. Compare against the last trusted external head and preserve original evidence before recovery.
- Preserve the session's snapshot, Run Fingerprint, host, and Brief digests to reconstruct the exact execution configuration.
- Continue an interrupted session with `plugness run --resume SESSION`.
- `waiting` is not a failure. The task resumes when you resolve the reason in parentheses (`approval`, `input`, `budget_exhausted`, `paused`). Budget waits resume after an approved budget update; resolve approvals via `plugness approve` or `plugness deny` after verifying the request ID and reason.
- After an abrupt stop, remaining Knowledge pins are retained conservatively. Do not manually delete active snapshots, Workcells, SQLite databases, or lock files. Verify process exit and ownership first, then apply retention and cleanup policies.
- Validate default backend adapters in isolated scratch storage with `plugness backend test index|metrics|secret|scanner`. Production bundles disable fault injection (`doctor --json` reports test/failpoint support and last Trail write health).

## 7. Reproducible Verification & Release Gates

- Run `pwsh -File tools/product-tests/test-m7-demo.ps1 -Bundle BUNDLE` to exercise both YAML and Ontology frontends against the synthetic fake-host lifecycle (snapshot parity, Brief injection/re-injection, Output Check, acceptance, and Trail verification). Synthetic observations do not replace real host measurements.
- Real host G0 probes, live model evaluations (`eval/`), long-running fuzzing, and performance gates each require dedicated execution evidence in the release acceptance ledger (`tracking/M7-ACCEPTANCE.md`). Unexecuted checks remain `not_run` and are never treated as zero failures.
