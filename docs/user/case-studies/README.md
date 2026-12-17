# Plugness 케이스 스터디

> 언어 : [English](../../en/case-studies/README.md) | **한국어** | [简体中文](../../zh-CN/case-studies/README.md)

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

여섯 편의 케이스는 모두 같은 다섯 단계로 전개됩니다.

1. **등장인물과 상황** : 주인공이 누구이며 무엇을 해결하려는지 소개합니다.
2. **Plugness 없이 하면 생기는 사고** : 기존 도구나 수동 스크립트로 대체했을 때 벌어지는 실제 사고를 짚습니다.
3. **Best practice** : 문제를 막아 주는 실제 설정 파일, 실행 명령, 대표 출력을 함께 제시합니다.
4. **사고를 막은 원리** : 앞선 설정이 각 사고를 어떻게 차단했는지 핵심 원리만 번호별로 정리합니다.
5. **이 케이스의 경계** : Plugness가 대신하지 않는 영역을 분명히 선 긋고 마무리합니다.

## 기능 배치 원칙

각 케이스에는 **핵심 질문이 하나**만 담겨 있습니다. 기능은 해당 케이스에서 깊게 다루는 **주요 기능**(케이스당 5~8개)과, 한 줄로 언급하고 대표 케이스로 연결하는 **연관 기능**으로 나눕니다.

모든 기능은 대표 케이스가 정확히 하나뿐이므로, 여섯 편을 모두 읽으면 전체 기능을 빠짐없이 한 번씩 깊게 이해할 수 있습니다.

또한 2절에서 다룬 사고마다 3절의 설정 조각이 하나 이상 대응하도록 구성했습니다. 사고와 대응하지 않는 기능은 넣지 않았습니다.

## 기능별 대표 케이스

각 기능이 어느 케이스에서 주로 다뤄지는지 영역별로 정리했습니다. 괄호 안은 함께 참고할 케이스입니다.

- **공간과 관계**
  - Agent Domain(**F**), Agent Link(**F**), Agent Hub(**F**, 참고 D)
  - Workcell(**A**, 참고 E), Tool Port(**A**), Dispatch Table(**A**)
  - Private Connector(**B**), Agent Handle(**D**, 참고 E)
  - Web Gate(**C**), Egress Proxy(**C**, 참고 F)
- **경계와 권한**
  - Tool Fence(**A**, 참고 E), Action Policy(**B**, 참고 E·F)
  - Input Shield(**C**, 참고 B), Output Shield(**B**, 참고 A)
  - Credential Broker(**B**, 참고 F)
- **실행**
  - Agent Blueprint(**A**), Boot Brief(**A**, 참고 E), Agent Instance(**A**), Output Check(**A**, 참고 C·E)
  - Agent Class(**C**, 참고 E), Result Cache(**C**)
  - Intent Router(**D**), Work Dispatcher(**D**), Agent Scaler(**D**)
- **정보**
  - Artifact Store(**A**, 참고 F), Shared Workspace(**C**), Knowledge Index(**C**)
  - Task Ledger(**D**, 참고 B·E), Working Context(**E**), Session Volume(**E**)
- **관찰과 개입**
  - Human Attach(**B**, 참고 E), Agent Watch(**D**), Budget Guard(**D**, 참고 C·E)
  - Agent Control(**E**), Action Trail(**F**, 참고 B·E)
- **설정과 원칙**
  - YAML 룰 빌더와 충돌 진단(**A**), Reader(**A**, 참고 F)
  - 기본 거부(**B**), 집행 수준 측정과 `doctor`(**C**, 참고 A)
  - Backend 교체와 라이브러리 진입점(**D**), Live Config 등급과 반영 시점(**E**)
  - 설정 병합 순서와 `Project.limits`(**F**), 확장 코드(**F**, 참고 B), Run Fingerprint(**F**, 참고 A)
- **Ecosystem 개념**
  - 역할·작업·인스턴스·시도(**A**), 제출과 수용(**A**), SDK 선택(**A**, 참고 E)
  - 응답 없는 외부 변경(**B**), 데이터와 지시의 구분(**C**, 참고 B), 병렬화와 단일 작성자(**C**)
  - 실패 원인 구분(**D**), 종료 요청과 늦은 결과(**E**), Main 재시작과 소유권(**E**)

## 설정과 출력에 대한 약속

- 설정 파일은 `plugness/v1alpha1` 스키마(`spec/ir/*.schema.json`)를 따릅니다. Blueprint의 `tools`에는 호스트 내장 도구와 `<connector>.<tool>`만 적으며, `plugness_*` 도구는 역할에 따라 Plugness가 자동으로 붙입니다.
- 명령은 현재 CLI(`plugness --help`)와 Node 바인딩(`plugness` 패키지) 이름을 사용합니다. 담당을 직접 정할 때는 `tasks.delegate`를, Plugness가 고르게 하려면 `tasks.submit`을 씁니다.
- **출력은 예시입니다.** Agent는 비결정적이므로 문장과 순서는 매번 달라질 수 있습니다. 바뀌지 않는 것은 판정(허용·거부·승인 요청)과 상태 전이입니다.
- 초기 설정 블록은 2026-12-11 빌드 CLI의 `validate`로 검사했습니다. CS-E의 Command Connector 쓰기 도구에는 `PLG-6014` 경고가 남습니다(CS-E 본문 참고).
- 각 케이스 머리에 검증 상태를 적었습니다. 2026-12-16에 여섯 편 전체를 Codex와 Claude Code에서 모의 모델로 실행했고, CS-A의 단일 구현자 흐름은 실제 모델로도 검증했습니다([실행 기록](../../development/case-studies/codex-native-managed-run.md)).
- `plugness-core` 0.1.5 이하 배포판에는 팀 실행, `serve` 자동 배정, `run --resume`, Claude Code 실행이 들어 있지 않습니다. 이 묶음은 그다음 버전을 기준으로 합니다.

## 기존 자료와의 관계

[CS01–CS08](../../development/case-studies/feature-coverage.md)은 기능별 검증 계획과 결과를 담는 검증 매트릭스입니다.

[HC01–HC04](../../development/case-studies/README.md)는 기능 묶음 순서로 하네스를 쌓는 구성 가이드입니다. 이 묶음은 둘을 대체하지 않습니다.

사용자 관점의 서술이 필요할 때 이 묶음을 먼저 읽고, 실제 증거는 검증 매트릭스에서 확인하세요.
