# SC-err-yaml-forbidden--merge
 · Y · M1 · PLG-2002, 2003, 2004
- *Intent.* YAML aliases, tags, and merge keys are rejected; they allow code-like reuse and expansion attacks.
- *Exercises.* RBL. FR-YML-01, DR-RBL-02, ADR-009.
- *Input.* Three files: `&a`/`*a` alias; `!!python/object` tag; `<<: *base` merge key.
- *Expected.* PLG-2002, PLG-2003, PLG-2004 (all three reported, IR-53).

