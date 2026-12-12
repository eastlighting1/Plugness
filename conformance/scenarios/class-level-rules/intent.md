# SC-class-level-rules
 · O (source), Y (expanded source) · M6
- *Intent.* A rule on a class of tools ("every secret-bearing tool is denied") is grounded into concrete rules per Blueprint. The YAML source is the expanded rule, so both give one IR.
- *Exercises.* POL. FR-ONT-09, FR-ONT-08, FR-CNV-03.
- *Input.* O: tools `Read`, `Bash`, `SendEmail` with `SendEmail a plg:SecretBearingTool`; class rule `no-secret-tools` with `plg:appliesTo plg:SecretBearingTool` and `plg:decide plg:Deny`; Blueprint `coder` using the three tools. Y: the single rule `no-secret-tools@SendEmail` for `SendEmail` in `Policy/coder-policy`.
- *Expected.* The IR has the rule `no-secret-tools@SendEmail` (`tool: SendEmail`, `decide: deny`) in the Policy of `coder`; adding a fourth secret-bearing tool to the O source adds a rule (variant file); the O origin of the rule carries a `derivation` with the rule ID and premises.

