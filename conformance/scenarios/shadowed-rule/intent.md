# SC-shadowed-rule
 · PLG-6003 (warning)
- *Intent.* A later rule that can never match because an earlier rule covers it is reported.
- *Exercises.* POL. FR-IR-08, CHK-6003 (decision procedure 7.3), DR-POL-15.
- *Input.* `r1 deny Bash` (no condition), `r2 allow Bash argv [ls]`.
- *Expected.* PLG-6003 warning for `r2` naming `r1`; the IR is still produced (`expect: ir+diagnostics`).

