# SC-err-unknown-key
 · Y+O · M1 / M1b · PLG-3104
- *Intent.* An unknown key is an error with a did-you-mean hint; the Policy has no `default` member.
- *Exercises.* RBL, POL. FR-YML-07, FR-POL-01, FR-IR-02.
- *Input.* Blueprint with `tols: [Read]`; Policy with `default: allow`. O: an unknown `plg:` term in a property position.
- *Expected.* Two PLG-3104 errors; the Y hint for the first names `tools`.

