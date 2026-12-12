# conformance

구현이 바뀌어도 유지되는 정답 모음입니다. 각 벡터와 시나리오는 입력과 기대 결과를 함께 담고 있으며, 이 저장소의 구현뿐 아니라 다른 구현도 같은 자료로 자기 구현을 검사할 수 있습니다.

| 폴더 | 내용 | 실행 |
| --- | --- | --- |
| [core/](core/README.md) | core 계약 벡터(canonical JSON, decision, ledger, live, reader, hook 등). `MANIFEST.json`과 `m0-manifest.json`이 바이트를 고정한다 | `tools/conformance/conformance-cross.mjs`, `tools/conformance/m0-conformance.mjs` |
| `scenarios/` | 두 frontend가 공유하는 시나리오(`scenario.json` 기준) | `crates/plugness-frontend-onto`의 parity 예제, `plugness-onto/tools/run-parity-corpus.py` |
| [yaml/](yaml/README.md) | YAML frontend 시나리오와 잘못된 입력 corpus | `crates/iac-rules`, `crates/iac-protocol`의 테스트 |
| `onto/` | Ontology frontend 시나리오와 필드 corpus | `crates/onto-project`, `crates/plugness-frontend-onto`의 테스트 |

벡터를 고칠 때의 규칙은 [CONTRIBUTING.md](../CONTRIBUTING.md)의 "적합성 벡터" 절을 따릅니다. 기대 결과를 구현의 출력에서 복사해 오지 않습니다.
