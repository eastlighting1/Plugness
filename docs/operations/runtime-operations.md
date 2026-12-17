# Runtime Operations Guide

> Languages: **English** | [한국어](../ko/operations.md) | [简体中文](../zh-CN/operations.md)

Run commands from the project directory or pass `--root <dir>`. For multi-domain projects, include `--domain <id>`. Passing `--json` returns the same response envelope used by IPC and the Node.js and Python bindings.

## Knowledge Versions

Declare `Knowledge` resources in `.plugness/knowledge/*.yaml` using paths relative to the project root:

```yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: manuals}
spec:
  sources:
    - id: manuals
      paths: ["docs/**/*.md"]
```

Build and search indices with the commands below. Pass `--index-version VERSION` to target a specific snapshot.

```sh
plugness knowledge build manuals
plugness knowledge search "deployment" -k 5
```

- Active sessions stay pinned to the index version they started with, so rebuilding never mutates a running session mid-flight.
- A missing or failed index returns an error rather than an empty success result. All retrieved content passes through the session's Input Shield before reaching an agent.

## Metrics and Alarms

Query stored metrics and alarm states with `watch`, repeating `--name` for multiple series:

```sh
plugness watch --name plugness.queue.length --window 15m
```

- The daemon runs Watch independently of request workers. OTLP export is opt-in through a `Watch` resource; export failures buffer samples locally and never affect security decisions.
- Alarm configurations must use metric names accepted by the frozen Watch schema, which the runtime maps to the fixed metric catalog.
- Alarms and OTLP exports run only while `plugness serve` is active, using the configuration loaded at daemon startup. Without a running daemon, `plugness watch` reads previously stored observations.

## Network and Connectors

- **Egress**: Reference an `Egress` resource from `Blueprint.spec.egress` and set `web: on`. Session startup creates a loopback proxy and passes proxy credentials only to the launched host environment. An HTTP proxy alone does not prove OS-level isolation; preventing direct bypass requires a measured host sandbox level.
- **Connectors**: Declare connector tools in `Connector` resources and grant them explicitly in `Blueprint.spec.tools` using `<connector>.<tool>` (there is no `Blueprint.spec.connectors` field). The gateway validates the pinned input schema, enforces Policy and Live Config restrictions, runs the fixed template, and passes results through Input Shield. Never replace fixed endpoint or query templates with free-form URL or SQL inputs.
- **Idempotency & Reconciliation**: Write calls use idempotency keys. When omitted, Plugness deterministically generates one from the Domain, task, tool, input digest, and call sequence so lost-response retries reuse the same allocation. If an execution outcome is uncertain, resolve it with the declared status query rather than retrying with a new key; an unresolved approval deadline ends the task as `failed(unreconciled)`.

## Credentials and Delivery

- `Blueprint.spec.secrets` maps connector names to `secret://name` references. The Credential Broker resolves values only at call time and masks them in responses and audit records. Keep file-backed secret stores private and outside Workcells or shared storage; missing secrets fail closed without fallback.
- Output Shield runs before artifact delivery. Scanner errors, detected secrets or PII, or disallowed path modifications block delivery even when the output matches its schema. Input classifier errors similarly fail closed.

## Verification and Recovery

Test default backend adapters in isolated scratch storage and verify Action Trail integrity before recovery:

```sh
plugness backend test index
plugness trail verify --domain DOMAIN
plugness doctor --json
```

- Adapter tests (`index`, `metrics`, `secret`, `scanner`) validate the adapter contract only and do not certify a vendor host's sandbox or transport behavior.
- During integrity investigations, preserve original evidence before attempting recovery. Never repair a failed security dependency by simply retrying the blocked operation.
- `plugness doctor --json` reports whether test support or failpoints are enabled and shows the last observed Trail write health. Production bundles disable fault injection; in test builds only, a private `failpoints.json` in the runtime home can arm named faults.

## Next Steps

- Unified operations and recovery handbook: [Operations, Handover & Recovery Guide](../en/operations.md)
- Complete command and schema lookup: [CLI & Schema Reference](../reference/cli-and-schema.md)
