# SC-multi-domain-monorepo
 · Y+O · M1 / M1b
- *Intent.* Two Domains in a monorepo with disjoint paths, a default Domain, and a Blueprint restricted to one Domain. Path forms are normalized.
- *Exercises.* DOM, WCL. FR-YML-18, FR-DOM-01, DR-DOM-07 to 09, IR N5.
- *Input.* `domains: [{id: web, paths: ["apps/web/"]}, {id: api, paths: ["./apps/api"]}]`, `default_domain: api`, Blueprint `api-dev` with `domains: [api]`.
- *Expected.* `domains` sorted by `id` (`api`, `web`); `paths` normalized to `apps/api` and `apps/web` (N5); `default_domain: api`; Blueprint `domains: [api]`.

