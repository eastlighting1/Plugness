# SC-policy-path-url-arg
 · Y+O · M2
- *Intent.* All condition forms in one Policy: `path` (`within`, `glob`), `url` (`host`, `scheme`), `arg` (pointer plus operator), and the combinators `all`, `any`, `not`.
- *Exercises.* POL. FR-POL-02, DR-POL-12, DR-POL-13, RS-POLICY-13 to 26, FR-YML-13.
- *Input.* Rules: `Write` with `path.within: workcell` allow; `Write` with `path.glob: ["**/.env*"]` deny; `WebFetch` with `url.host.in: [docs.example.com]` allow; `connector call` with `arg {pointer: /table, equals: orders}` allow; `Bash` with `all: [argv [curl, "**"], not: {url: {host: {equals: docs.example.com}}}]` deny.
- *Expected.* Condition objects with exactly one key per node (RS-POLICY-08); globs and lists in canonical form; no string expression language.

