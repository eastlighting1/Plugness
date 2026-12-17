# 오류 코드 안내 (`PLG-nnnn`)

> 언어: [English](../en/errors.md) | **한국어** | [简体中文](../zh-CN/errors.md)

사용자에게 표시되는 모든 진단은 [`spec/errors/error-catalog.json`](../../spec/errors/error-catalog.json)에 정의된 고정 `PLG-nnnn` 코드(9개 단계, 총 221개)를 사용합니다. 개별 코드는 CLI에서 바로 조회할 수 있습니다.

```sh
plugness explain PLG-3104
```

## 단계별 오류 코드 대역

| 대역 | 개수 | 소유 | 단계 및 주요 원인 |
| --- | ---: | --- | --- |
| `PLG-1xxx` | 14 | 프런트엔드 | **탐색·로드**: 진입 파일 없음(`PLG-1001`), 프로젝트 루트 밖 경로 탈출(`PLG-1002`), kind 폴더 내 하위 폴더(`PLG-1007`), symlink·경계 위반 |
| `PLG-2xxx` | 12 | 프런트엔드 | **표면 문법**: 중복 키(`PLG-2001`), 금지된 YAML anchor·alias·merge·tag(`PLG-2002`), Turtle 구문 오류, 파서 크기·중첩·fuel 제한 초과 |
| `PLG-3xxx` | 34 | 코어·프런트엔드 | **스키마·형태 검증**: 미지원 `irVersion`(`PLG-3001`), 알 수 없는 키, 타입·열거형·범위 오류, SHACL 형태 위반 |
| `PLG-4xxx` | 7 | 프런트엔드·코어 | **참조 해석**: 존재하지 않는 리소스 참조(`PLG-4001`), 중복 리소스 정의(`PLG-4002`), 미해결 import·팩 |
| `PLG-5xxx` | 16 | 프런트엔드·코어 | **병합·상한·추론**: 호환되지 않는 계층 병합 타입(`PLG-5001`), 비배열에 `$append`/`$prepend`(`PLG-5002`), `Project.limits` 위반, 추론 파생 충돌 |
| `PLG-6xxx` | 30 | 코어 | **의미 검증**: `fence.fs: read_only`와 쓰기 도구 충돌(`PLG-6001`), 와일드카드 도구 이름(`PLG-6002`), 위임·링크 순환, idempotency·status 미선언 |
| `PLG-7xxx` | 12 | 코어 | **호스트 능력·실측**: 요구 강제 수준이 호스트 가용 수준 초과(`PLG-7001`), 실측 수준이 요구 수준 미달(`PLG-7002`), 미지원 호스트 버전 |
| `PLG-8xxx` | 21 | 코어 | **정규화·잠금·FEP**: 정규화 불가 값(`PLG-8001`), 프런트엔드 출력 크기 초과(`PLG-8002`), `frontends.lock` 해시 불일치, Golden Image 드리프트 |
| `PLG-9xxx` | 75 | 코어 | **런타임 집행·운영**: fail-closed hook 거부(`PLG-9001`), 스냅샷 누락·손상(`PLG-9002`), Shield 차단, 예산 소진, 승인 만료, Trail 무결성 실패, IPC 오류 |

## 원인 조사 흐름

1. **컴파일 단계 (`PLG-1xxx`–`PLG-6xxx`)**: 진단에 표시된 파일과 줄 번호를 고친 뒤 `plugness validate`를 다시 실행합니다. `rules:` 축약이나 온톨로지 grounding 결과는 `plugness explain --compile`로 확인할 수 있습니다.
2. **호스트 수용 (`PLG-7xxx`)**: `plugness plan --host <host>`와 `plugness doctor --probe --host <host>`로 선언된 통제와 실측 결과를 구분해 확인합니다. 실패한 probe를 우회하려고 `requires`를 낮추지 마세요.
3. **런타임 (`PLG-9xxx`)**: `plugness ledger show TASK`, `plugness trail query --domain DOMAIN --task TASK`, `plugness explain --rule RULE --session SESSION` 순으로 추적합니다. 자세한 절차는 [운영·인수인계·복구 통합 가이드](operations.md)를 참고하세요.
