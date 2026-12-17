# conformance

구현이 바뀌어도 유지되는 정답 모음입니다. 각 벡터와 시나리오는 입력과 기대 결과를 함께 담고 있으며, 이 저장소의 구현뿐 아니라 다른 구현도 같은 자료로 동작을 검증할 수 있습니다.

| 위치 | 내용 | 실행 |
| --- | --- | --- |
| [core/](core/README.md) | 코어 계약 벡터(canonical JSON, decision, ledger, live, reader, hook 등). `MANIFEST.json`과 `m0-manifest.json`이 바이트를 고정합니다 | `tools/conformance/conformance-cross.mjs`, `tools/conformance/m0-conformance.mjs` |
| `scenarios/` | 두 프런트엔드가 공유하는 시나리오(`scenario.json` 기준) | `Plugness-Onto`의 parity 테스트(`plugness-onto/tools/run-parity-corpus.py`) |
| [Plugness-IaC `conformance/yaml/`](https://github.com/eastlighting1/Plugness-IaC/tree/main/conformance/yaml) | YAML 프런트엔드 시나리오와 잘못된 입력 코퍼스 | `Plugness-IaC` 저장소의 `iac-rules`, `iac-protocol` 테스트 |
| [Plugness-Onto `conformance/onto/`](https://github.com/eastlighting1/Plugness-Onto/tree/main/conformance/onto) | 온톨로지 프런트엔드 시나리오와 필드 코퍼스 | `Plugness-Onto` 저장소의 `onto-project`, `plugness-frontend-onto` 테스트 |

벡터를 수정할 때는 [CONTRIBUTING.md](../CONTRIBUTING.md)의 "적합성 벡터" 절을 따릅니다. 기대 결과를 구현 출력에서 그대로 복사해 넣지 않습니다.
