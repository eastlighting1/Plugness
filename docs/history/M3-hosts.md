# M3 host orchestration

The bundled `hosts/*.yaml` declarations are pinned to the audited installed
versions. They contain no measured support, model inventory, or invented Claude
settings recipe. `hosts/README.md` documents the evidence boundary.

`host_launcher` shares grammar/controlled-option checking, canonical executable
discovery, bounded version observation, version-range checks and binary hashes.
POSIX shims preserve argv with `exec`. Windows shims copy the core executable and
use a managed sibling descriptor to find the installed original core. Dispatch
requires the running shim, descriptor hash and installed core bytes to match;
missing, changed or recursive targets fail closed. This also restores the correct
installation directory for manifests and frontend locks.

`host_probe` keeps control observations in process memory only. Cache identity
includes host/version, binary hash, manifest/version/hash, configuration hash,
control and mechanism. It refuses elapsed/rollback time, failed side effects,
unconfirmed cleanup, model calls and nonloopback requests. A declaration without
an implemented trusted adapter remains `declared_only`. `HostEvidence` cannot be
loaded from JSON and additionally requires isolation, attachment and inventory
observations. Native fixture tests verify that a child which claims denial but
writes the forbidden effect is reported failed.

`host_doctor` separates executable version observations from declared controls.
Its measured API also checks current snapshot and source freshness. Session-file
discovery is bounded and uses an explicitly supplied versioned JSON pointer;
unmatched native identities can be recorded as `unmanaged_session` Trail events.
The report labels this detection, not prevention. Default real-host discovery and
operator-boundary measurements remain unavailable and are reported as such.

`config_ready` produces a private single-use plan using accepted configuration,
fresh process-local host evidence and deterministic managed-file proposals.
Source/extension, manifest, frontend lock/compiler and installed core observations
are sealed. Confirmed execution rechecks those observations, publishes checked
snapshot artifacts, and executes backup → files → applied record. Dry-run and
missing confirmation do not write. The integration test covers preserved user
bytes, repeat application without a new backup, and stale-manifest rejection.
Private-state backups use native exclusive publication, including after snapshot
creation has installed the Windows owner-only DACL.

`config_run` validates ordinary or embedded golden configuration and Brief before
reporting unavailable host measurements. Its measured entry uses the existing
session start, directive injection, bounded event loop and Check/Shield/Delivery
paths. Source and source-free golden executions share the same native fixture
test. Ordinary CLI inspection never starts a model without host measurements.

`codex_driver` starts the real app-server protocol under a Windows Job or Linux
process group, using explicit environment/argv and a managed Codex directory.
It initializes the protocol before requesting a trusted inventory observation.
There is no file-based inventory oracle or manifest-as-inventory shortcut. Missing
inventory blocks before thread/turn start. The M4 progress/approval owner remains
the only intended later execution path; the driver does not add an unrestricted
turn-start bypass. Linux descendants that deliberately escape the owned process
group remain outside the documented process-tree boundary.

Real authenticated host inventories, isolation and all 17 control probes are
external integration judgments. Synthetic adapter success does not certify G0.
