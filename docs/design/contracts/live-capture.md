# Live byte capture

WBS 3.5.1 / RT-DAT-10 and Live read protocol E 4.10 foundation.

`core::live_capture::capture` reads the selected Domain file, session file and project history twice per pass, retrying the complete capture at most three times. It returns only equal byte captures; persistent I/O or instability fails. Missing paths remain absent and no directories or files are created. Per-file limits are 1 MiB for scope files and 16 MiB for history (implementation resource limits). Existing symlinks/reparse points below the authorized canonical project root are rejected. Windows standard file opens allow read/write/delete sharing.

This is an uncached byte reader, not a validated effective Live view. It does not implement the size/mtime/revision cache, Live Schema validation, history recovery, approval checks, merge semantics, permissions setup or decision wiring. Consumers must validate all captured artifacts together before applying them. Equal captures plus a conforming monotonic writer support consistency checks; this is not a transaction and cannot protect against hostile ABA replacement or filesystem path races. Revision-history consistency remains a separate required check.

Tests exercise whole-capture retry, three-pass exhaustion, transient/persistent I/O errors, absent store without creation, actual scope reads and resource limits.

`live_inspection::inspect` combines the captured bytes with the restricted YAML decoder, envelope decoder and canonical history decoder. Present scope files must match their latest history revision and values hash; missing files require no prior scope entry or a latest removal tombstone. Files ahead of global history produce `RecoveryRequired`, leaving RT-REC-08 to a future recovery coordinator rather than prematurely calling them corrupt. The returned inspection remains explicitly ineligible as an effective Live view: snapshot-bound field existence, mutability, types, approvals and merge evaluation are still required. No decision-runtime wiring is supplied by this batch.

`Inspection::controls` decodes both captured scopes through the reserved-control parser before selecting effective controls. A shadowed malformed Domain control is still rejected. Steering revisions cannot exceed their containing scope file revision. Domain stop remains effective despite a false session flag. Class controls remain pending and no host action is executed. Resource-schema validation and approval authorization remain separate prerequisites for a complete runtime Live view.
