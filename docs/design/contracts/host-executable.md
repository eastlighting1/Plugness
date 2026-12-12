# Host executable discovery

`host_executable::find` implements the discovery boundary of IF-HOST-39.
The caller supplies the host (`claude` or `codex`), ordered absolute PATH
directories, and an existing absolute shim directory. It does not read process
environment variables, invoke a shell, execute a host, or change files.

The shim directory is canonicalized and excluded. Repeated canonical directories
are visited once. Missing directories/candidates are skipped; other I/O failures
are explicit. Existing non-directory search entries are errors. Candidates must
resolve to regular files outside the canonical shim directory. This also skips
symlink aliases pointing back into the shim directory. Windows searches the
exact `.exe` name only, without PATHEXT wrappers; Unix requires an executable
permission bit. The first usable resolved path wins.

Executable format, host version and required guarantees are not proved by
discovery. The launcher must still perform IF-HOST-40/42 checks and may never
execute the returned path unwrapped. The caller must address changes between
discovery and launch. Canonical path comparison does not detect hard-link aliases
outside the shim directory or establish resistance to hostile concurrent swaps.

Windows tests cover ordinary search order, shim exclusion, canonical `.` aliases,
missing candidates, invalid inputs and nonregular candidates without launching
fixture bytes. Unix-only tests additionally cover symlink aliases and executable
permission checks; they require Linux verification separately.
