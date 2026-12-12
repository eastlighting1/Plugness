# Protected operator home

WBS 3.9.1 / IF-IPC-09: operator_home::Home requires an explicit absolute
home path, the project path and every native Workcell root from the trusted
launcher. It canonicalizes the supplied existing roots and checks containment
using Windows Unicode ordinal case-insensitive component comparison. A home
inside the project or any supplied Workcell is refused; unreadable/missing roots
fail rather than being ignored. Creating a final directory performs the
exposure check before creation and again while its native handles are held.
No implicit home default or fallback is selected.

The native PrivateDirectory capability opens ancestors in parent-first order
from the local drive root and retains their handles. It rejects reparse and
non-directory/non-disk components. Final directory creation uses protected
current-user owner/DACL before any child bytes; opening an existing home
requires the same ACL. Single child names only are accepted. Child creation
uses the already verified private-file primitive; reads open without following
the final reparse point and verify the same file handle before returning it.

An integration test exposed that FILE_READ_ATTRIBUTES alone did not make
Windows sharing restrictions prevent rename. Directory handles now also
request FILE_LIST_DIRECTORY. Ancestors use FILE_SHARE_READ only; the final
verified private home also shares WRITE so Windows can perform child rename,
but never shares DELETE. Its current-SID-only DACL controls other-user writes.
Tests verify both the
home and an ancestor cannot be renamed while held and can be renamed after
drop. Metadata-only opens must not replace these handles. A denied ancestor
read/list open fails closed instead of weakening protection.

Home exposes only fixed operator.token creation/opening, not arbitrary child
paths. It retains the native capability; callers must retain Home while using
the location. Authority::publish retains Home while publishing and rotating
tokens. read_token enforces the exact 64-byte lowercase-hex format and refuses
trailing newline/data, truncation and malformed encoding.

Limits: supplied exposure roots must be complete and stable trusted runtime
context, including host mount mappings. Canonical path observations do not
discover hidden aliases or unreported exposures. Same-SID/admin processes and
pre-existing privileged handles remain outside the demonstrated isolation
claim. Unix is still unsupported by the native capability. Separate-user
access tests and real daemon token lifecycle remain pending.

The junction test needs junction-creation permission. It is explicitly ignored
in the sandbox default run and has separately passed with:
`cargo test -p plugness-platform --test private_directory junction -- --ignored`.
The ordinary tests must not silently pass when junction fixture creation fails.
