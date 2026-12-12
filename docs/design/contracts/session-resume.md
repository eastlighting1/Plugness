# Session resume source selection

WBS 3.6.4.2 (Session Volume), DR-SVL-01 / FR-SVL-01:
`Store::select_session_resume(&mut self, domain, task_id)` performs a read-only
lookup of the Ledger-owned host session identity. It returns a `Selection`, not
permission to launch a host or an indication that resume has happened.

The task and attempts are read in one deferred read transaction. The Domain is
explicit and applied to every lookup. Only a `queued` task is accepted. Eligible
attempts have no `ended`, or have outcome `lost` or `aborted`; the latest eligible
attempt is selected by descending `started`. Equal latest timestamps produce
`AmbiguousLatest` because the requirements define no authoritative tie-breaker.
No attempt, or an empty session ID on the latest eligible attempt, produces
`MissingSession`. An older nonempty ID is never substituted for a missing or
invalid latest ID. Host "most recent session" lookup, environment-provided IDs
and caller-supplied host session IDs are not inputs.

Task, attempt and session IDs use Annex C's opaque ASCII `[A-Za-z0-9._:-]`
format of 1 through 128 characters. They are not resource `Name`s or filesystem
segments. The selected row must have a supported `claude` or `codex` host, a
valid prefixed SHA-256 fingerprint, positive contract versions, nonnegative
epoch and canonical-safe nonnegative timestamps. The ended/outcome pair and
`ended >= started` are checked. Invalid row evidence fails closed rather than
falling back to an older attempt.

`Selection` exposes domain, task ID, attempt ID, stored session ID, host, epoch,
attempt contract version, current task contract version, fingerprint and start
time. Errors distinguish Store/SQL failures, `InvalidTaskId`, `TaskNotFound`,
`NotQueued`, `MissingSession`, `AmbiguousLatest` and `InvalidRow`. These are library
results; this primitive does not implement a CLI/IPC error envelope.

DR-SVL-01 and TC-INF-017 require a queued task without a stored ID to remain
unchanged, with no host start and no Trail state transition; the eventual user
interface maps this refusal to PLG-9066 (`resume_no_session_id`), exit 3. A task
already claimed for resume follows a different orchestration path: RT-SES-24,
ADR-074 and TC-INT-230 require T19 `claimed -> failed`, reason `resume_failed`,
Trail reason `no_session_id` for a missing ID, and exit 7. This lookup rejects
claimed tasks and performs none of those mutations. It does not substitute
`setup_failed` for resume failures.

The interface specification conflict remains explicit. Annex C's `session.resume` table
and CLI synopsis admit session-ID input, whereas DR-SVL-01 requires task-ID
lookup; this API follows the latter and accepts only a task ID.

Schema 2 resolves the separate historical-index conflict using the explicit
resume semantics of RT-SES-24, as recorded in
[the resume schema migration decision](resume-schema-migration.md). Migration
0001 is preserved. Migration 0002 replaces unconditional uniqueness of
`(domain, session_id)` with uniqueness where `ended IS NULL`. Closed history can
therefore coexist with a new active attempt for the same task and host. A
stored session cannot be reassigned to another task or host in the same Domain;
different Domains remain independent. Before-write triggers reject identity
updates and conflicting INSERT/UPDATE OR REPLACE operations before they can
delete existing history. Ordinary ended/outcome changes remain possible; this
does not itself authorize a Ledger state transition.

Writable opens migrate database/ledger version 1 to 2 in one IMMEDIATE
transaction, while Trail remains version 1. Supported read-only version-1 and
version-2 opens do not migrate. Mixed/future version tuples fail closed. Failed
migration retains the previous index, data and versions. This removes the
storage obstruction to repeated host-session attempts; it does not implement
the attempt-creation or host-resume procedure.

No host resume, new attempt, task claim, lease acquisition, epoch update,
checkpoint restoration, Workcell verification, pinned configuration reload,
Ledger mutation or Trail write is performed. Selection can become stale after
the read transaction ends; later admission must revalidate under its own
transaction/claim rules. WBS 3.6.4.2 and session orchestration WBS 3.7.1 remain
incomplete until those integration and lifecycle requirements are implemented.
