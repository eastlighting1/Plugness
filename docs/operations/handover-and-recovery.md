# 운영과 인수인계

> 언어: [English](../en/operations.md) | **한국어** ([통합 운영 가이드](../ko/operations.md)) | [简体中文](../zh-CN/operations.md)

실행 파일, 두 frontend와 `frontends.lock`, host manifest를 같은 bundle에서 사용합니다.
`doctor --json`으로 빌드·도구·호스트 상태를 확인하고 변경 전 `plan --host codex`
또는 `plan --host claude`를 저장합니다. 모든 명령과 자원 필드는
[CLI·스키마 레퍼런스](../reference/cli-and-schema.md), 네트워크·Knowledge·Watch 운영은
[런타임 운영 가이드](runtime-operations.md), 추론과 질의는
[Ontology 추론·감사 가이드](../user/ontology-advanced.md)에 있습니다.

## 작성 수준 0–3

수준 0은 `init --preset starter`로 시작합니다. 수준 1은 `readonly`, `reviewer`,
`code-worker`, `net-closed`, `shield-basic`, `multi-agent`의 의미를 선택합니다.
수준 2에서는 Blueprint, Policy, Check, Brief를 직접 작성하고 `validate`합니다.
수준 3에서는 YAML 규칙 또는 ontology 클래스·불변식·질의를 사용합니다.
[YAML](../user/yaml.md)과 [ontology](../user/ontology.md)의 단계별 예제를 참조합니다.
이 작성 수준은 통제 강제 수준 L0–L3과 별개입니다.

## 계획과 측정 판독

`plan`의 Required는 선언한 최소 수준, Achievable은 선택한 host 계약의 가용 수준입니다.
기제 이름과 probe 상태도 함께 읽습니다. 선언만으로 측정 통과가 되지 않습니다.
`doctor --probe --host HOST --require L2`는 해당 버전과 설정에서 실제 차단을 확인합니다.
`measured`와 현재 바이너리·manifest·설정 지문을 함께 보존합니다. `failed` 또는
`unknown`이면 요구 수준을 낮춰 우회하지 말고 실패한 통제의 closure plan을 수행합니다.
G0별 현재 근거와 조건은 [gate register](../../tracking/M5-GATE-REGISTER.md)를 확인합니다.

계획과 측정을 통과한 구성을 `apply`하고 `drift`로 관리 파일의 차이를 확인합니다.
변경된 host 버전, 실행 파일, manifest 또는 설정의 과거 측정은 새 구성의 증거가 아닙니다.
`on_unavailable: reject_assignment`의 실패는 정상적인 할당 거절이며 실행 성공이 아닙니다.

## 실패 조사와 복구

`ledger show TASK`로 상태·대기 이유를 먼저 보고 `trail query --domain DOMAIN
--task TASK`로 결정 순서를 확인합니다. `trail verify --domain DOMAIN`으로 연쇄를
검증한 다음 `explain --rule RULE --session SESSION` 및 `explain PLG-nnnn`으로 원인을 좁힙니다.
Trail 검증 실패는 마지막 신뢰 가능한 외부 head와 비교해야 합니다. 손상 로그를
수정하여 통과시키지 않습니다. Session 기록의 snapshot, fingerprint, host와 Brief 지문을
같이 보존하면 해당 실행의 구성을 재구성할 수 있습니다.

예산 대기는 승인된 예산 변경 후 재개합니다. Approval은 요청 ID와 사유를 확인하여
`approve` 또는 `deny`로 처리합니다. 실행 여부가 불명확한 Connector 쓰기는 기존
idempotency key와 status query로 조정하며 새 key로 재전송하지 않습니다.
Check 실패는 unchecked 항목과 함께 반환하고 재시도 한도 내에서 수정을 요청합니다.
Check 통과와 사용자의 결과 수락은 구별됩니다. 자동 수락은 명시된 Check 설정을 따릅니다.

강제 종료 뒤 남은 Knowledge pin은 보수적으로 유지됩니다. 사용 중인 snapshot,
Workcell, SQLite DB 또는 lock 파일을 임의 삭제하지 않습니다. 복구 전에 프로세스의
종료와 소유권을 확인하고 보존·정리 정책을 적용합니다.

## 재현 가능한 fake-host 시연

`pwsh -File tools/product-tests/test-m7-demo.ps1 -Bundle BUNDLE`은 실제 YAML/ontology
frontend가 만든 snapshot을 동일 native fake-host lifecycle에 넣습니다. 두 표기의
snapshot 일치, Brief 주입, compaction 후 재주입, findings/evidence/unchecked_items
출력 검사, 수락 완료, 원문 보존과 Trail 검증을 확인하고
`tracking/M7-demo-evidence/`에 기록합니다. 측정 근거는 이름이 명시된 synthetic test
observation입니다. 실제 host의 격리나 모델의 문서 이해를 증명하지 않습니다.

## 릴리스 판단

실제 host G0, 유료 모델 평가, 고정·최신 배포 조합, 지정 장시간 fuzz와 성능 판정은
각각 해당 실행 근거가 필요합니다. 기능 구현·로컬 검사 통과와 릴리스 gate 판정을
분리하여 [M7 acceptance ledger](../../tracking/M7-ACCEPTANCE.md)에 기록합니다.
누락된 실행을 0 실패로 간주하지 않습니다. `eval/`은 고정 과제와 원인별 평가를
제공하고, 실제 관측이 없는 cell은 `not_run`으로 보존합니다.
