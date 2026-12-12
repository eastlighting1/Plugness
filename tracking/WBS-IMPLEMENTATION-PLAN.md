# 내부 잔여 구현 실행 계획

기준일: 2026-12-03. 최신 사용자 지시: 남은 구현을 끝내되 검증 실행은 다음 단계로 미룬다. 구현 위치는 `Implement/`다. 빌드·테스트·성능 측정·모델 실행·출시 판정은 이 단계에서 실행하지 않는다. 이전 실행 결과는 원 후보의 기록으로 보존한다.

## 자원 배정과 작업 순서

이번 작업의 실제 구현 자원은 root 및 병렬 작업자 세 명이다. 아래 역할 배정은 현재 작업의 배정이며 향후 제품 유지보수자의 인사 배정이나 owner 승인 기록이 아니다.

| 순서 / 선행 | 담당 자원·역할 | 구현 산출물 | 구현 종료 조건 |
|---|---|---|---|
| A / 기존 admission·runtime | conformance_finish / COR,HST | headless 최초 attach, 호출별 exec guard 연결, 전체 decision/hook corpus·runner | 실제 production entry 연결, 지원하지 않는 관측의 명시적 거절, 호출 경로별 데이터 전달 |
| B / 기존 session lifecycle | fault_finish / COR,SEC | native launcher admission, R0 command Check 복원, Windows sandbox, fault 실행 연결, eval bridge | 신뢰된 실행 파일·설정·session pin에 연결, 실패·복구 경로와 자원 정리 구현 |
| C / 기존 양 frontend | ontology_finish / FRN,ARC,DOC | default_domain 보존 변환, parity 기대값 정합성, network 격리 job, 현행 사용자 문서 | valid IR 의미 보존, 원 명세와 변경 이유 기록, 실행 가능한 job·문서 경로 |
| D / A,B,C 병렬 | root / TST,PM | 평가 budget/bridge/checker 연결, 행별 compatibility producer/consumer/CI, 관리·인계 문서 | 동일 source/identity 연결, 미관측 결과를 통과로 만들지 않는 결과 처리 |
| E / A~D 코드 인계 | root / COR,PM | 변경 통합·구현 상태 인계 | 파일 소유 충돌 해소, 구현 잔여와 검증 대기의 분리 기록 |
| F / E 이후, 별도 검증 단계 | TST/HST/SEC 역할, 실제 담당자 추후 지정 | 빌드·기능·전체 corpus·fault45·양 OS·trace·release 감사 | 이번 단계의 완료 대상으로 계산하지 않음 |

달력상의 완료 예정일이나 미래 인원 가용성은 제공되지 않았으므로 확정일을 만들지 않는다. A~D는 2026-12-03 착수한 현재 작업이며, E는 각 코드 인계 후, F는 사용자가 요청한 다음 검증 단계다. 개발 머신의 공유 Cargo target과 디스크 제약 때문에 F에서는 하나의 빌드 소유자만 두고 이미 동결한 실행 파일을 별도 경로에서 사용한다.

## 판단 권한과 수락

- root는 구현 선택·소스 연결·작업 배정을 담당한다. 요구사항 축소, vendor qualification, owner 승인 및 출시 승인을 대신 선언하지 않는다.
- 기존 ADR과 일치하는 해석은 해당 ADR·요구사항 ID를 붙여 기록한다. 새로운 의미 변화는 RFC/CR에 구현 상태와 승인 상태를 분리한다.
- `implemented_unverified`는 코드를 작성한 상태다. `validated` 또는 `accepted`로 바꾸려면 이후 단계의 구체 증거가 필요하다.
- 증거 추적 검토, 1,968개 case의 완전성 판정, 39개 component 수락 판정은 검증 단계로 남는다. 실제 발견된 제품 코드 누락을 단순 검증 대기로 바꾸면 안 된다.

## 잔여 분류

| 분류 | 대상 | 다음 조치 |
|---|---|---|
| 이번 단계 내부 구현 | 위 A~E, executable runner·adapter·문서·baseline 표현 | 코드·산출물 작성 |
| 사용자 지시에 따른 검증 보류 | 신규 source 빌드, 회귀, 전체 parity/conformance/fault, 성능·trace 재감사 | 다음 단계 실행. 과거 로그를 재사용해 통과 처리하지 않음 |
| 실제 외부 조건 | 실호스트 계정/정확한 모델·가격·예산, ENV-E reference 장비, 독립 배포·hosted 설치, 공식 owner 결정, 실제 nightly 경과 | 해당 조건 확보 후 원 gate 실행 |
| 현재 지원되지 않는 호스트 관측 | vendor protocol에 없는 inventory/approval/guard 관측 | capability unavailable 유지. 어댑터가 없음과 관측 자체가 없음의 원인을 별도 기록 |

Docker 기동·Linux build·network-none 실행은 로컬 선행 작업이며 외부 계정 대기로 분류하지 않는다. WBS의 제품 범위 보류는 `M7-HANDOVER.md`를 따른다.
