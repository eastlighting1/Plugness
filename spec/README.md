# spec

도구와 구현이 직접 읽는 기계 판독 계약입니다. 사람용 상세 설명은 [docs/design/](../docs/design/)에 있습니다.

| 폴더 | 내용 | 생성 및 검증 방법 |
| --- | --- | --- |
| `ir/` | IR JSON Schema | `cargo run -p plugness-ir --example export-schema`로 생성하며, `-- --check`로 일치를 확인합니다. |
| `api/` | 연산 목록, MCP 도구, 파라미터 카탈로그·바인딩 | 직접 편집합니다. `tools/spec/operation-contract.mjs`와 `tools/spec/parameters.mjs`가 검사하고 Rust 코드를 생성합니다. |
| `errors/` | 오류 코드 카탈로그 | 직접 편집합니다. `tools/spec/contracts.mjs`가 Rust 코드(`plugness-types`의 `errors/generated.rs`)를 생성합니다. |
| `reports/` | 검증 보고서(VT report) 스키마 | 직접 편집합니다. |

프런트엔드 전용 스키마는 각 저장소에서 관리합니다.
- YAML 작성 스키마 : [Plugness-IaC `spec/yaml/`](https://github.com/eastlighting1/Plugness-IaC/tree/main/spec/yaml)
- Ontology 작성 스키마·SHACL·어휘 : [Plugness-Onto `spec/onto/`](https://github.com/eastlighting1/Plugness-Onto/tree/main/spec/onto)

생성된 파일은 손으로 직접 고치지 않습니다. 원본을 수정한 뒤 생성기를 다시 실행하세요.
