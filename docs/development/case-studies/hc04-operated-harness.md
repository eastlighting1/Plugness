# HC04 — 운영자가 조정하고 인수할 수 있는 하네스로 마무리하기

## 만들고 싶은 시스템

HC01–HC03을 서비스로 운영하려면 개발자가 YAML을 바꾸고 재시작하는 것만으로는 부족하다. **관찰, 승인, 실행 중 변경, 재개, 납품 책임**을 하네스 구성으로 완성한다.

## 구성할 것

### 제작자의 요구: “팀원이 쓰는 하네스를 오래 운영하고 싶어요”

HC03까지 구성한 하네스를 팀의 작업 접수 창구에 연결하려 한다. 운영자는 모든 대화를 읽지 않아도 막힌 작업과 비용을 보고 싶다. 사용자는 작업 도중 요구를 정정하거나 잠시 멈출 수 있어야 한다. 다음 근무자가 이어받더라도 누가 어떤 구성으로 실행했고 무엇이 검증됐는지 알 수 있어야 한다.

### 제약이 생겼어요: “설정을 저장했다고 실행 중 Agent에 적용됐다고 하면 안 돼요”

| 운영 요구·제약 | 하네스 구성 결정 | 운영자가 확인할 것 |
|---|---|---|
| 작업별 예산과 동시 실행 비용을 제한한다 | Budget Guard와 사용량 집계·허용 경계 | 예약·소비·남은 예산과 다음 실행 허용 여부 |
| 더 비싼 Class로 바꾸려면 사람이 승인해야 한다 | Human Attach의 요청 대상·revision·만료 | 승인된 변경만 적용되며 오래된 승인이 재사용되지 않는다 |
| 지금 하던 turn을 망가뜨리지 않고 다음 지시를 바꾼다 | Control·Live Config와 P2 반영 | 저장 revision과 실제 적용 turn이 구분된다 |
| 보안상 긴급 중단은 다음 일반 변경 시점까지 기다릴 수 없다 | 명시적인 stop 절차와 프로세스 종료 확인 | 이미 발생한 효과와 이후 차단된 효과가 구분된다 |
| 느리거나 반복 실패하는 작업을 먼저 발견한다 | Watch 지표·알람과 Ledger 상태 연결 | 알람이 어떤 task·attempt를 가리키는지 식별된다 |
| 재시작이나 구성 rollback 뒤에도 이력은 남긴다 | Session Volume·snapshot·Action Trail | 이전 구성, 변경 이유, 재개 지점이 보존된다 |
| 초안이 최종 결과처럼 사용자에게 전달되면 안 된다 | Delivery 전 Check·Shield·Artifact 결합 | 최종 수신자와 전달된 결과 checksum이 일치한다 |

### 운영 중 요구가 바뀌는 하루

오전에는 기본 Class로 세 작업을 접수한다. 운영자는 Watch에서 한 작업의 반복 실패를 확인하고 pause를 요청한다. 해당 경계에서 멈춘 것을 확인한 뒤 원인을 검토한다. 더 높은 Class가 필요하면 비용과 대상 작업이 명시된 승인 요청을 생성한다. 승인되면 다음 적용 경계의 응답을 확인하고, 거부되면 원래 권한 안에서 계속하거나 종료한다.

오후에는 “앞으로 만드는 결과에는 정책 출처를 먼저 적어 달라”는 요구가 생긴다. 추가 지시는 steer로 전달하되 원래 Brief의 수용 조건을 몰래 교체하지 않는다. 현재 turn의 결과에는 새 지시가 적용됐다고 표시하지 않고, 다음 turn의 적용 기록과 최종 결과를 연결한다. 동시에 동시 실행 한도를 줄였다면 기존 작업의 소유권은 보존하고 다음 배정 주기부터 새 한도를 사용한다.

퇴근할 때 미완료 작업은 checkpoint와 Ledger를 통해 인계한다. 다음 날 Codex가 업데이트되어 있으면 과거 호환성 증거를 그대로 재사용하지 않는다. 새 실행 환경을 확인한 뒤 재개 가능 여부를 판정하고, 재개가 호환되지 않으면 검증된 작업 기록으로 새 Instance를 시작하는 절차를 둔다. 이전 thread를 새 버전에서 무조건 재개할 수 있다고 가정하지 않는다.

| 구성 | 연결 기능 | 운영자가 얻는 것 |
|---|---|---|
| Project의 Class·승인 timeout, Budget의 한도·단가 버전 | Agent Class, Human Attach, Budget Guard | 승인 전 능력/비용 확대 방지 |
| Watch의 지표·알람 | Agent Watch | 지연·비용·실패 상태 관찰 |
| Live Schema·Domain/session scope | Live Config, Agent Control | 허용된 변경과 반영 시점 관리 |
| Ledger/Trail/Artifact Backend | Task Ledger, Action Trail, Artifact Store | 상태 원본·감사·납품 증거 |
| 세션/checkpoint·고정 snapshot | Session Volume, Blueprint, Boot Brief | 재개와 이전 실행 재현 |

Backend 교체도 인터페이스의 원자성·격리·복구 계약 검증이 필요하다. YAML에서 이름을 바꾸었다는 사실만으로 동일하게 동작한다고 보지 않는다.

## 제작자가 정의할 운영 절차

1. **실행 전:** 모델·단가표·Blueprint·Policy·Connector·index 버전을 고정한다. 두 구성을 비교하려면 동일 보안 경계의 별도 세션 A/B로 실행하고 기록한다.
2. **실행 중:** Watch로 관찰하고 Control로 pause/steer/change-class/stop을 요청한다. 원래 목표는 Brief로 고정하고 추가 지시만 steer로 보낸다.
3. **승인:** Human Attach가 정확한 요청·대상·revision을 확인한다. 거부·만료는 확대를 허용하지 않는다. timeout 변경은 새 요청에만 적용한다.
4. **소비 경계:** P1은 다음 Connector/Proxy/검사, P2는 다음 Codex turn, P3는 다음 배정·캐시·알람 주기, P4는 새 세션이다. 저장 성공과 실제 적용 성공은 서로 다른 기록이다.
5. **종료·재개:** stop은 신호 전송만으로 완료가 아니다. 실제 종료와 늦은 결과 처리를 확인한다. 인수인계는 기록된 세션/checkpoint에서 출발한다.
6. **납품:** streaming은 미검증 초안이다. 최종 formatting/렌더링 후 Check·Shield를 통과한 결과만 올바른 Domain/Handle 수신자에게 전달한다. 그 뒤 Ledger done과 checksum을 확인한다.
7. **감사·rollback:** 입력·snapshot·Live revision·도구/모델 버전으로 실행을 재구성한다. 새 구성 rollback도 기존 실행 이력을 삭제하지 않는다.

## 한 번의 Live 변경 예

```text
운영자: 다음 turn부터 검증 결과를 먼저 설명하도록 steer
  → 인증된 Control → Live 저장(r) + config_change
  → 현재 turn은 유지
  → 다음 turn 경계에서 P2 계산·Codex 요청 옵션/입력 반영
  → 실제 ACK에 맞춘 config_applied
  → 사용량 집계 → Budget → 다음 turn 허용 여부
```

Codex는 옵션과 입력을 함께 보내는 turn/start 경계가 있으므로 Claude의 별도 setter 순서를 기계적으로 복사하지 않는다. 승인 요청을 생성한 것만으로 확대가 적용됐다고 기록하지 않는다.

## 하네스를 완성했다고 말할 기준

구성 검증, 실제 Agent 기동, 허용 작업 성공, 금지 작업 효과 부재, Live/승인/Budget 경계, 재개, 검증된 납품까지 **같은 프로젝트 흐름**에서 관측해야 한다. 현재는 설정 예제 검증과 부분 기반 테스트가 있고 실제 Codex 전체 경로는 차단 상태다.

사용 기능: F01, F04, F16–F19, F24–F35. 나머지 기능은 HC02/HC03의 실제 호출 경로에서 사용한다. 이 네 사례를 종합한 기능 연결은 [구성 대응표](harness-composition-map.md)에 있다.
