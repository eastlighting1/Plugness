# SC-err-remote-import--remote-use
 · O · M1b · PLG-1401
- *Intent.* No remote import is ever followed.
- *Exercises.* RBL. FR-ONT-02, CON-4, NFR-SEC-03.
- *Input.* Turtle with `owl:imports <https://example.org/vocab>` and a JSON-LD `@context` URL; a second import IRI that is not in the catalog.
- *Expected.* PLG-1401 (twice) and PLG-1402. The no-network job (VT-STR-05) shows zero connection attempts.

