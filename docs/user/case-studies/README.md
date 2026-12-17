# Plugness 케이스 스터디

> 언어: [English](../../en/case-studies/README.md) | **한국어** | [简体中文](../../zh-CN/case-studies/README.md)

이 묶음은 **Plugness를 도입하고 운영하는 사람**의 입장에서 Plugness를 설명합니다. 각 케이스는 기능 목록이 아니라 한 사람이 실제로 겪는 하루에서 출발합니다. 업무를 맡기는 사람(상담원, 팀장, 감사 담당자)은 상황 안의 등장인물로 나옵니다.

설계 배경은 [Agent Ecosystem 설계](../../reference/agent-ecosystem.md)에서, 기능별 설정과 동작은 [Agent Ecosystem 사용 설명서](../ecosystem/README.md)에서 확인할 수 있습니다.

## 읽는 순서와 구성

| 케이스 | 주인공 | 핵심 질문 |
|---|---|---|
| [CS-A 처음으로 Agent 팀에 버그 수정을 맡기기](cs-a-first-agent-team.md) | 박서연, 5인 커머스 스타트업 백엔드 리드 | Agent 팀을 처음 믿고 맡기려면 무엇을 고정해야 할까요? |
| [CS-B 고객 데이터를 다루는 상담 자동화](cs-b-customer-data.md) | 김도윤, 리빙 커머스 CS 플랫폼 개발자 | 고객 데이터와 돈이 걸린 행동을 Agent에게 맡겨도 될까요? |
| [CS-C 웹과 사내 지식을 결합한 주간 리포트](cs-c-web-research.md) | 최하은, 전략기획팀 AI 엔지니어 | 열린 인터넷을 읽게 하면서 오염과 비용을 막으려면 어떻게 해야 할까요? |
| [CS-D 하루 수백 건을 처리하는 상주 개발 지원 서비스](cs-d-resident-service.md) | 이준호, SaaS 회사 개발자 플랫폼팀 SRE | 사람이 지켜보지 않는 Agent 서비스를 어떻게 운영할까요? |
| [CS-E 사흘짜리 마이그레이션 중 개입하기](cs-e-live-intervention.md) | 한지민, 결제 플랫폼 테크리드 | 실행 중인 Agent의 방향과 권한을 멈추지 않고 바꿀 수 있을까요? |
| [CS-F 여러 팀이 공유하는 Agent 플랫폼과 감사](cs-f-shared-platform-audit.md) | 오현우, 핀테크 플랫폼 거버넌스 엔지니어 | 여러 팀의 Agent를 하나의 기준으로 묶고 나중에 증명할 수 있을까요? |

A는 가장 작은 출발점입니다. B와 C는 경계(데이터, 외부 입력)를 넓힙니다. D와 E는 운영(상주, 개입)을 다룹니다. F는 조직 단위로 확장합니다. 순서대로 읽지 않아도 괜찮지만, 뒤의 케이스에서는 앞에서 설명한 기능을 한 줄로만 언급하고 링크로 연결합니다.

## 각 케이스의 틀

여섯 편의 케이스는 모두 같은 다섯 단계로 전개됩니다. 먼저 **1. 등장인물과 상황**에서 주인공이 누구이며 지금 무엇을 해결하려는지 소개합니다. 이어 **2. Plugness 없이 하면**에서는 대체 수단이 있을 때 겪는 어려움과, 없을 때 벌어지는 실제 사고를 짚어 봅니다. **3. Best practice**에서는 문제를 막아 주는 실제 설정 파일과 명령, 그리고 기대할 수 있는 대표 출력을 함께 제시합니다. **4. 톺아보기**에서는 앞선 설정을 목적 단위의 조각으로 나누어 각 설정이 무엇을 수행하고 왜 필요한지 차근차근 설명합니다. 마지막으로 **5. 이 케이스의 경계**에서 Plugness가 대신하지 않는 영역을 분명히 선 긋고 마무리합니다.

## 기능 배치 원칙

각 케이스에는 **핵심 질문이 하나**만 담겨 있습니다. 기능은 톺아보기에서 깊게 다루는 **주연**(케이스당 5~8개)과, 한 줄로 언급하고 주연 케이스로 링크하는 **조연**으로 나눕니다. 모든 기능은 주연으로 다루는 케이스가 정확히 하나뿐이므로, 여섯 편을 모두 읽으면 전체 기능을 빠짐없이 한 번씩 깊게 이해할 수 있습니다.

또한 2절에서 다룬 사고마다 3절의 설정 조각이 하나 이상 대응하도록 구성했습니다. 사고와 대응하지 않는 기능은 넣지 않으며, "이 팀에게 이 기능을 꺼도 된다고 말할 수 있는가?"라는 질문에 "예"라고 답할 수 있는 기능 역시 Best practice의 기준에 따라 제외했습니다.

## 기능별 주연 케이스

각 기능이 어느 케이스에서 주연으로 다뤄지는지 영역별로 정리하면 다음과 같습니다. 괄호 안은 조연으로 등장하는 케이스입니다.

**공간과 관계**에서는 Agent Domain(**F**), Workcell(**A**, 조연 E), Tool Port(**A**), Agent Handle(**D**, 조연 E), Dispatch Table(**A**), Web Gate(**C**), Egress Proxy(**C**, 조연 F), Private Connector(**B**), Agent Link(**F**), Agent Hub(**F**, 조연 D)를 다룹니다. **경계와 권한**은 Tool Fence(**A**, 조연 E), Action Policy(**B**, 조연 E·F), Input Shield(**C**, 조연 B), Output Shield(**B**, 조연 A), Credential Broker(**B**, 조연 F)로 구성됩니다.

**실행** 영역은 Agent Blueprint(**A**), Boot Brief(**A**, 조연 E), Agent Class(**C**, 조연 E), Agent Instance(**A**), Intent Router(**D**), Work Dispatcher(**D**), Result Cache(**C**), Agent Scaler(**D**), Output Check(**A**, 조연 C·E)가 맡습니다. **정보** 영역은 Working Context(**E**), Session Volume(**E**), Shared Workspace(**C**), Artifact Store(**A**, 조연 F), Task Ledger(**D**, 조연 B·E), Knowledge Index(**C**)로 나뉩니다. **관찰과 개입**에서는 Agent Watch(**D**), Action Trail(**F**, 조연 B·E), Agent Control(**E**), Human Attach(**B**, 조연 E), Budget Guard(**D**, 조연 C·E)를 살펴봅니다.

**설정과 원칙**에서는 YAML 룰 빌더와 충돌 진단(**A**), Reader(**A**, 조연 F), 집행 수준 측정과 `doctor`(**C**, 조연 A), 설정 병합 순서(D8)와 `Project.limits`(**F**), 확장 코드(D9)(**F**, 조연 B), Backend 교체(D10)와 라이브러리 진입점(**D**), Live Config 등급과 반영 시점(**E**), Run Fingerprint(**F**, 조연 A), 기본 거부(D2)(**B**)를 설명합니다. 마지막으로 **Ecosystem 개념**에서는 역할·작업·인스턴스·시도(**A**), 제출과 수용(**A**), 데이터와 지시의 구분(**C**, 조연 B), 응답 없는 외부 변경(**B**), 병렬화와 단일 작성자(**C**), 실패 원인 구분(**D**), 종료 요청과 늦은 결과(**E**), Main 재시작과 소유권(**E**), SDK 선택(**A**, 조연 E)을 깊이 있게 다룹니다.

## 설정과 출력에 대한 약속

- 설정 파일은 `plugness/v1alpha1` 스키마(`spec/ir/*.schema.json`)를 따릅니다. 스키마에 없는 필드는 쓰지 않았습니다. Blueprint의 `tools`에는 호스트 내장 도구와 `<connector>.<tool>`만 적습니다. `plugness_*` 도구는 역할에 따라 Plugness가 자동으로 붙입니다.
- 명령은 현재 CLI(`plugness --help`)와 Node 바인딩(`plugness` 패키지)의 이름을 사용합니다. `live set`은 실제 형식(`live set "<Kind>/<이름>:spec.<키 경로>" <JSON 값>`)을 따릅니다. 담당을 직접 정할 때는 `tasks.delegate`에 Blueprint를 적고, 담당을 Plugness가 고르게 하려면 `tasks.submit`을 씁니다. `read` 응답과 Connector 경로·`argv`의 `{변수}` 치환은 설명용으로 줄여 표기합니다.
- **출력은 예시입니다.** Agent는 비결정적이므로 같은 설정에서도 문장과 순서는 달라집니다. 예시는 "이런 형태의 결과가 나온다"를 보여주기 위한 것입니다. JSON은 핵심 필드만 남기고 줄였습니다. 바뀌지 않는 것은 판정(허용, 거부, 승인 요청)과 상태 전이입니다.
- 초기 설정 블록은 2026-12-11 빌드 CLI(`dist/m7-windows-x64-validated`)의 `validate`로 검사했습니다. 문서에 생략된 참조 대상(일부 Policy·Check 등)은 임시 파일로 채웠으며, 후속 변경한 CS-A/C도 같은 방식으로 재검사했습니다. 본문의 digest는 설정 변경 전 예시일 수 있습니다. CS-E의 Command Connector 쓰기 도구에는 PLG-6014 경고가 남습니다(CS-E 본문 참고).
- 각 케이스 머리에 검증 상태를 적었습니다. `실제 실행`은 실제 모델로, `모의 모델 실행`은 정해진 응답을 주는 시험용 모델 서버로 확인했다는 뜻입니다. 2026-12-16에 여섯 편의 흐름을 Codex와 Claude Code에서 모의 모델로 실행했습니다. 실제 모델로 확인한 범위는 CS-A의 단일 구현자 흐름입니다([실행 기록](../../development/case-studies/codex-native-managed-run.md)).
- `plugness-core` 0.1.5 이하의 배포판에는 팀 실행, `serve`의 자동 배정, `run --resume`, Claude Code 실행이 들어 있지 않습니다. 이 글은 그다음 버전을 기준으로 합니다.

## 기존 자료와의 관계

[CS01–CS08](../../development/case-studies/feature-coverage.md)은 기능별 검증 계획과 결과를 담는 검증 매트릭스입니다. [HC01–HC04](../../development/case-studies/README.md)는 기능 묶음 순서로 하네스를 쌓는 구성 가이드입니다. 이 묶음은 둘을 대체하지 않습니다. 사용자 관점의 서술이 필요할 때 이 묶음을 먼저 읽고, 실제 증거는 검증 매트릭스에서 확인하세요.
