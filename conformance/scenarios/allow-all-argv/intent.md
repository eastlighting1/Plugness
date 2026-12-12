# SC-allow-all-argv
 · PLG-6004 (warning)
- *Intent.* An allow rule for a shell tool with an all-wildcard `argv` accepts every parsed command.
- *Exercises.* POL. CHK-6004, FR-IR-08.
- *Input.* `allow Bash argv ["**"]`.
- *Expected.* PLG-6004 warning; IR produced.

