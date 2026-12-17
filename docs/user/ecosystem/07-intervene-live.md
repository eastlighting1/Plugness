# 7. 실행 중 개입하기

> 언어 : [English](../../en/ecosystem/07-intervene-live.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/07-intervene-live.md)

이 장에서는 실행을 멈추거나 재시작하지 않고 방향, 권한, 능력을 바꾸는 기능을 다룹니다.

Live Config는 실행 중에 바꿀 수 있는 설정 변경을 보관하며, 변경 등급과 반영 시점이 각 항목의 허용 방향과 적용 타이밍을 규정합니다. 운영자가 세션을 직접 제어할 때는 Agent Control을, 사람의 확인과 승인이 필요할 때는 Human Attach를 사용합니다.

## 7.1 Live Config

**Live Config는 실행 중에 바꿀 수 있는 항목만 담는 변경 저장소입니다.** 세션의 시작 구성(스냅샷)은 그대로 두고, 그 위에 허용된 변경만 얹습니다.

### 명령

```sh
plugness live get --scope domain --id shop
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
plugness live set "Check/code-check:spec.retries" 0 --scope session --id s-impl-0412
plugness live history --scope domain --id shop
```

Live Config 명령을 쓸 때는 네 가지 규칙을 따릅니다.

- **키 형식** : `<Kind>/<이름>:spec.<키 경로>` 형식을 따릅니다(예 : `Egress/research-net:spec.allow`, `Policy/migrator-policy:spec.rules`, `Budget/devassist-budget:spec.limits.day_usd`). Agent Control용 예약 키는 `control.stop`, `control.pause`, `control.steer`, `control.class`입니다.
- **값 형식** : JSON으로 넘기므로 문자열은 `'"300"'`처럼 따옴표를 포함해 적습니다.
- **적용 범위** : `--scope domain --id <domain>` 또는 `--scope session --id <session>`으로 지정하며, 같은 키가 둘 다 있으면 세션 값이 우선합니다.
- **승인 등급 확대** : 확대 변경을 요청하면 승인 요청 ID가 출력되며, `plugness approve <요청 ID>`로 승인하면 값이 적용되므로 명령을 다시 실행할 필요가 없습니다.

라이브러리에서는 `plugness.live.set({...})`와 `plugness.live.get({...})`를 씁니다.

### 저장과 기록

Live Config의 상태는 프로젝트 아래 세 위치에 나누어 저장됩니다. `.plugness/live/` 디렉터리는 Git에 넣지 마세요.

- `.plugness/live/domain/<domain>.yaml` : Domain 범위 값
- `.plugness/live/session/<session>.yaml` : 세션 범위 값
- `.plugness/live/history.jsonl` : 모든 변경 이력 (추가 전용)

받아들여진 변경마다 **revision**이 1씩 오릅니다. 카운터는 프로젝트 전체에 하나뿐이며 재사용하지 않습니다.

이력에는 revision, 시각, 범위, 수행자, 키별 이전·이후 값, 승인 ID가 남고, 같은 변경은 Action Trail에 `config_change`로도 기록됩니다.

모든 쓰기는 임시 파일 작성 뒤 이름 바꾸기와 프로세스 간 잠금을 이용한 원자적 갱신으로 처리되며, 잠금을 2초 안에 얻지 못하면 `PLG-9047` 오류가, 파일 교체에 실패하면 `PLG-9048` 오류가 발생합니다.

### 판정이 Live Config를 읽는 방식

Plugness는 파일 감시를 쓰지 않고 **판정할 때마다 Live Config를 직접 읽습니다.** 판정 한 번은 하나의 revision만 쓰고 판정 기록에 그 revision을 남기므로, 같은 revision과 같은 입력은 언제나 같은 판정을 냅니다. 해시 불일치나 파싱 실패로 Live 파일이 손상되면 그 범위의 모든 판정이 `PLG-9004` 오류로 거부되며, 이력이 온전하다면 다음 시작 때 이력에서 상태 파일을 다시 만듭니다.

### 거부되는 변경

허용되지 않은 변경 시도는 즉시 거부되며 revision을 쓰지 않습니다.

- `PLG-9044` : 불변 항목이나 등급이 정의되지 않은 항목을 바꾸려 함
- `PLG-9045` : 시작 값보다 느슨하게 바꾸려 함 (`relaxation_beyond_start`)
- `PLG-9046` : `--approval`로 넘긴 승인 ID가 없거나 이미 쓰였거나 다른 변경의 승인임
- `PLG-9050` : 이미 끝난 세션을 대상으로 변경을 시도함

## 7.2 변경 등급

모든 설정 항목은 네 등급 중 하나에 속하며, 항목별 등급은 스키마에 고정되어 있습니다. 전체 목록은 [부록 A](09-appendix.md#a-실행-중-변경-전체표)에서 확인할 수 있습니다.

- **불변** : 세션 중에 바꿀 수 없고 새 세션에서만 반영됩니다. Blueprint의 도구·Fence·지시문, Brief, Domain, Workcell, Connector 스키마, Knowledge가 해당합니다.
- **축소만** : 더 엄격한 방향의 변경은 즉시 허용되고 시작 값으로 되돌릴 수도 있지만, 시작 값보다 느슨하게는 바꿀 수 없습니다. Policy 규칙, Egress 허용 목록, Shield 규칙, `web: on → off`, 위임 표, Link, `max_turns`, Check 재시도가 대표적입니다.
- **승인** : 확대 방향에 Human Attach의 승인 기록이 필요합니다. Class의 모델·`effort`와 Budget 상한이 여기에 속합니다.
- **자유** : 보안 경계와 관계없는 값으로 양방향 변경이 가능합니다. 라우팅 표, 알람 임계값, 캐시 TTL, 배정·확장 파라미터, 승인 시한, 비밀값(키 회전)을 포함합니다.

### 축소만 항목의 계산

Plugness는 시작 값과 Live 값을 함께 평가하므로 Live에 무엇을 써도 유효 값은 시작 값보다 느슨해지지 않습니다.

- 허용 목록 같은 집합은 `시작 값 ∩ Live 값`으로 교집합을, 거부 패턴 목록은 `시작 값 ∪ Live 값`으로 합집합을 취합니다.
- 크기나 횟수 같은 상한은 `min(시작 값, Live 값)`을, 임계값 같은 하한은 `max(시작 값, Live 값)`을 적용합니다.
- 판정 규칙은 시작 정책과 Live 정책을 모두 평가해 더 엄격한 판정(`deny > ask > allow`)을 고릅니다.

예를 들어 시작 정책이 스테이징 마이그레이션을 `ask`로 두었다면 Live로 `deny`로 좁힐 수 있고 다시 `ask`로 되돌릴 수 있지만 `allow`로는 갈 수 없습니다. 되돌리기도 이력에 수행자와 함께 남습니다.

## 7.3 반영 시점

| 시점 | 뜻 | 대표 항목 |
|---|---|---|
| **P1** 다음 판정 | 다음 도구 판정·프록시 요청·검사부터 (진행 중인 turn 안에서도 반영) | Policy 축소, Egress 축소, Shield, 위임 표, Link, `control.stop`, 승인 시한, 비밀값 |
| **P2** 다음 turn | 현재 turn이 끝나고 다음 입력을 보내기 전 | Steering, pause, Class 변경, `max_turns`, Budget 상한 |
| **P3** 다음 주기 | 세션 밖 계층(배정기, Scaler, Hub, Watch)의 다음 실행 | 라우팅 표, 배정·확장 파라미터, 알람 임계값, 캐시 TTL |
| **P4** 다음 세션 | 새 세션부터 | 모든 불변 항목, 시작 값보다 느슨한 변경 |

### 호스트별 차이

Claude Code와 Codex 두 호스트에서 반영 시점은 같고 반영하는 방법만 다릅니다. P1 시점의 경우 Claude Code에서는 hook이 도구 호출마다 Live Config를 읽고, Codex에서는 Plugness가 파일·셸·웹·Connector 도구를 직접 제공하며 호출마다 Live Config를 읽습니다.

P2 시점에는 Claude Code가 세션을 유지한 채 다음 입력 전에 모델과 `effort`를 바꾸는 반면, Codex는 다음 turn을 시작할 때 새 모델과 `effort`를 전달합니다. Steering은 두 호스트 모두 `<plugness-directive rev="r">` 블록으로 다음 입력 앞에 붙습니다.

> **설계 팁.** DB 마이그레이션이나 배포처럼 실행 중 통제가 중요한 동작은 셸 대신 Command Connector로 노출하세요. 실행할 명령과 인자의 모양이 설정에 고정되므로 정책 규칙이 단순해지고 빠뜨리는 경우가 줄어듭니다.

### Turn 루프

Plugness는 turn마다 Live Config를 읽어 P2 변경분을 반영하고, turn 안의 개별 판정에서는 P1을 적용하며, turn 종료 후 예산 갱신과 Output Check까지 아래 순서로 실행합니다.

```mermaid
flowchart TD
  R["Live Config 읽기 (revision r)"] --> C{"r > 마지막 반영 revision?"}
  C -->|"예"| D["P2 변경분 계산 및 등급 규칙 검증"]
  D --> A["호스트에 반영 후 Action Trail에 config_applied(r) 기록"]
  C -->|"아니오"| I["다음 입력 조립 (사용자 입력 + 활성 Steering)"]
  A --> I
  I --> T["turn 실행 (판정마다 Live Config 읽기: P1)"]
  T --> B["turn 종료 후 사용량으로 Budget Guard 갱신"]
  B --> O{"완료 보고 있음?"}
  O -->|"예"| OC["Output Check 실행"]
  O -->|"아니오"| R
```

## 7.4 Agent Control

**Agent Control은 실행 중인 Agent에 개입하는 고정된 다섯 명령입니다.** Live Config 변경의 주 경로입니다.

| 명령 | 효과 | 반영 |
|---|---|---|
| `stop` | 이후의 모든 도구 판정을 거부하고 세션을 종료 | P1 |
| `pause` | 다음 turn을 시작하지 않음 (작업은 `waiting(paused)`) | P2 |
| `resume` | 일시 정지를 해제 | P2 |
| `steer` | 지시를 다음 입력 앞과 압축 뒤 재주입 블록에 추가 | P2 |
| `change-class` | Class 변경 (확대는 승인 필요) | P2 |

```sh
plugness control stop s-mig-07
plugness control pause s-mig-07
plugness control resume s-mig-07
plugness control steer s-lead "금액 컬럼은 Decimal을 유지한다"
plugness control change-class s-mig-11 worker-strong
```

### Steering

Steering은 **Brief를 바꾸지 않습니다.** 별도 블록으로 붙으며, 목표 자체를 바꾸려면 새 세션을 시작해야 합니다. Agent가 지시를 읽기 전에 일을 끝내면 결과를 내기 전에 한 turn을 더 돌아 지시를 읽고, `max_turns`를 다 썼으면 그대로 끝납니다.

한 지시는 4096바이트 이하, 세션당 활성 지시는 8개 이하로 제한되며 넘으면 `PLG-9068` 오류로 거부됩니다.

지시를 거두려면 `resume`에 지시 ID를 붙이세요. 다음 입력과 다음 재주입 블록에서 빠지며, 없는 ID를 넘기면 `PLG-9040` 오류가 발생합니다.

```sh
plugness control resume s-lead --clear-steer steer-3
```

Main Agent에게 준 지시는 Main이 이후 만드는 Brief에 반영할 수 있습니다. 이미 실행 중인 Sub-agent에게도 적용하려면 그 세션에 따로 보내세요.

### 처리 순서

명령은 네 단계로 처리되며 앞 단계가 실패하면 아무것도 적용하지 않습니다.

1. 발행자 확인 (허용되지 않은 발행자는 `PLG-9039` 오류)
2. Action Trail에 `control` 기록
3. 세션 범위 Live Config에 `config_change` 기록
4. 세션에 적용

### 설정

```yaml
# plugness.yaml (일부)
spec:
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
```

`allow`는 허용할 명령을 정하며 기본값은 다섯 명령 모두입니다.

`issuers`는 명령을 낼 수 있는 주체로 기본값은 `[operator]`이며, `main_agent`를 넣으면 Main Agent가 `plugness_control` 도구로 자기 Sub-agent에 명령할 수 있습니다.

`stop_grace`(기본값 `10s`)는 `stop` 후 호스트 프로세스를 강제 종료하기 전 유예 시간입니다.

다섯 개 밖의 명령은 `PLG-9038` 오류로, 이미 멈춘 세션을 `pause`하는 것처럼 현재 상태에서 낼 수 없는 명령은 `PLG-9040` 오류로 실패합니다.

### 라이브러리

```ts
const session = plugness.session("s-mig-07");
await session.control.steer("금액 컬럼은 Decimal을 유지한다");
await session.control.changeClass("worker-strong");
await session.control.pause();
```

## 7.5 Human Attach

**Human Attach는 사람이 실행 중인 일에 들어가 확인, 승인, 인계를 하는 경로입니다.**

승인이 필요한 상황은 여섯 가지 경로에서 Human Attach 대기열로 모입니다.

- Policy 판정이 `ask`로 나온 경우
- Input Shield에서 `on_flag: ask`가 걸린 경우
- 실행 중에 `change-class`로 Class를 확대하는 경우
- 실행 중에 Budget 상한을 확대하는 경우
- Intent Router가 담당 Blueprint를 정하지 못한 경우 (`human_review`)
- 실행 여부가 불확실한 Connector 쓰기를 조정해야 하는 경우 (`reconcile`)

```mermaid
sequenceDiagram
  participant Agent
  participant Plugness
  participant Human as 운영자
  Agent->>Plugness: 승인 필요한 호출 요청
  Plugness->>Plugness: 작업 상태를 waiting(approval)로 전환
  Plugness->>Human: 알림 전송 (stdout, file, webhook)
  alt 시한 내 승인
    Human->>Plugness: plugness approve (사유 기록)
    Plugness->>Agent: 멈춰 있던 호출 그대로 실행
  else 시한 내 거부 또는 시한 초과 (PLG-9014)
    Human-->>Plugness: plugness deny (또는 시한 만료)
    Plugness->>Agent: 거부 이유를 도구 결과로 전달
  end
```

### 처리

```sh
plugness approve --list
plugness approve apr-15 --reason "오배송 사진 확인, 39,000원 환불"
plugness deny apr-16
```

```text
apr-15  support@cs  orders.issue_refund {amount: 39000, order_id: ORD-20261203}  rule refund-policy/refund-needs-human  expires in 9m
```

승인을 기다리는 동안 Agent는 그 호출에서 멈추고 작업은 `waiting(approval)` 상태가 됩니다. 승인하면 멈춰 있던 호출이 그대로 실행되고, 거부하면 거부 이유가 도구 결과로 전달되며 두 호스트 모두 동일하게 동작합니다.

목록에 보이는 인자는 비밀값을 가린 것이며, `retention.payload: hash_only`면 인자를 보여 주지 않습니다.

`notify: webhook`이면 요청이 생길 때마다 `notify_target`으로 JSON을 POST하고, `stdout`은 `run`이나 `serve`를 실행한 터미널에 출력합니다.

**시한이 지나면 `PLG-9014` 오류로 거부**되며 대답하지 않은 요청이 허용으로 바뀌는 일은 없습니다. 승인·거부와 사유는 모두 Action Trail에 기록됩니다.

승인 권한이 없는 주체는 `PLG-9043` 오류로 결정할 수 없고, 운영자 연산에는 운영자 토큰이 필요하며 빠지면 `PLG-9049` 오류가 발생합니다.

Agent에게는 승인 도구가 주어지지 않으며, 없는 요청은 `PLG-9041` 오류로, 이미 결정된 요청은 `PLG-9042` 오류로 거부됩니다.

### 설정

```yaml
# plugness.yaml (일부)
spec:
  approvals:
    timeout: 10m
    grant_ttl: 10m
    notify: webhook
    notify_target: https://chat.internal.example/hooks/cs-approvals
```

`timeout`(기본값 `15m`)은 승인 시한으로 실행 중 변경은 자유, P1(다음 요청)입니다.

`grant_ttl`(기본값 `10m`, 자유, P1)은 승인받은 호출을 다시 시도해야 하는 호스트에서 쓰는 1회용 승인의 수명이지만, 현재 지원하는 두 호스트는 호출이 승인을 직접 기다리므로 동작에 영향을 주지 않습니다.

알림 방식인 `notify`(기본값 `stdout`, `file`·`webhook` 선택 가능)와 `notify_target`은 불변입니다.

### 라이브러리에서 승인 받기

```ts
const session = await plugness.run({
  blueprint: "support-agent",
  brief_file: "tasks/ticket-8812.yaml",
  host: "claude",
  onApproval: async (request) => {
    // request: requestId, tool, command, summary, expires
    if (await askHumanInChat(request.summary)) await request.allow();
    else await request.deny("상담원이 거절함");
  },
});
```

---

**이전 장** : [6장. 여러 Agent를 운영하기](06-run-many-agents.md) | **다음 장** : [8장. 기록·감사·복구](08-audit-and-recover.md)에서 Action Trail, Run Fingerprint, 실행 시점 설정 조회, 실패 조사 순서, 재개를 다룹니다.
