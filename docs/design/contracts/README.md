# Implementation Contracts Index

This directory contains component-level implementation contracts that bridge the normative [SRS](../SRS.md) and [SRS Annexes](../SRS-Annexes/00-conventions.md) with the Rust implementation. Machine-readable schemas and catalogs live in [`spec/`](../../../spec/README.md).

## Categories

- **Apply, Verification & Release**: `active-reference.md`, `applied-merge.md`, `applied-verify.md`, `apply-dependencies.md`, `apply-evidence.md`, `apply-lock.md`, `backup-record.md`, `config-applied.md`, `copy-baseline.md`, `managed-json.md`, `private-publication.md`, `release-order.md`, `vt-report.md`
- **Decision Pipeline & Policy**: `decision-configuration.md`, `decision-entry.md`, `decision-pipeline.md`, `pinned-decision.md`, `policy-condition.md`, `policy-paths.md`, `shell-command.md`, `tool-fence.md`, `tool-port.md`
- **Shields, Input/Output Gates & Approvals**: `approval.md`, `approval-lifecycle.md`, `approval-store.md`, `input-gate.md`, `input-shield.md`, `input-wait.md`, `output-check-runtime.md`, `turn-shield.md`, `turn-shield-binding-design.md`
- **Budget & Turn Lifecycle**: `attempt-completion.md`, `budget-accounting.md`, `budget-gate.md`, `budget-turn.md`, `budget-wait.md`, `no-progress.md`, `pinned-budget.md`, `task-turn-count.md`, `turn-configuration.md`, `turn-input.md`, `turn-plan.md`, `turn-progress-gates.md`, `usage-persistence.md`
- **Live Config**: `live-binding.md`, `live-capture.md`, `live-control.md`, `live-decision-inputs.md`, `live-document.md`, `live-history.md`, `live-merge.md`, `live-policy.md`, `live-preparation.md`, `live-schema.md`, `live-yaml.md`
- **Delegation, Orchestration & Runtime**: `delegation-stage.md`, `delegation-task-types.md`, `runtime-p2.md`, `scheduler-operations.md`, `serve-lifecycle.md`, `session-resume.md`, `resume-schema-migration.md`, `retention-policy.md`, `sqlite-schema.md`
- **Workcells & Platform**: `platform-private-file.md`, `windows-pipe.md`, `workcell-copy.md`, `workcell-git.md`, `workcell-paths.md`
- **IPC, Auth & Trail**: `ipc-approval.md`, `ipc-connection.md`, `ipc-handshake.md`, `ipc-runtime.md`, `operator-auth.md`, `operator-home.md`, `operator-lease.md`, `trail-mask.md`, `trail-record.md`
- **Frontends & Host Drivers**: `frontend-lock.md`, `frontend-search-path.md`, `host-executable.md`, `host-manifest.md`, `launcher-arguments.md`, `claude-*.md` (4 files), `codex-*.md` (15 files)
