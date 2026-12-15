# 프리셋과 예제

> 언어: [English](../en/presets.md) | **한국어** | [简体中文](../zh-CN/presets.md)

새 디렉터리를 만들고 `plugness --root DIRECTORY init --frontend yaml --preset NAME` 또는 `--frontend onto`를 실행합니다. 두 표기법의 결과를 비교할 때는 디렉터리 이름을 같게 맞추세요(디렉터리 이름이 `Project` 이름이 됩니다).

| 프리셋 | 시작 역할 |
| --- | --- |
| `starter` | 최소 읽기 전용 어시스턴트와 공통 기본값 |
| `readonly` | 쓰기 거부 Policy가 포함된 읽기 전용 역할 |
| `reviewer` | 구조화된 검토 Brief와 Check가 포함된 검토자 |
| `code-worker` | Workcell 경계 안에서 동작하는 코드 작업자 |
| `net-closed` | 외부 네트워크가 차단된 시작 구성 |
| `shield-basic` | 기본 Input·Output Shield 구성 |
| `multi-agent` | 다중 역할과 위임 선언 구성 |

생성된 파일은 편집 가능한 출발점입니다. `validate`는 선언의 정합성을 확인하고, `plan --host HOST`는 호스트 실측과 `apply` 전에 필요한 통제 수준을 보여 줍니다. 예제가 정상 컴파일된다고 해서 실제 호스트가 해당 강제 수준을 충족한다는 뜻은 아니므로 실행 전에 생성된 Blueprint와 참조를 반드시 확인하세요.

## 양쪽 프런트엔드 동등성 검증

`node tools/product-tests/test-m7-examples.mjs BUNDLE`을 실행하면 7개 프리셋 전체를 YAML과 Ontology 양쪽으로 초기화·컴파일하고, provenance를 제외한 정규화 리소스 배열이 완전히 일치하는지 검사합니다.

## 다음 단계

- [YAML 사용자 가이드 (수준 0–3)](yaml.md)
- [Ontology 사용자 가이드 (수준 0–3)](ontology.md)
- [YAML 팩과 프리셋 상세](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/ko/packs-and-presets.md)
