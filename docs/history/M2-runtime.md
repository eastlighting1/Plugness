# M2 single-session runtime

The M2 runtime is exposed by the `plugness-core` Rust library. The general
`plugness run` product command and the complete turn/delegation scheduler belong
to later WBS milestones. This document describes the implemented coordination
boundary; the acceptance ledger is `../tracking/M2-ACCEPTANCE.md`.

## Starting and finishing a session

1. `session_preflight::prepare` verifies the immutable snapshot, source freshness,
   Domain, Blueprint, runtime Brief and version-bound enforcement observations.
   Observations must come from trusted host probes. Test observations do not
   establish real host support.
2. `workcell_plan::resolve` selects copy or worktree and resolves the base commit.
   Pass an explicitly located and verified Git capability when available. Copy
   mode uses a local Git checkpoint repository with that capability; otherwise
   it uses a complete file manifest and content copies.
3. `session_lifecycle::start` binds the fingerprint, creates and claims the task,
   prepares the Workcell and session files, launches the supplied `Driver`, and
   admits `running` only after exact observed tool inventory comparison. Obtain
   the expected set from `session_lifecycle::expected_tools`; start and resume
   independently reject any caller-supplied set that differs from the pinned
   Project/Blueprint Tool Port, including its role-derived MCP grants.
4. `Running::wait_submission` handles bounded polling, lease heartbeat, host
   loss, cancellation and compaction reinjection. Its deadline is a caller wait
   bound. The owner remains responsible for stopping its driver on abandonment.
5. `session_finish::finish` checkpoints the Workcell, derives the handoff from
   committed records, captures the actual diff, evaluates Check then Shield,
   publishes immutable artifacts and applies the configured acceptance rule.
   A null Check never enables automatic acceptance. Repair and pending acceptance
   retain the Workcell.
6. `session_cleanup::cleanup` requires a terminal task and confirmed host-tree
   shutdown. It preserves failed/cancelled diagnostic diffs, verifies saved bytes
   against the actual diff, and only then removes the bound Workcell. An unsaved
   or changed diff prevents deletion and creates a cleanup failure record.

`session_step::checkpoint` is also available at intermediate step boundaries.
The first checkpoint failure is recorded as uncommitted; a second failure for
the same task is terminal. Checkpoint failure never deletes the Workcell.

## Resume and host attachment

Resume first selects the task's eligible stored session through
`Store::select_session_resume`. `session_resume_start::resume` rechecks the
selection atomically while claiming and restores the checkpoint tied to a
committed `step_end`. It never accepts the host's most recent session as a
substitute.

`session_headless::attach_prepared` creates an idempotent host-origin task from
verified immutable inputs. Claude hook bindings and the Codex session bridge
route decisions through committed audit records. An unregistered, stale or
unmeasured configuration fails closed. Production host capabilities must pass
their G0 measurements before being advertised as available.

## Configuration and verification

`backend::Timeouts::from_config` and `backend::Configured` apply backend deadlines;
decision deadlines must remain below the Project hook timeout. Artifact and
session retention read the defined `Project.spec.retention` fields. No private
configuration fields are added to the Project schema.

The five M2 default backends are Ledger, Trail, Artifact, Live and Cache. The
twelve backend interfaces exist, but later default adapters are not silently
substituted. Required unavailable broker, gateway, proxy or scanner services
refuse operation.

Tests use native child-process fake hosts and explicitly enabled test features.
They verify runtime behavior without claiming authenticated real Claude/Codex
enforcement. Production builds ignore the test clock override. Cross-platform
logs and separately deferred environmental gates are recorded in the acceptance
ledger.
