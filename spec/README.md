# spec

사람이 아니라 도구와 구현이 읽는 기계 판독 계약입니다. 사람이 읽는 설명은 [docs/design/](../docs/design/)에 있습니다.

| 폴더 | 내용 | 만드는 곳 |
| --- | --- | --- |
| `ir/` | IR JSON Schema | `cargo run -p plugness-ir --example export-schema`가 생성한다. `-- --check`로 일치를 확인한다 |
| `yaml/` | YAML frontend 작성 스키마 | `cargo run -p iac-tools --example schema` |
| `onto/` | Ontology frontend 작성 스키마, `shapes/`(SHACL), `vocabulary/`(어휘 TTL) | 스키마는 `plugness-onto/tools/export-authoring-schemas.py`, shapes·vocabulary는 `plugness-onto/tools/generate-assets.py` |
| `api/` | 연산 목록, MCP 도구, 파라미터 카탈로그·바인딩 | 직접 편집. `tools/spec/operation-contract.mjs`, `tools/spec/parameters.mjs`가 검사하고 Rust 코드를 생성한다 |
| `errors/` | 오류 코드 카탈로그 | 직접 편집. `tools/spec/contracts.mjs`가 Rust 코드(`plugness-types`의 `errors/generated.rs`)를 생성한다 |
| `reports/` | 검증 보고서(VT report) 스키마 | 직접 편집 |

생성된 파일은 손으로 고치지 않습니다. 원본을 고치고 생성기를 다시 실행합니다.
