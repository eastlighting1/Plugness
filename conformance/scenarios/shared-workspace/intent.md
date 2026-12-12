# SC-shared-workspace
 · Y+O · M4
- *Intent.* A shared area that is read-only for all agents, with one write sub-directory per agent and an append-only notes file.
- *Exercises.* SWS. FR-SWS-01, DR-SWS-01 to 04, RS-BLUEPRINT-27 to 30.
- *Input.* Blueprints `coder` and `reviewer` with `shared {path: shared, write_subdir: <default>, notes: notes.md}`.
- *Expected.* `write_subdir` defaults to the Blueprint name; `notes` is one path segment.

