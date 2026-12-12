# SC-err-load-outside-root
 · Y+O · M1 / M1b · PLG-1002
- *Intent.* A reference that resolves outside the project root is refused, including through a link or junction.
- *Exercises.* RBL. FR-YML-04, FR-ONT-02, NFR-SEC-03, DR-RBL-02.
- *Input.* Y: `include: ["../shared/policy.yaml"]`. O: a local catalog entry that maps an import IRI to `../shared/policy.ttl`. A third file is a directory link whose target is outside the root (created by the test at runtime).
- *Expected.* PLG-1002 for the first two; PLG-1006 for the link case (Y).

