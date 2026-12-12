# Frontend search-directory policy

`frontend_paths::directories` constructs the ordered absolute directory list consumed by `frontend_discovery::installed`. It takes the caller's absolute working directory, a list of bundled installation directories, and an optional native `PATH` value. It does not read environment variables, change the process working directory, inspect the filesystem, or choose a package installation layout.

Bundled directories come first, followed by `PATH` entries in native order. Relative entries, including relative bundled directories, resolve against the supplied working directory. An explicitly empty `PATH` entry represents that directory; absent `PATH` contributes no entries. There is no additional implicit current-directory search. Native `std::env::split_paths` handles platform delimiters and Windows quoted entries without converting paths to UTF-8.

Exact duplicates under native `PathBuf` equality retain their first position. The function does not canonicalize, collapse parent-directory traversal, fold case, or merge filesystem aliases: those changes could alter symbolic-link traversal or behavior in case-sensitive directories. Nonexistent directories remain valid inputs and are handled during discovery. Windows drive-relative paths such as `C:bin` are rejected because resolving them would depend on hidden per-drive process state; root-relative paths such as `\bin` resolve using the explicit working-directory drive.

This is an implementation policy for discovery inputs, not an added SRS installation-layout requirement. Executable name, platform, lock identity and pre-execution hash checks remain owned by the existing frontend discovery/launch modules. Constructing a search path does not authorize execution.
