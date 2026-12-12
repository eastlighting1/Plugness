# Private token replacement

PrivateDirectory::replace_file validates a single child name and verifies an
existing target's same-handle owner/DACL and regular single-link file type.
It creates an exclusive unique stage with protected current-user permissions
and DELETE access, verifies it before writing, writes the complete bytes and
syncs them, then uses SetFileInformationByHandle(FileRenameInfo) on that stage
handle to replace the target. The source stage's security remains attached to
the renamed file. Parent handles and the private directory capability remain
held throughout; no generic atomic_file helper is used.

The variable-length rename structure uses aligned zeroed storage and individual
field writes so padding remains initialized. The allocation and UTF-16 copy
include a terminating NUL, while FileNameLength excludes it. Integration testing
found suffix corruption when the terminator was omitted; regression tests vary
Unicode/ASCII filename lengths across every allocation-alignment boundary and
check the actual directory entry names, not only the API's success result.

Rename is the last fallible operation. Successful rename returns success with
no later verification/sync failure that could misleadingly report an uncommitted
publication. Authority rotation can therefore replace its in-memory generation
only after successful file publication. A failed rename never resets or changes
the old authority. This is atomic namespace visibility, not a power-loss
durability guarantee for the directory entry.

Failure cleanup marks the exact stage handle for deletion using
FileDispositionInfo. Cleanup is best-effort: a cleanup failure can leave a
protected stage containing the unpublished token. The old target remains the
published token; startup housekeeping must not mistake a stage for authority.
No token bytes appear in stage names or error messages.

The final private directory shares WRITE (but not DELETE), required by the
Windows child rename implementation. Ancestors remain READ-only sharing.
Other-user write prevention on the final directory is provided by its verified
current-SID-only protected DACL. Existing target verification releases its read
handle before replace because that handle otherwise blocks deletion. This is
not a guarantee against same-SID/admin races or pre-existing privileged handles.

Native tests cover initial publication, replacement retaining private ACL,
unsafe target refusal, locked-target preservation and no stage residue on the
tested failure path. Core tests cover file-to-authentication, fresh restart,
rotation invalidation and failed rotation preserving both disk and capabilities.
Authority publication now claims an exclusive daemon.lock first. Physical
endpoint startup and Linux equivalents remain pending.
