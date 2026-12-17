# Plugness Agent Ecosystem 기능 설명서

> 언어: [English](../../en/ecosystem/README.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/README.md)

이 설명서는 Plugness로 Agent 실행 환경을 **구성하고 운영하는 분**을 위한 문서입니다. 각 기능이 무엇이고, 언제 쓰며, 어떻게 설정하고, 실행 중에 어떻게 동작하는지 설명합니다.

- 설계의 이유와 배경은 [Agent Ecosystem 설계](../../reference/agent-ecosystem.md)에 있습니다.
- 기능을 실제 상황에 묶어 보려면 [케이스 스터디](../case-studies/README.md)를 읽어 보세요.
- 모든 CLI 명령과 스키마 필드의 전체 목록은 [생성 reference](../../reference/cli-and-schema.md)에 있습니다.
- YAML 작성 문법(`use`, `rules:` 축약, `$append`)은 [YAML 가이드](../yaml.md)에 있습니다.

## 장 구성

| 장 | 다루는 질문 | 주요 기능 |
|---|---|---|
| [1. 시작하기](01-getting-started.md) | 프로젝트를 어떻게 만들고 첫 실행까지 가는가? | 파일 배치, preset, `validate`·`plan`·`doctor`·`run`, 설정 병합, 스냅샷, Reader |
| [2. Agent 정의하기](02-define-agents.md) | 어떤 Agent를 어떤 작업 공간과 도구로 만드는가? | Project, Agent Domain, Agent Blueprint, Boot Brief, Agent Class, Agent Instance, Workcell, Tool Port, Agent Handle |
| [3. 경계 정하기](03-boundaries.md) | Agent가 할 수 있는 일과 볼 수 있는 것을 어떻게 제한하는가? | 집행 수준 L0–L3, Tool Fence, Action Policy, Input Shield, Output Shield, Credential Broker, `Project.limits` |
| [4. 바깥과 연결하기](04-connect-outside.md) | 웹, 내부 시스템, 사내 지식, 프로젝트 코드를 어떻게 붙이는가? | Web Gate, Egress Proxy, Private Connector, Knowledge Index, Result Cache, Extension |
| [5. 일을 맡기고 결과 받기](05-delegate-and-collect.md) | Main Agent가 일을 나누고, 결과를 검사하고, 받아들이는 흐름은? | Dispatch Table, Task Ledger, Output Check, 수용, Artifact Store, Working Context, Session Volume, Shared Workspace |
| [6. 여러 Agent를 운영하기](06-run-many-agents.md) | 요청이 몰리고 Agent가 서로 대화할 때 무엇을 쓰는가? | Intent Router, Work Dispatcher, Agent Scaler, Agent Link, Agent Hub, Budget Guard, Agent Watch, Backend |
| [7. 실행 중 개입하기](07-intervene-live.md) | 실행을 멈추지 않고 방향과 권한을 어떻게 바꾸는가? | Live Config, 변경 등급, 반영 시점, Agent Control, Human Attach |
| [8. 기록·감사·복구](08-audit-and-recover.md) | 무슨 일이 있었는지 어떻게 증명하고 어떻게 이어 가는가? | Action Trail, Run Fingerprint, 실행 시점 설정 조회, 실패 조사 순서, 재개 |
| [부록](09-appendix.md) | 한눈에 보는 표 | 변경 등급 전체표, 자주 보는 오류 코드, Agent 도구 목록, 파일 배치 |

## 먼저 알아 둘 개념

### Main Agent와 Sub-agent

Plugness 환경에는 **하나의 작업마다 하나의 Main Agent**가 있습니다. 사용자는 Main Agent에게 목표와 제약을 전달합니다. Main Agent는 일을 나눠 Sub-agent(역할을 부여받은 Agent)에게 맡기고, 결과를 검토해 받아들이며, 최종 결과에 책임을 집니다. Sub-agent는 맡은 범위 안에서 방법을 스스로 선택합니다.

Plugness는 이 둘 중 누구도 대신하지 않습니다. Plugness는 **Agent가 일하는 경계와 기록을 집행하는 하네스**입니다. 일을 나누는 판단은 Main Agent가, 경계를 정하는 판단은 설정을 작성하는 사람이 내립니다.

### 네 가지 구분

Plugness의 기능은 대부분 아래 구분 위에서 동작합니다. 이 구분을 놓치면 기능의 의미를 오해하기 쉽습니다.

| 구분 | 앞의 것 | 뒤의 것 | 나누는 이유 |
|---|---|---|---|
| 역할 / 작업 | Blueprint: 어떤 Agent인가 | Boot Brief: 이번에 무엇을 하는가 | 역할은 재사용하고 작업 조건은 매번 새로 고정합니다 |
| 선언 / 집행 | 설정에 적은 제한 | 호스트에서 실제로 막히는 제한 | 적었다고 막히는 것이 아닙니다. 집행 수준을 측정합니다 |
| 판정 / 수용 | 정책 코어가 요청의 허용 여부를 정함 | Main Agent가 결과를 받아들임 | 형식과 권한 검사를 통과해도 결과가 맞는지 여부는 따로 판단합니다 |
| 요청 / 확인 | 종료·변경·쓰기를 요청함 | 실제로 일어났음을 확인함 | 종료 요청 뒤에도 결과가 도착할 수 있고, 응답 없는 쓰기도 실제로 일어났을 수 있습니다 |

### 실행의 단위

| 단위 | 의미 | 확인 위치 |
|---|---|---|
| 작업 (task) | 이번에 달성할 일. `task_id`로 식별합니다 | `plugness ledger show TASK` |
| 시도 (attempt) | 같은 작업을 수행한 한 번의 실행. 재시도마다 새로 생깁니다 | Ledger의 `attempts` |
| 세션 (Agent Instance) | 시도를 수행하는 실제 Agent 실행 1회 | Trail의 `session`, Handle 매핑 |
| 스냅샷 (snapshot) | 검증을 통과한 변경 불가능한 설정 사본 | `validate` 출력, Run Fingerprint |
| revision | 실행 중 설정 변경(Live Config)의 버전 | `plugness live history` |

### 핵심 원칙 세 가지

1. **모델은 제안하고 Plugness가 결정합니다.** 도구 호출 하나하나를 정책 코어가 허용, 거부, 승인 요청 중 하나로 판정합니다. 프롬프트에 적은 금지 문장은 통제가 아닙니다.
2. **규칙이 없으면 거부합니다.** 규칙에 맞지 않는 요청, 검사기 오류, 확장 코드의 타임아웃은 모두 거부로 처리됩니다.
3. **기록한 다음 실행합니다.** 모든 판정과 행동은 먼저 추가 전용 감사 기록(Action Trail)에 남깁니다. 기록에 실패하면 실행하지 않습니다.

## 이 설명서의 표기

- **실행 중 변경**은 각 설정 항목을 세션 중에 바꿀 수 있는지를 나타냅니다. 등급(불변, 축소만, 승인, 자유)과 반영 시점(P1 다음 판정, P2 다음 turn, P3 다음 주기, P4 다음 세션)으로 표기합니다. 자세한 뜻은 [7장](07-intervene-live.md#72-변경-등급)에 있습니다.
- 필드 표의 기본값과 변경 등급은 `spec/ir/*.schema.json`에서 가져왔습니다.
- 예시 설정은 2026-12-11 빌드 CLI의 `validate`로 확인했습니다. **출력 예시**는 형태를 보여주기 위한 것입니다. Agent는 비결정적이므로 문장과 순서는 실행마다 다릅니다.
- 이 설명서의 기능은 Codex와 Claude Code에서 같은 설정으로 동작합니다. 호스트마다 다른 점은 해당 절에 적었습니다. OS 수준 격리(L3)와 셸의 네트워크 사용에는 컨테이너 이미지가 필요합니다([1장](01-getting-started.md#컨테이너로-l3-격리하기)).
