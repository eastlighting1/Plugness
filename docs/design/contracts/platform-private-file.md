# Native private-file boundary

WBS 3.9.1 / IF-IPC-09 requires creation-time protection of operator.token.
Ordinary atomic_file creates files with inherited permissions and therefore
cannot publish secrets safely by applying a restrictive ACL after writing.

Design exception: plugness-platform is a separate effectful crate. Existing
types, IR and core continue to inherit unsafe_code=forbid. The platform crate
defaults to unsafe_code=deny and allows FFI only in its Windows file and pipe modules, with
unsafe_op_in_unsafe_fn and undocumented_unsafe_blocks denied. Public APIs are
safe Rust. This explicit native boundary does not weaken the pure-crate
dependency allowlist or permit unsafe code in core. windows-sys is pinned to
0.61.2 (declared Rust 1.71); actual workspace MSRV testing remains outstanding.

The Windows primitive creates a new file exclusively using a current-user owner
and a protected DACL supplied in SECURITY_ATTRIBUTES at CreateFileW time.
CREATE_NEW has no overwrite/truncate fallback. Before any caller bytes are
written, the same returned handle must prove a disk, single-link non-reparse file and
the expected owner/protected DACL. Unsupported ACL semantics fail verification.
The safe API returns the verified File only after that check. Verification of
an existing File must inspect that handle, not reopen a path by name.
The creation API accepts explicit local drive paths only and rejects UNC/device/
verbatim namespaces, alternate streams, relative/dot paths, trailing dot/space
components and reserved DOS names before invoking Win32. This path profile is
an additional implementation restriction, not an ancestor authorization proof.

Native resource ownership must account for process token handles, descriptor
and string allocations from LocalAlloc/LocalFree APIs, aligned variable-length
TOKEN_USER storage, and SID pointers borrowed from that storage. Every FFI
block documents valid pointer/length/lifetime assumptions and transfers each
owned OS handle to exactly one RAII owner.

This primitive alone is not the operator-token publisher. PrivateDirectory now
pins/checks ancestors and creates/verifies private homes; operator_home adds
explicit exposed-project/Workcell checks. The standalone file functions still
require parent authorization by their caller. Protected replacement and strict
token reads now exist through operator_home/Authority. The standalone primitive does not claim a path-race
proof or defend against a malicious process with the same SID/administrator
rights. DACL checks by the current user are not a separate-user access test.
Unix mode/ownership handling remains required for the Linux release.

The prescribed default PLUGNESS_HOME is inside the project working tree, but
the token must be outside every exposed project/Workcell. A future publisher
must reject that collision and use an explicitly selected outside home; it must
not silently change the specified default or put the token in an exposed tree.
Token bytes must never pass through argv, environment, logs, Trail or errors.

API evidence: Microsoft documents creation-time security attributes and
CREATE_NEW/open behavior in [CreateFileW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew),
and handle-based owner/DACL retrieval in [GetSecurityInfo](https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-getsecurityinfo).
Sharing restrictions can block rename/delete opens; they do not by themselves
prove protection against ACL/reparse changes by a privileged or same-SID actor.
