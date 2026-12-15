# Plugness 케이스 스터디

> 언어: [English](../../en/case-studies/README.md) | **한국어** | [简体中文](../../zh-CN/case-studies/README.md)

이 묶음은 **Plugness를 도입하고 운영하는 사람**의 입장에서 Plugness를 설명한다. 각 케이스는 한 사람이 실제로 겪는 하루에서 출발한다. 기능 목록에서 출발하지 않는다. 업무를 맡기는 사람(상담원, 팀장, 감사 담당자)은 상황 안의 등장인물로 나온다.

설계 배경은 [Agent Ecosystem 설계](../../reference/agent-ecosystem.md)에 있다. 기능별 설정과 동작은 [Agent Ecosystem 사용 설명서](../ecosystem/README.md)에서 찾는다.

## 읽는 순서와 구성

| 케이스 | 주인공 | 핵심 질문 |
|---|---|---|
| [CS-A 처음으로 Agent 팀에 버그 수정을 맡기기](cs-a-first-agent-team.md) | 박서연, 5인 커머스 스타트업 백엔드 리드 | Agent 팀을 처음 믿고 맡기려면 무엇을 고정해야 하는가? |
| [CS-B 고객 데이터를 다루는 상담 자동화](cs-b-customer-data.md) | 김도윤, 리빙 커머스 CS 플랫폼 개발자 | 고객 데이터와 돈이 걸린 행동을 Agent에게 맡겨도 되는가? |
| [CS-C 웹과 사내 지식을 결합한 주간 리포트](cs-c-web-research.md) | 최하은, 전략기획팀 AI 엔지니어 | 열린 인터넷을 읽게 하되 오염과 비용을 막으려면? |
| [CS-D 하루 수백 건을 처리하는 상주 개발 지원 서비스](cs-d-resident-service.md) | 이준호, SaaS 회사 개발자 플랫폼팀 SRE | 사람이 지켜보지 않는 Agent 서비스를 어떻게 운영하는가? |
| [CS-E 사흘짜리 마이그레이션 중 개입하기](cs-e-live-intervention.md) | 한지민, 결제 플랫폼 테크리드 | 실행 중인 Agent의 방향과 권한을 멈추지 않고 바꿀 수 있는가? |
| [CS-F 여러 팀이 공유하는 Agent 플랫폼과 감사](cs-f-shared-platform-audit.md) | 오현우, 핀테크 플랫폼 거버넌스 엔지니어 | 여러 팀의 Agent를 하나의 기준으로 묶고 나중에 증명할 수 있는가? |

A는 가장 작은 출발점이다. B와 C는 경계(데이터, 외부 입력)를 넓힌다. D와 E는 운영(상주, 개입)을 다룬다. F는 조직 단위로 확장한다. 순서대로 읽지 않아도 되지만, 뒤의 케이스는 앞에서 설명한 기능을 한 줄로만 언급하고 링크한다.

## 각 케이스의 틀

| 절 | 내용 |
|---|---|
| 1. 등장인물과 상황 | 주인공이 누구이고 지금 무엇을 하려는지 |
| 2. Plugness 없이 하면 | 대체 수단이 있으면 그 수단으로 했을 때의 어려움, 없으면 생기는 사고 |
| 3. Best practice | 실제 설정 파일과 명령, 그리고 나올 만한 결과 |
| 4. 톺아보기 | 설정을 목적 단위의 조각으로 나눠 무엇을 했고 왜 필요한지 설명 |
| 5. 이 케이스의 경계 | Plugness가 대신하지 않는 것 |

## 기능 배치 원칙

- 한 케이스에는 **핵심 질문이 하나**만 있다.
- 기능은 **주연**(톺아보기에서 깊게 다룸)과 **조연**(한 줄로 언급하고 주연 케이스에 링크)으로 나눈다. 주연은 케이스당 5~8개다.
- 모든 기능은 **주연으로 다루는 케이스가 정확히 하나**다. 여섯 개를 모두 읽으면 전체 기능이 한 번씩 깊게 설명된다.
- 2절의 사고마다 3절의 설정 조각이 하나 이상 대응한다. 대응이 없는 기능은 그 케이스에 넣지 않는다.
- "이 팀에게 이 기능을 꺼도 된다고 말할 수 있는가?"에 "예"라면 넣지 않는다. Best practice이기 때문이다.

## 기능별 주연 케이스

| 영역 | 기능 → 주연 케이스 (괄호는 조연 등장) |
|---|---|
| 공간·관계 | Agent Domain **F** · Workcell **A** (E) · Tool Port **A** · Agent Handle **D** (E) · Dispatch Table **A** · Web Gate **C** · Egress Proxy **C** (F) · Private Connector **B** · Agent Link **F** · Agent Hub **F** (D) |
| 경계·권한 | Tool Fence **A** (E) · Action Policy **B** (E, F) · Input Shield **C** (B) · Output Shield **B** (A) · Credential Broker **B** (F) |
| 실행 | Agent Blueprint **A** · Boot Brief **A** (E) · Agent Class **C** (E) · Agent Instance **A** · Intent Router **D** · Work Dispatcher **D** · Result Cache **C** · Agent Scaler **D** · Output Check **A** (C, E) |
| 정보 | Working Context **E** · Session Volume **E** · Shared Workspace **C** · Artifact Store **A** (F) · Task Ledger **D** (B, E) · Knowledge Index **C** |
| 관찰·개입 | Agent Watch **D** · Action Trail **F** (B, E) · Agent Control **E** · Human Attach **B** (E) · Budget Guard **D** (C, E) |
| 설정과 원칙 | YAML 룰 빌더·충돌 진단 **A** · Reader **A** (F) · 집행 수준 측정과 `doctor` **C** (A) · 설정 병합 순서(D8)와 `Project.limits` **F** · 확장 코드(D9) **F** (B) · Backend 교체(D10)와 라이브러리 진입점 **D** · Live Config 등급과 반영 시점 **E** · Run Fingerprint **F** (A) · 기본 거부(D2) **B** |
| Ecosystem 개념 | 역할·작업·인스턴스·시도 **A** · 제출과 수용 **A** · 데이터와 지시의 구분 **C** (B) · 응답 없는 외부 변경 **B** · 병렬화와 단일 작성자 **C** · 실패 원인 구분 **D** · 종료 요청과 늦은 결과 **E** · Main 재시작과 소유권 **E** · SDK 선택 **A** (E) |

## 설정과 출력에 대한 약속

- 설정 파일은 `plugness/v1alpha1` 스키마(`spec/ir/*.schema.json`)를 따른다. 스키마에 없는 필드는 쓰지 않았다. Blueprint의 `tools`에는 호스트 내장 도구와 `<connector>.<tool>`만 적는다. `plugness_*` 도구는 역할에 따라 Plugness가 자동으로 붙인다.
- 명령은 현재 CLI(`plugness --help`)와 Node 바인딩(`plugness` 패키지)의 이름을 쓴다. `live set`은 실제 형식(`live set "<Kind>/<이름>:spec.<키 경로>" <JSON 값>`)을 쓴다. 공개 작업 생성은 `tasks.delegate`에 Blueprint를 명시한다. 자동 라우팅 `tasks.submit`은 지원하지 않는다. `read` 응답과 Connector 경로·`argv`의 `{변수}` 치환은 설명용으로 줄여 표기한다.
- **출력은 예시다.** Agent는 비결정적이므로 같은 설정에서도 문장과 순서는 달라진다. 예시는 "이런 형태의 결과가 나온다"를 보여준다. JSON은 핵심 필드만 남기고 줄였다. 바뀌지 않는 것은 판정(허용, 거부, 승인 요청)과 상태 전이다.
- 초기 설정 블록은 2026-12-11 빌드 CLI(`dist/m7-windows-x64-validated`)의 `validate`로 검사했다. 문서에 생략된 참조 대상(일부 Policy·Check 등)은 임시 파일로 채웠다. 후속 변경한 CS-A/C도 같은 방식으로 재검사했다. 본문의 digest는 설정 변경 전 예시일 수 있다. 예외: CS-E의 Command Connector 쓰기 도구는 현재 빌드의 공백 때문에 PLG-6014 경고가 남는다(CS-E 본문 참고).
- 각 케이스 머리에 검증 상태를 적는다. `실제 실행` / `설계`로 나눈다. 2026-12-11 기준으로 실제 관리 실행을 확인한 범위는 CS-A의 단일 구현자 흐름뿐이다([실행 기록](../../development/case-studies/codex-native-managed-run.md)). 나머지 서술은 설계 기준이다.
- 후속 구현 대조에서 공개 `serve`·resume 연결 공백, 고정 Handle 병렬 충돌, 작업 유형 집행 누락을 확인했다. 현재 글은 실행 경계를 명시하고, 작업 유형 제한은 후속 소스에서 집행하도록 보완했다. 이전 배포 바이너리에 이 변경이 자동 반영되지는 않는다.

## 기존 자료와의 관계

2026-12-11의 실제 모델 재검증에서 단일 Codex 수정 흐름을 재실행했고, Main의 typed 위임은 실제 호출에서 발견한 Dispatch/Link 혼동을 수정한 뒤 자식 queued 생성까지 확인했다. 자동 자식 실행·팀 검토·수용의 전체 흐름은 여전히 설계 범위다.

[CS01–CS08](../../development/case-studies/feature-coverage.md)은 기능별 검증 계획과 결과를 담는 검증 매트릭스다. [HC01–HC04](../../development/case-studies/README.md)는 기능 묶음 순서로 하네스를 쌓는 구성 가이드다. 이 묶음은 둘을 대체하지 않는다. 사용자 관점의 서술이 필요할 때 이 묶음을 먼저 읽고, 실제 증거는 검증 매트릭스에서 확인한다.
