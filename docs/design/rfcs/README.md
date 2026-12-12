# Contract change procedure

The normative baseline is `../SRS.md` and `../SRS-Annexes/`. Implementation does not silently amend it.

For any IR or protocol change (NFR-DC-04), add a numbered proposal here containing: motivation; current and proposed behavior; version compatibility; affected requirement IDs and conformance scenarios; changes needed in both frontends and the core; migration; verification; and decision status. New spec fields start optional. Record architect/project-owner decisions explicitly; an implementation commit is not an owner approval.

After acceptance, update the affected specifications, regenerate the baseline inventory, and update tests and compatibility data together. A reversal is a new decision record. Gate failures follow the documented closure plans before a change request is raised.
