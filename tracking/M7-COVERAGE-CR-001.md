# CR-M7-001: PHI-099 terminology and inspection precision

Status: wording correction implemented 2026-12-03 under the user instruction to resolve remaining internal work; verification deferred.
Scope: terminology only; no protocol member, runtime authority, requirement identifier or TC-PHI-099 pass criterion changed. Requirement/traceability hash refresh is handled by the baseline tooling owner.

The exact TC-PHI-099 grep produces seven rows. Three use `host` for a DNS name and are genuine terminology defects; four describe the host program and are false positives of the line-level grep. No runtime authority behavior changes are proposed.

| Location in A1-components-space-boundary.md | Proposed exact prose change |
| --- | --- |
| DR-WEB-02 line197 | `an Egress allow list with one host` → `an Egress allow list with one host name` |
| DR-WEB-07 line202 | `the URL host against` → `the URL host name against`; `when the host is not listed` → `when the host name is not listed` |
| DR-EGR-04 line224 | `A request to a host that is not on the allow list` → `A request to a host name that is not on the allow list` |

DR-EGR-05 line225 (`proxy is outside the host`), DR-PCN-05 line255, DR-LNK-04 line286 (`outside the host`), DR-CRB-02 line468 (`host process environment`) use host-program semantics. Update TC-PHI-099 to accept manual review of such false positives instead of requiring raw zero hits, or restrict the grep to the requirement and verification prose that refers to network names. Preserve protocol member `host` and wire/API identifiers verbatim.

Evidence: M7-COVERAGE-terminology.json records every raw hit, source SHA-256, and the two passing independent terminology inspections PHI109/110. This issue is a failed P3 documentation criterion, not a missing external runtime prerequisite. No accepted CR or passing99 verdict is fabricated.

Implementation decision: apply all three DNS-name corrections and make the four existing host-program uses explicit (`outside the host program`, `host program environment`). This removes lexical ambiguity while preserving the original zero-hit criterion; no false-positive whitelist or weakened test is needed. The checker has not been run after these edits. Earlier failed evidence remains historical and no passing PHI-099 verdict is asserted.
