# SC-knowledge-fts
 · Y+O · M5
- *Intent.* Knowledge sources, chunking, and keyword search parameters pinned to an index version.
- *Exercises.* KIX. FR-KIX-01, FR-KIX-02, DR-KIX-02, DR-KIX-07, CHK-6024.
- *Input.* `Knowledge/docs`: `sources [{id: s1, paths: ["docs/**/*.md"], exclude: ["docs/drafts/**"]}]`, `chunking {strategy: headings, max_lines: 40, overlap_lines: 5}`, `search {mode: keyword, top_k: 5, min_score: 100}`; Blueprint `knowledge: docs`.
- *Expected.* As written; `mode: vector` in a variant without `backends.index.extension` gives PLG-6024 (`expected.diagnostics.vector.json`).

