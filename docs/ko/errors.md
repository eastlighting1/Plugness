# 오류 코드 안내 (`PLG-nnnn`)

> 언어 : [English](../en/errors.md) | **한국어** | [简体中文](../zh-CN/errors.md)

사용자에게 표시되는 모든 진단은 [`spec/errors/error-catalog.json`](../../spec/errors/error-catalog.json)에 정의된 고정 `PLG-nnnn` 코드(9개 단계, 총 221개)를 사용합니다. 첫 번째 자릿수만 보아도 파이프라인의 어느 단계에서 거부되었는지 파악할 수 있으며, 개별 코드는 CLI에서 바로 조회할 수 있습니다.

```sh
plugness explain PLG-3104
```

```mermaid
flowchart LR
  A["탐색·파싱 (PLG-1xxx–2xxx)"] --> B["스키마·참조·병합 (PLG-3xxx–5xxx)"]
  B --> C["의미·호스트 수용 (PLG-6xxx–7xxx)"]
  C --> D["정규화·잠금·FEP (PLG-8xxx)"]
  D --> E["런타임·운영 (PLG-9xxx)"]
```

## 컴파일 단계 진단 (`PLG-1xxx`–`PLG-6xxx`)

컴파일 단계에서는 파일 탐색, 표면 문법, 스키마, 참조, 계층 병합, 의미 불변식을 차례로 검사합니다.

- **탐색 및 표면 구문 (프런트엔드)**
  - `PLG-1xxx` (14개) : 진입 파일 누락(`PLG-1001`), 프로젝트 루트 밖 경로 탈출(`PLG-1002`), kind 폴더 내 하위 폴더 존재(`PLG-1007`), symlink 및 경계 위반을 보고합니다.
  - `PLG-2xxx` (12개) : 중복 키(`PLG-2001`), 금지된 YAML anchor·alias·merge·tag(`PLG-2002`), Turtle 구문 오류, 파서 크기·중첩·fuel 제한 초과를 다룹니다.
- **구조, 참조 및 계층 병합 (프런트엔드·코어)**
  - `PLG-3xxx` (34개) : 미지원 `irVersion`(`PLG-3001`), 알 수 없는 키, 타입·열거형·범위 오류, SHACL 형태 위반 등 스키마 검증을 담당합니다.
  - `PLG-4xxx` (7개) : 존재하지 않는 리소스 참조(`PLG-4001`), 중복 리소스 정의(`PLG-4002`), 미해결 import나 팩 같은 참조 해석 오류를 알립니다.
  - `PLG-5xxx` (16개) : 호환되지 않는 계층 병합 타입(`PLG-5001`), 비배열에 `$append`/`$prepend` 적용(`PLG-5002`), `Project.limits` 위반, 온톨로지 추론 파생 충돌을 검사합니다.
- **리소스 간 의미 불변식 (코어)**
  - `PLG-6xxx` (30개) : `fence.fs: read_only`와 쓰기 도구의 충돌(`PLG-6001`), 와일드카드 도구 이름(`PLG-6002`), 위임·링크 순환, 쓰기 Connector 도구의 idempotency·status 미선언을 차단합니다.

## 호스트 수용, 정규화 및 잠금 (`PLG-7xxx`–`PLG-8xxx`)

컴파일을 통과한 구성을 실제 호스트에 올리기 전에 코어는 호스트 능력과 프런트엔드 무결성을 검증합니다.

- `PLG-7xxx` (12개, 코어) : 요구 강제 수준이 호스트 가용 수준을 초과한 경우(`PLG-7001`), 실측 probe 수준이 요구 수준에 미달한 경우(`PLG-7002`), 미지원 호스트 버전 등 호스트 수용 실패를 보고합니다.
- `PLG-8xxx` (21개, 코어) : 정규화할 수 없는 값(`PLG-8001`), 프런트엔드 출력 크기 초과(`PLG-8002`), `frontends.lock` 해시 불일치, Golden Image 드리프트 등 정규화·잠금·FEP 무결성 오류를 다룹니다.

## 런타임 집행과 운영 (`PLG-9xxx`)

가장 넓은 대역인 `PLG-9xxx` (75개, 코어)는 실행 중 보안 통제와 운영 오류를 다룹니다.

- 기본 거부 hook 차단(`PLG-9001`), 스냅샷 누락이나 손상(`PLG-9002`)
- Input·Output Shield 차단, 예산 소진, 승인 만료
- Action Trail 무결성 실패, 데몬 IPC 및 어댑터 오류

## 원인 조사 흐름

1. **컴파일 단계 (`PLG-1xxx`–`PLG-6xxx`)** : 진단에 표시된 파일과 줄 번호를 고친 뒤 `plugness validate`를 다시 실행합니다. `rules:` 축약이나 온톨로지 전개 결과는 `plugness explain --compile`로 확인합니다.
2. **호스트 수용 (`PLG-7xxx`)** : `plugness plan --host <host>`와 `plugness doctor --probe --host <host>`로 선언된 통제와 실측 결과를 구분해 확인합니다. 실패한 probe를 우회하려고 `requires`를 낮추지 마세요.
3. **런타임 (`PLG-9xxx`)** : 작업 원장, 감사 기록, 규칙 설명 순으로 원인을 추적합니다.

```sh
plugness ledger show TASK
plugness trail query --domain DOMAIN --task TASK
plugness explain --rule RULE --session SESSION
```

## 다음 단계

- 장애 조사와 복구 절차 상세 : [운영·인수인계·복구 통합 가이드](operations.md)
- 전체 명령과 옵션 조회 : [CLI·스키마 레퍼런스](../reference/cli-and-schema.md)
