# HC03 — Main·구현자·검토자로 구성된 개발팀 하네스 만들기

## 만들고 싶은 시스템

HC01을 여러 모델 호출로 복제하는 데서 끝내지 않고, **누가 무엇을 맡고 어떤 순서로 통합하며 실패한 작업자를 어떻게 교체할지** 정한 하네스를 만든다. HC02를 붙이면 각 worker도 같은 제한된 데이터 접근 경로를 사용한다.

## 1. 역할과 관계를 설정한다

### 제작자의 요구: “구현과 검토를 나누고 독립된 작업은 동시에 진행하고 싶어요”

이제 배송비 수정에 API 응답 변경과 화면 표시 변경까지 포함된다. Main은 요구를 정리하고 작업 의존 관계를 만든다. 구현자는 변경안을 만들고, 검토자는 요구 충족 여부와 검사 결과를 확인한다. Main이 마지막에 통합한다. 사용자는 각 worker에게 같은 설명을 반복하지 않고 하나의 Brief로 요청하고 싶다.

### 제약이 생겼어요: “Agent 수를 늘려도 권한과 작업 소유권은 흐려지면 안 돼요”

| 새 제약 | 하네스 구성 결정 | 관찰할 결과 |
|---|---|---|
| 검토자는 코드를 읽되 직접 수정하지 않는다 | 역할별 Blueprint·Class·Tool Port | 구현자 권한이 reviewer에게 자동 상속되지 않는다 |
| Main이 임의 역할을 만들거나 권한을 확대하면 안 된다 | Dispatch Table의 위임 대상·작업 유형·권한 제한 | 허가되지 않은 위임이 거절된다 |
| 두 worker가 같은 task를 동시에 끝내면 안 된다 | Ledger 원자적 claim, lease, 결과 소유권 검사 | 재배정 전 worker의 늦은 결과가 정상 납품되지 않는다 |
| API 계약 확정 전 화면 구현을 시작하면 안 된다 | Main의 의존 관계와 배정 조건 | 의존 작업의 검증된 산출물을 받은 뒤 시작한다 |
| 구현 중 설계 질문은 가능하되 무한 질의는 막는다 | 허용 방향·깊이가 있는 Link, 비동기 상태는 Hub | 질문/응답과 progress 메시지가 각각 맞는 경로를 사용한다 |
| 최대 동시 실행 수를 넘거나 worker 장애로 영원히 대기하면 안 된다 | Scaler 한도, heartbeat, 재시도·재배정 정책 | 실제 실행 수가 제한되고 장애 task가 회수된다 |

### 팀 하네스가 일하는 장면

Main이 먼저 공통 API 계약 작업을 배정한다. 계약 산출물이 검증되면 서로 다른 파일을 다루는 서버와 화면 작업을 각각의 Workcell에서 실행한다. 공통 결정은 Shared Workspace에서 읽고, 진행 상태는 Hub로 전달한다. 구현이 끝난 뒤 reviewer가 diff와 검사 기록을 받는다. 수정 요청은 새 작업 또는 제한된 재시도로 돌아가고, 통과한 결과만 Main이 통합한다.

서버 구현 worker가 중간에 종료되면 Dispatcher가 살아 있는 lease와 만료된 lease를 구분해야 한다. 교체 Instance는 Ledger·checkpoint·검증된 산출물에서 이어받는다. “같은 프롬프트를 다시 보낸다”만으로 복구했다고 보지 않는다. 외부 효과가 있는 작업은 중복 실행 여부도 확인한다.

여기서 역할 분리는 서로 다른 책임과 권한을 뜻한다. 동일 모델을 두 번 호출했다는 이유만으로 독립적인 품질 보증이 성립하지 않으며, 최종 Check와 사람의 반영 결정은 유지한다. Link의 실제 응답 경로는 아래에 명시한 구현 공백 때문에 아직 성공 사례로 제시할 수 없다.

| 설계 대상 | 구성 | 필요한 이유 |
|---|---|---|
| 역할 | main / implementer / reviewer Blueprint | instructions·Class·도구·검사 책임을 구분 |
| 식별 | main@app / implementer@app / reviewer@app Handle | 프로세스 교체 후에도 같은 역할로 찾기 |
| 위임 | Blueprint.delegate의 대상·task_types·tools | Main이 허용된 역할과 권한만 위임 |
| 직접 질의 | Blueprint.links 허용 방향·깊이 | 한 Agent가 다른 Agent에 요청하고 응답받는 경로 |
| 메시지 | Operations의 Hub 라우팅 | progress/question 같은 비동기 상태 전달 |
| 작업 공간 | 각 task의 Workcell + Blueprint.shared | 변경 충돌을 막고 읽기 중심 공유 자료 제공 |

Dispatch Table, Agent Link, Agent Hub는 서로 대체물이 아니다. delegate는 작업을 맡기고, Link는 직접 요청/응답하며, Hub는 메시지를 중계한다. **현재 Link의 직접 응답·schema 경로는 별도 구현 공백**이므로 delegate 성공으로 Link 성공을 대신하지 않는다.

## 2. 요청 선택과 자원 배정을 나눈다

Intent Router는 요청의 task_type→키워드→분류 결과 순서로 Blueprint를 고른다. Work Dispatcher는 내용을 다시 판단하지 않고 Task Ledger의 queued 작업을 원자적으로 claim한다. Agent Scaler는 큐·최대값·k·heartbeat·retry 한도로 실제 worker 수와 교체를 관리한다.

Operations의 dispatch/scale/router/hub 설정이 이 부분을 연결한다. 공식 계산만으로 프로세스 시작을 확인했다고 하지 않는다. 실제 Codex worker의 thread/PID와 lease를 관측한다.

## 3. 하네스 실행 순서

```text
요청 → Intent Router → Main의 작업 분해·의존 관계
  → Task Ledger queued
  → Work Dispatcher claim + lease
  → Agent Scaler가 필요한 Codex Instance 준비
  → 각 task의 Domain/Workcell/Brief/Tool Port로 실행
  → Hub progress/question, 허가된 Link 요청/응답
  → 구현 결과 Check → reviewer 검토 → Main 통합
  → 최종 Check/Shield → Artifact/Delivery
```

독립된 작업만 병렬로 배정한다. reviewer가 필요한 입력을 받기 전에 실행하거나 실패 결과를 정상 결과처럼 통합하면 하네스의 의존 관계 집행 실패다.

## 4. 기억과 복구를 구성한다

Session Volume에는 세션 ID와 checkpoint를, Shared Workspace에는 읽기 중심 자료와 append-only 노트를, Task Ledger에는 소유권·계약·상태를 둔다. 장기 산출물은 Artifact Store, 검색 자료는 Knowledge Index로 분리한다.

worker가 끊기면 Ledger/lease와 실제 host 상태를 대조하고 resume 또는 재배정한다. Handle은 CAS로 교체한다. Context가 압축되면 Boot Brief·작업 요약·활성 steer를 다시 주입한다. 과거 steer나 미검증 노트를 무조건 장기 기억으로 복원하지 않는다.

## 5. 운영 중 조정

동시성·scaler·Hub 라우팅은 다음 주기(P3)에 읽는다. 기존 lease는 claim 당시 값으로 유지한다. 위임 허용표·Link 깊이 축소는 다음 외부 호출 판정(P1)에 적용한다. 권한이 확대되는 fallback은 승인 없이 실행하지 않는다.

수용 검사는 동일 task의 단일 claim, 실제 worker 수, 메시지 수신, 공유 영역 권한, 늦은 결과 거부, 중복 외부 효과 방지를 포함한다. 현재의 OperationsPin 회귀는 일부 기반 증거이며 이 팀 하네스 전체의 실제 Codex 수용 증거는 아니다.

사용 기능: F01–F05, F09–F10, F16–F23, F25–F29, F32–F35. HC01/HC02의 정책·검사·데이터 경계를 유지한다.
