# Workcell path binding

WBS 3.6.1.2, DR-WCL-01/06/09: `WorkcellRoot::open` binds an existing
project and configured relative ProjectPath root. The root must not be `.` and
must exist. Native directory binding opens each ancestor from the local drive
root without following reparse points, verifies that it is a directory and
retains handles that deny rename/delete. Its canonical path keeps the Windows
long-path prefix; policy display strings are not used for filesystem access.
All link/junction components are rejected, consistent with session step 6's
stricter setup requirement. UNC/device namespaces remain unsupported.

The Windows resolved root bound is 120 UTF-16 code units, excluding `\\?\`.
This conservative interpretation is explicit because the provisional spec says
characters without defining the counting unit. The ProjectPath's separate
240-character lexical limit remains unchanged. Descendant operations use the
long-path prefix; actual file access beyond 260 characters is tested.

`task_path` validates Domain and TaskId as individual portable path segments,
then forms `{root}/{domain}/{task}`. TaskId keeps the interface's ASCII
alphanumeric/`._:-` shape and 128-character limit before portable filesystem
restrictions: for example colon is valid in the interface's opaque TaskId but
cannot become a Workcell path. Domain `con` also fails its additional path check
despite being a valid DomainId. No directories or database records are created.
The returned path is a plan, not proof of filesystem identity.

`create_empty` adds a separate mutation boundary. It validates both segments
before any creation, then creates or verifies a protected Domain directory and
exclusively creates a fresh task directory. Windows creation supplies a protected
DACL with inheritable full-control ACEs for the current user and SYSTEM, and
verifies owner/security on the retained final directory handle before returning.
Existing broad-ACL directories are not repaired or trusted. A Domain-creation
race reopens and verifies the winner; an existing task always fails without
overwriting it. This is a protected empty reservation, not a populated Workcell
or proof that its mode/base commit allows resume.

The configured Workcell root must still exist. A failed post-create verification
can leave a newly created empty directory; a failed task creation can leave its
new Domain parent. Drop releases handles without deleting files. Neither error
cleanup nor terminal cleanup is allowed to delete an unverified path or bypass
the future diff-publication requirement. Host-created descendants inherit the
Workcell ACL in ordinary creation; same-user software can change permissions,
so this is not isolation from the same OS identity.

`bind_existing` acquires independent ancestor handles for the actual directory
and checks containment. The resulting BoundWorkcell retains those guards even
if WorkcellRoot is dropped. This proves only an existing directory location;
it does not establish task ownership, base commit, mode, permissions, or resume
eligibility. DirectoryBinding deliberately does not apply the operator-token
PrivateDirectory ACL policy to ordinary repositories. Same-user privileged
changes and pre-existing incompatible handles remain outside this handle-pin
guarantee. Guard sharing may constrain later git/copy/cleanup directory operations
and must be tested with those implementations before session integration.

Native tests cover ordinary directory handles and rename lifetime, malformed
paths, long paths, and rejection of final/ancestor junctions. Core tests cover
portable segments, 128/129 TaskId boundaries, no creation on success/failure,
120/121 root boundaries, retained handles and real long-path reads. Junction
creation was tested in an approved unrestricted run; ordinary tests run in the
sandbox. Short core fixtures are exclusively created under Implement because
the sandbox's temporary directory already exceeds the 120-unit root bound.

Creation regressions additionally inspect the actual owner, protected DACL and
inherited file permissions through Windows ACL APIs. Existing content survives
duplicate creation, invalid names create nothing, and broad existing Domain
ACLs are refused without repair. A barrier-controlled two-thread reservation
race yields exactly one fresh task and one AlreadyExists error; the winner's
marker and directory remain after all reservation handles are dropped.

An explicit copy-mode population primitive now consumes an EmptyWorkcell and
returns a captured content manifest on success; see `workcell-copy.md`.

Still pending: configured Workcell root creation, git worktree/copy selection,
resolved base commit, copy-time snapshot,
Fingerprints/session records, retry reuse verification, diff publication before
deletion, and a reconciled complete exposure registry. A list of these known
bindings cannot yet be presented to the daemon launcher as proof of ALL exposed
Workcells. Linux DirectoryBinding returns Unsupported. Full WBS 3.6.1.2 is not
complete.
