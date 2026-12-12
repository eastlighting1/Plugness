# 문서 안내

문서는 읽는 사람에 따라 여섯 폴더로 나뉩니다. 소스 옆의 README, fixture 설명, 실행 데이터와 함께 읽어야 하는 검증 기록은 해당 위치에 둡니다.

| 폴더 | 읽는 사람 | 내용 |
|---|---|---|
| [user/](#user--사용자) | Plugness로 Agent를 운영하려는 사람 | 사용 설명서, 설정 형식, 케이스 스터디 |
| [reference/](#reference--찾아보는-문서) | 특정 명령·필드·코드를 찾는 사람 | CLI·스키마 레퍼런스, 설계 개요 |
| [operations/](#operations--운영자) | 서비스를 운영하고 장애를 다루는 사람 | 운영, 인수인계, 복구 |
| [design/](#design--설계와-명세) | 동작의 근거를 확인하려는 사람 | 요구 명세, 설계 원칙, 용어, RFC, 구현 계약 |
| [development/](#development--기여자) | Plugness를 고치는 사람 | 테스트 설계, 추적성, 검증 실험, 저장소 구조 |
| [history/](#history--이력) | 과거 결정의 맥락이 필요한 사람 | 마일스톤 기록, WBS, 버전별 검증 증거 |

## user — 사용자

- [Agent Ecosystem 사용 설명서](user/ecosystem/README.md): 기능별 설정·동작·실행 중 변경. 처음이라면 여기서 시작합니다
- [케이스 스터디](user/case-studies/README.md): 사람과 상황에서 출발한 6편
- 설정 형식: [YAML](user/yaml.md), [Ontology](user/ontology.md), [Ontology 추론·감사 질의](user/ontology-advanced.md), [Presets](user/presets.md)

## reference — 찾아보는 문서

- [CLI·스키마 레퍼런스](reference/cli-and-schema.md): 명령, 필드, 오류 코드
- [Agent Ecosystem 설계 개요](reference/agent-ecosystem.md) ([스냅샷 안내](reference/README.md))

## operations — 운영자

- [런타임 운영](operations/runtime-operations.md): Knowledge 버전, 지표와 알람, 네트워크·Connector, 비밀값, 검증과 복구
- [운영과 인수인계](operations/handover-and-recovery.md): 작성 수준, 계획·측정 판독, 실패 조사와 복구, 릴리스 판단

## design — 설계와 명세

- [요구 명세(SRS)](design/SRS.md), [부속 명세](design/SRS-Annexes/00-conventions.md)
- [설계 원칙](design/Philosophy.md), [용어](design/Glossary.md)
- [RFC](design/rfcs/README.md): 설정 형식(IR)·프로토콜 변경 절차
- `design/contracts/`: 개별 기능의 구현 계약 설명. 기계 판독 JSON은 루트 `contracts/`에 있습니다

## development — 기여자

- [테스트 시나리오](development/testing/Test-Scenarios.md), [테스트 케이스](development/testing/Test-Cases.md). 영역별 상세는 `development/testing/scenarios/`, `cases/`
- [Ecosystem 시나리오](development/testing/Ecosystem/Test-Scenarios.md), [Ecosystem 케이스](development/testing/Ecosystem/Test-Cases.md)
- [하네스 구성 검증 실험](development/case-studies/README.md), [Codex 시작 차단 원인과 해결안](development/case-studies/codex-startup-resolution.md), [단독 실행 결과](development/case-studies/workload-experiments.md#실제로-되는가)
- [추적성](development/traceability.md), [검증 공백](development/test-gaps.md), [검토 기록](development/inspections.md)
- [저장소 구조와 이동 기록](development/repository-layout.md)

테스트 문서는 실행 증거와 다릅니다. 실행 fixture와 스크립트는 루트 `Test/`, 검증 이력은 `tracking/`에 있습니다.

## history — 이력

- [WBS](history/WBS.md)
- [M2 단일 세션 런타임](history/M2-runtime.md), [M3 호스트 연동](history/M3-hosts.md), [M4 런타임과 운영 인터페이스](history/M4-runtime.md)
- 검증 증거: [0.1.0](history/verification/0.1.0.md). 증거 원본은 릴리스 자산이고, 여기에는 해시와 구성이 남는다
