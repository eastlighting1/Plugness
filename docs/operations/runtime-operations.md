# Runtime Operations Guide

> Languages: **English** | [한국어](../ko/operations.md) | [简体中文](../zh-CN/operations.md) | Also see [Unified Operations Guide (EN)](../en/operations.md)

Run commands from the project directory, or pass `--root`. Use `--domain` where the project has more than one Domain. `--json` returns the shared operation envelope used by IPC and the language bindings.

## Knowledge versions

Declare a `Knowledge` resource in `.plugness/knowledge/*.yaml`. Source patterns are relative to the project. For example:

```yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: manuals}
spec:
  sources:
    - id: manuals
      paths: ["docs/**/*.md"]
```

Build with `plugness knowledge build manuals`. Search with `plugness knowledge search "deployment" -k 5`. `--index-version VERSION` selects an existing version for an operator query. A running session retains its pinned version; rebuilding does not replace that session's index. A missing or failed index is an error, not an empty successful result. Retrieved data goes through the session's Input Shield before reaching an agent.

## Metrics and alarms

`plugness watch --name plugness.queue.length --window 15m` reads metrics and alarm states. Repeat `--name` to select multiple metrics. The daemon runs Watch independently of request workers. OTLP is opt-in through a Watch resource; export failure retains buffered samples and does not change a security decision. Alarm configuration must use the metric names accepted by the frozen Watch schema; the runtime maps those aliases to the fixed metric catalog.

Configured alarms and export run from the active applied snapshot. Merely building a Knowledge index or reading configuration does not activate a Watch. Before host apply is available, `watch` can read stored observations but does not activate the authored alarm/export settings.

## Network and connectors

An Egress resource is referenced by `Blueprint.spec.egress`. Web access must also be enabled by `web: on`. Session startup owns the loopback proxy and gives its credentials only to the host launch environment. Direct native-host bypass resistance still requires the measured host sandbox level; an HTTP proxy alone is not evidence of OS isolation.

Connector tools are declared in Connector resources and granted by their exact `Blueprint.spec.tools` names, `<connector>.<tool>`. There is no `Blueprint.spec.connectors` field. The gateway validates the pinned tool schema, applies Policy and current Live restrictions, executes the fixed template and filters the result before Input Shield delivery. Never replace fixed endpoint/query declarations with free URL or SQL input.

Write calls use idempotency keys. If omitted, the framework durably generates one from the Domain, task, tool, input digest and call sequence. An identical generated-key call reuses its allocation to protect a lost-response retry; an intentionally separate identical write needs a different explicit key. If execution may have happened but its result is uncertain, the task enters reconciliation. Do not issue another write with a new key merely to bypass reconciliation. A declared status query resolves the outcome; an unresolved approval deadline ends the task as `failed(unreconciled)` even without another client call.

## Credentials and delivery

Blueprint `secrets` maps connector names to `secret://name` references. Secret values are resolved by the Broker for the call and masked in returned/audited data. File-backed secret storage must be private and outside agent workcells/shared storage. An unavailable secret fails the call; the Broker does not fall back to another source.

Output Shield checks occur before artifact delivery. A scanner error, secret/PII finding or a disallowed changed path blocks delivery. A schema-valid output alone does not authorize delivery. Input classifier errors similarly block the input instead of granting access.

## Verification and recovery

Run `plugness backend test index`, `metrics`, `secret` and `scanner` to execute the shipped default adapter suites in isolated scratch storage. These tests exercise the adapters; they do not certify a vendor host's sandbox, hook-result replacement or MCP transport behavior.

Use `plugness trail verify --domain DOMAIN` when investigating integrity, and preserve the original evidence before recovery. Follow the acceptance ledger for platform-specific test results and unresolved host measurements. Repeating a failed security operation cannot substitute for repairing the failed dependency.

`doctor --json` reports whether the binary enables test support/failpoints and the last observed Trail write health. A successful past write is not a current disk-writability guarantee. Production bundles disable fault injection. In a test build only, a private `failpoints.json` in the selected runtime home arms a named fault; see the M5 boundary ledger for the implemented points and exact executed fault evidence.
