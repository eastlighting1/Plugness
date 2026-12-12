# Git-mode Workcell population

WBS 3.6.1.2 (Workcell), principally DR-WCL-02 / FR-WCL-02:
`workcell_git::populate` consumes a fresh `EmptyWorkcell`, an explicit source
repository, base reference, trusted Git runner and empty protected hooks
directory. Success returns a retained Workcell binding and the resolved
40-character lowercase SHA-1 commit. This is a setup primitive, not completion
of WBS 3.6.1.2 or session-start orchestration (3.7.1). Session Volume integration
(3.6.4.2), Brief consumption and persisted Fingerprint/session metadata remain
separate work.

The implementation requires Git major version 2, at least 2.45.1, a SHA-1
repository and the actual repository top-level source. Source, common Git
directory and destination ancestry use native directory bindings. The common
configuration file is held read-only without write/delete sharing while setup
runs. Local includes, filter configuration, worktree-specific configuration,
sparse checkout and partial-clone/promisor configuration are rejected. These
are conservative implementation restrictions, not a claim that all ordinary
Git repositories are supported.

Every setup command disables replacement objects, hooks (by an actually empty
protected directory), fsmonitor, untracked cache and submodule recursion. Git
protocol access is disabled. The runner clears inherited environment variables
except a small OS execution allowlist, disables system/global configuration,
terminal prompts and lazy fetching, and does not inherit Git repository or
configuration overrides. Git's NTFS/HFS protections remain enabled. The explicit
executable path is canonicalized, but its bytes and installation are not pinned;
the caller must select a trusted Git installation and OS execution environment.

The base is resolved using `rev-parse --verify --end-of-options <ref>^{commit}`.
Subsequent operations use that resolved ID, with replacement objects disabled.
A bounded NUL-delimited `ls-tree` preflight admits only regular blob modes
100644/100755 and portable UTF-8 path segments. Symlinks, submodules and metadata
aliases are refused. Setup uses detached `worktree add --no-checkout` followed
by verification of the pinned `.git` marker and administrative `gitdir` backlink.
File names and directory prefixes are capped at 100,000 references and compared
with Windows ordinal case-insensitive semantics; aliases and file/directory
collisions are refused before checkout. Setup then proceeds
with an explicit checkout with submodule recursion disabled. Success additionally
checks destination identity, exact HEAD and a clean porcelain status. Git's
ordinary checkout conversions can apply; this is not a raw-blob byte-copy API.

Windows native handles keep verbatim paths. Git for Windows misinterprets a
verbatim destination in the `worktree add` argument as `//?/...`, so that CLI
argument uses an absolute drive path while `core.longpaths=true` enables Git's
internal handling. This is an explicit native-handle/CLI distinction relevant
to DR-WCL-09, not a blanket claim that all path operations accept the same
spelling. Git for Windows setup has an additional path-length limit despite that option;
unsupported long destination roots must be rejected before Git mutation.
This leaves the Git-mode portion of DR-WCL-09 unmet. Native copy-mode long paths
are separately supported. This is independent of source
repository discovery: source discovery still uses Git `-C`, and a source over
260 characters is not established by a long-destination test. No Linux native
support is claimed by the Windows integration fixtures.

The caller supplies a positive total setup budget of at most 60 seconds. Each
process captures at most 16 MiB per output stream; stderr is counted and discarded
rather than exposed through diagnostics. The supervisor can add up to 250 ms of
direct-child cleanup polling after its deadline. OS spawn/kill calls themselves
are synchronous. Only the direct child is killed/reaped; descendant termination
is not guaranteed. At most sixteen pipe readers can remain active globally;
a reader blocked on an inherited descendant pipe retains its permit. These
bounds do not impose a checkout disk-byte quota or a sandbox on Git.

On failure, no `GitWorkcell` is returned. The destination and any Git worktree
administration already created are retained. No force removal, implicit reuse,
copy fallback, cleanup or retry occurs. Diff-before-delete (DR-WCL-04/10),
resume, terminal cleanup, source mutation isolation from privileged writers and
session admission are not implemented by this function. Protected directory
handles do not revoke pre-existing handles or defend against the same OS user's
privileged manipulation of repository internals.

Real isolated Windows Git fixtures cover HEAD and a prior branch, hook and
fsmonitor suppression, invalid references, nonempty target preservation,
filter refusal, symlink/gitlink tree rejection and replacement-reference
isolation. A separate greater-than-260-character destination regression requires an explicit
unsupported error and no destination or Git administrative mutation. Tests never operate on the user's repository and do not start a host
or claim session readiness.

