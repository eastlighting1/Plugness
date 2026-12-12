# Applied record host merge

`applied_merge::merge` is the pure IF-HOST-54 record update after a selected
host's complete managed-file update. It replaces that host's manifest version
and file inventory, preserves every other host record exactly, and sets the
global snapshot ID to the latest apply's snapshot. It supplies no timestamp,
session ID, or task state. Repeating the same merge yields identical encoded
bytes.

The previous typed record is validated through `applied_record::encode` and
`parse`; malformed metadata and non-normalized previous file order are rejected
even if the affected host is being replaced. The new inventory is sorted and
validated through the same codec. Unknown hosts, empty/NUL versions, duplicate
paths and invalid kind-specific metadata fail. No input is mutated.

Selected-host inventory replacement does not remove files or clean obsolete
managed parts. The caller must complete any required cleanup before committing
this record; this function is not authorization to discard ownership or write
files. On a partial write failure, retain the previous record instead of
publishing the proposed merge. Other-host block snapshot lines remain unchanged
and may consequently report stale against a newer active snapshot.
