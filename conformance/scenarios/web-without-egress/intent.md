# SC-web-without-egress
 · PLG-6010
- *Intent.* Web access needs an `Egress` reference; `web: on` without it is an error.
- *Exercises.* WEB, EGR. FR-WEB-02, CHK-6010, DR-WEB-04.
- *Input.* Blueprint `web: on` with no `egress`; a second Blueprint with `fence.net: egress` and no `egress`.
- *Expected.* Two PLG-6010 errors.

#### 4.3.4 Group D: Surface errors, limits, capability, and faults (stages 1xxx to 5xxx, 6xxx extras, 7xxx, 8xxx)

All scenarios of this group are `expect: diagnostics`. For stages 1 to 3 `compareLocation` is false; for 4 and later it is true. Where the code is owned by the core and arises from the IR, the scenario also runs from an IR fixture through the fake frontend (VT-SCN-04).

