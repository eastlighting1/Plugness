# Operations, Handover & Recovery Guide

> Languages: **English** | [한국어](../ko/operations.md) | [简体中文](../zh-CN/operations.md)

Always pair the `plugness` binary, both frontend executables, `frontends.lock`, and the host manifest from the same bundle. Run commands from the project root or pass `--root`, and pass `--domain` when a project declares multiple Domains. Passing `--json` emits the shared response envelope used across IPC and language bindings.

```mermaid
flowchart LR
  P["Plan (plan --host)"] --> B["Probe (doctor --probe)"]
  B --> A["Apply (apply --yes)"]
  A --> M["Monitor (drift, watch)"]
  M --> R["Recover (ledger, trail, resume)"]
```

For exact commands and resource fields, see [CLI & Schema Reference](../reference/cli-and-schema.md).

## 1. Planning, Probing & Applying

Before changing host configuration, inspect current health, save the host plan, and probe real enforcement:

```sh
plugness doctor --json
plugness plan --host codex
plugness doctor --probe --host codex --require L2
plugness apply --host codex --yes
plugness drift
```

In `plan` output, **Required** is the minimum enforcement level declared by your project, while **Achievable** is what the selected host manifest can provide. Because a declaration alone never proves live enforcement, run `doctor --probe` and archive the resulting `measured` record with its binary, manifest, and configuration fingerprints.

If a probe reports `failed` or `unknown`, do not lower the required level to bypass it; complete the closure plan for the failing control instead. A refusal under `on_unavailable: reject_assignment` is an expected fail-closed rejection, not a run success.

## 2. Knowledge Versions

Declare a `Knowledge` resource in `.plugness/knowledge/*.yaml` using project-relative paths:

```yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: manuals}
spec:
  sources:
    - id: manuals
      paths: ["docs/**/*.md"]
```

Build and search the index with the commands below. Pass `--index-version VERSION` to query a specific snapshot.

```sh
plugness knowledge build manuals
plugness knowledge search "deployment" -k 5
```

Active sessions keep their pinned index version, so rebuilding never mutates an in-flight session. Missing or failed indices return an error rather than empty results, and every retrieved chunk passes through Input Shield before reaching an agent.

## 3. Metrics & Alarms (Watch)

Query stored metrics and alarm states with `watch`. Repeat `--name` to inspect multiple series at once.

```sh
plugness watch --name plugness.queue.length --window 15m
```

The daemon evaluates Watch rules independently of request workers. OTLP export is strictly opt-in; export failures buffer samples locally without affecting security decisions.

Alarms and exports run only while `plugness serve` is active, using the configuration loaded at startup. Building an index or inspecting configuration does not activate Watch rules.

## 4. Network, Egress & Private Connectors

To grant controlled outbound web access, reference an Egress resource from `Blueprint.spec.egress` and set `web: on`. Session startup owns the loopback proxy and passes proxy credentials solely to the host launch environment. An HTTP proxy alone does not prove OS-level isolation, so bypass resistance still depends on the measured host sandbox level.

Declare private integrations in `Connector` resources and grant them in `Blueprint.spec.tools` using their exact `<connector>.<tool>` names (there is no `Blueprint.spec.connectors` field). The gateway validates pinned schemas, enforces Policy and Live Config restrictions, runs fixed templates, and filters responses through Input Shield. Never replace fixed endpoints or query templates with free-form URL or SQL inputs.

Mutating connector calls use idempotency keys, either supplied explicitly or derived deterministically from Domain, task, tool, input digest, and sequence number. When a write outcome is uncertain, the task enters reconciliation; resolve it with the declared status query rather than retrying with a new key.

## 5. Credentials & Output Delivery

`Blueprint.spec.secrets` maps connector names to `secret://name` references. The Credential Broker resolves secrets only at call time and masks them in returned payloads and audit records. Keep file-backed secrets privately outside Workcells and shared directories; missing secrets fail closed without fallback.

Output Shield inspects every artifact before delivery. Scanner errors, secret or PII detections, or edits to disallowed paths block delivery even when the output satisfies its JSON Schema.

## 6. Incident Investigation & Recovery

When investigating a failure, narrow the cause in order:

```sh
# 1. Check task state and wait reason
plugness ledger show TASK

# 2. Inspect decision ordering
plugness trail query --domain DOMAIN --task TASK

# 3. Verify hash-chain integrity
plugness trail verify --domain DOMAIN

# 4. Narrow the rule or error cause
plugness explain --rule RULE --session SESSION
plugness explain PLG-nnnn
```

During recovery, **never edit a corrupted Action Trail** to make verification pass. Compare against the last trusted external head and preserve original evidence first. Retaining the session snapshot, Run Fingerprint, host identity, and Brief digests lets you reconstruct the exact execution configuration.

Resume interrupted sessions or settle pending approvals with:

```sh
plugness run --resume SESSION
plugness approve <request-id>
plugness deny <request-id>
```

- **Handling wait states**: `waiting` is not a failure; tasks resume once you resolve `approval`, `input`, `budget_exhausted`, or `paused`. Budget waits resume after an approved budget update.
- **Cleanup after abrupt shutdown**: Remaining Knowledge pins are retained conservatively. Never delete active snapshots, Workcells, SQLite databases, or lock files by hand before confirming process exit and ownership.
- **Adapter isolation checks**: Test built-in adapters in isolated scratch storage with `plugness backend test index|metrics|secret|scanner`. Production bundles disable fault injection, which you can confirm via `doctor --json`.

## 7. Pre-Production Checklist

Before rolling out a configuration to production, freeze an immutable Golden Image with `plugness freeze` and confirm measured enforcement on the target host with `plugness doctor --probe`. For maintainer source-build scripts, see [Release & Verification](release.md).

## Next Steps

- Error code bands and troubleshooting flow: [Error Code Reference (`PLG-nnnn`)](errors.md)
- Reproducible build and release workflow: [Release & Verification Process](release.md)
- Complete command and field lookup: [CLI & Schema Reference](../reference/cli-and-schema.md)
