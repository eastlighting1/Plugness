# 7. 실행 중 개입하기

> 언어: [English](../../en/ecosystem/07-intervene-live.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/07-intervene-live.md)

이 장에서는 실행을 멈추거나 재시작하지 않고 방향, 권한, 능력을 바꾸는 기능을 다룹니다.

| 기능 | 하는 일 |
|---|---|
| [Live Config](#71-live-config) | 실행 중 바꿀 수 있는 설정 항목의 변경 저장소 |
| [변경 등급](#72-변경-등급) | 항목마다 바꿀 수 있는 방향 |
| [반영 시점](#73-반영-시점) | 변경이 언제 효과를 내는지 |
| [Agent Control](#74-agent-control) | 정지, 일시 정지, 재개, 지시 추가, 등급 변경 |
| [Human Attach](#75-human-attach) | 사람의 확인과 승인 |

## 7.1 Live Config

**Live Config는 실행 중에 바꿀 수 있는 항목만 담는 변경 저장소입니다.** 세션의 시작 구성(스냅샷)은 그대로 두고, 그 위에 허용된 변경만 얹습니다.

### 명령

```sh
plugness live get --scope domain --id shop
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
plugness live set "Check/code-check:spec.retries" 0 --scope session --id s-impl-0412
plugness live history --scope domain --id shop
```

- **키**는 `<Kind>/<이름>:spec.<키 경로>` 형식입니다. 예: `Egress/research-net:spec.allow`, `Policy/migrator-policy:spec.rules`, `Budget/devassist-budget:spec.limits.day_usd`. Agent Control용 예약 키는 `control.stop`, `control.pause`, `control.steer`, `control.class`입니다.
- **값**은 JSON입니다. 문자열은 `'"300"'`처럼 따옴표를 포함해 적습니다.
- **범위**는 `--scope domain --id <domain>` 또는 `--scope session --id <session>`입니다. 같은 키가 둘 다 있으면 세션 값이 우선합니다.
- 승인 등급의 확대 변경은 승인 요청을 만들고 요청 ID를 출력합니다. `plugness approve <요청 ID>`로 승인하면 그때 값이 적용되므로 명령을 다시 실행할 필요는 없습니다.

라이브러리에서는 `plugness.live.set({...})`, `plugness.live.get({...})`를 씁니다.

### 저장과 기록

| 위치 | 내용 |
|---|---|
| `.plugness/live/domain/<domain>.yaml` | Domain 범위 값 |
| `.plugness/live/session/<session>.yaml` | 세션 범위 값 |
| `.plugness/live/history.jsonl` | 모든 변경의 이력 (추가 전용) |

- 받아들여진 변경마다 **revision**이 1씩 오릅니다. 프로젝트 전체에 카운터가 하나이며 재사용하지 않습니다.
- 이력에는 revision, 시각, 범위, 수행자, 키별 이전·이후 값, 승인 ID가 남습니다. 같은 변경은 Action Trail에 `config_change`로도 기록됩니다.
- 쓰기는 원자적입니다(임시 파일 → 이름 바꾸기, 프로세스 간 잠금). 잠금을 2초 안에 얻지 못하면 PLG-9047, 교체에 실패하면 PLG-9048이 발생합니다.
- `.plugness/live/`는 git에 넣지 마세요.

### 판정이 Live Config를 읽는 방식

- 파일 감시를 쓰지 않고 **판정할 때마다 직접 읽습니다.**
- 판정 한 번은 하나의 revision만 쓰고 판정 기록에 그 revision을 남깁니다. 같은 revision과 같은 입력은 언제나 같은 판정을 냅니다.
- Live 파일이 손상되면(해시 불일치, 파싱 실패) 그 범위의 모든 판정이 거부됩니다(PLG-9004). 이력이 온전하면 다음 시작 때 이력에서 다시 만듭니다.

### 거부되는 변경

| 코드 | 상황 |
|---|---|
| PLG-9044 | 불변 항목, 또는 등급이 정의되지 않은 항목을 바꾸려 함 |
| PLG-9045 | 시작 값보다 느슨하게 바꾸려 함 (`relaxation_beyond_start`) |
| PLG-9046 | `--approval`로 준 승인 ID가 없거나, 이미 쓰였거나, 다른 변경의 승인임 |
| PLG-9050 | 이미 끝난 세션을 대상으로 함 |

거부된 변경은 revision을 쓰지 않습니다.

## 7.2 변경 등급

모든 설정 항목은 네 등급 중 하나입니다. 항목별 등급은 스키마에 고정되어 있습니다([부록 A](09-appendix.md#a-실행-중-변경-전체표)).

| 등급 | 뜻 | 대표 항목 |
|---|---|---|
| **불변** | 세션 중 바꿀 수 없습니다. 새 세션에서 반영됩니다 | Blueprint의 도구·Fence·지시문, Brief, Domain, Workcell, Connector 스키마, Knowledge |
| **축소만** | 더 엄격한 방향은 즉시. 시작 값으로 되돌리기는 허용되며 시작 값보다 느슨하게는 불가합니다 | Policy 규칙, Egress 허용 목록, Shield 규칙, `web: on → off`, 위임 표, Link, `max_turns`, Check의 재시도 |
| **승인** | 확대 방향에는 Human Attach의 승인 기록이 필요합니다 | Class의 모델·effort, Budget 상한 |
| **자유** | 양방향. 보안 경계와 관계없는 값 | 라우팅 표, 알람 임계값, 캐시 TTL, 배정·확장 파라미터, 승인 시한, 비밀값(키 회전) |

### 축소만 항목의 계산

Plugness는 시작 값과 Live 값을 함께 쓰므로 Live에 무엇을 써도 유효 값은 시작 값보다 느슨해지지 않습니다.

| 값의 종류 | 유효 값 |
|---|---|
| 집합 (허용 목록) | 시작 값 ∩ Live 값 |
| 거부 패턴 목록 | 시작 값 ∪ Live 값 |
| 상한 (크기, 횟수) | min(시작 값, Live 값) |
| 하한 (임계값) | max(시작 값, Live 값) |
| 판정 규칙 | 시작 정책과 Live 정책을 모두 평가해 더 엄격한 판정 (`deny > ask > allow`) |

예를 들어 시작 정책이 스테이징 마이그레이션을 `ask`로 두었다면 Live로 `deny`로 좁힐 수 있고 다시 `ask`로 되돌릴 수 있지만 `allow`로는 갈 수 없습니다. 되돌리기도 이력에 수행자와 함께 남습니다.

## 7.3 반영 시점

| 시점 | 뜻 | 대표 항목 |
|---|---|---|
| **P1** 다음 판정 | 다음 도구 판정·프록시 요청·검사부터. 진행 중인 turn 안에서도 반영 | Policy 축소, Egress 축소, Shield, 위임 표, Link, `control.stop`, 승인 시한, 비밀값 |
| **P2** 다음 turn | 현재 turn이 끝나고 다음 입력을 보내기 전 | Steering, pause, Class 변경, `max_turns`, Budget 상한 |
| **P3** 다음 주기 | 세션 밖 계층(배정기, Scaler, Hub, Watch)의 다음 실행 | 라우팅 표, 배정·확장 파라미터, 알람 임계값, 캐시 TTL |
| **P4** 다음 세션 | 새 세션부터 | 모든 불변 항목, 시작 값보다 느슨한 변경 |

### 호스트별 차이

두 호스트에서 반영 시점은 같고 반영하는 방법만 다릅니다.

| | Claude Code | Codex |
|---|---|---|
| P1 | hook이 도구 호출마다 Live Config를 읽습니다 | Plugness가 파일·셸·웹·Connector 도구를 직접 제공하고 호출마다 Live Config를 읽습니다 |
| P2 | 세션을 유지한 채 다음 입력 전에 모델·effort를 바꿉니다 | 다음 turn을 시작할 때 새 모델·effort를 전달합니다 |

Steering은 두 호스트 모두 `<plugness-directive rev="r">` 블록으로 다음 입력 앞에 붙습니다.

**설계 팁.** 실행 중 통제가 중요한 동작(DB 마이그레이션, 배포)은 셸 대신 Command Connector로 노출하세요. 실행할 명령과 인자의 모양이 설정에 고정되므로 정책 규칙이 단순해지고 빠뜨리는 경우가 줄어듭니다.

### Turn 루프

Plugness는 turn마다 다음 순서를 실행합니다.

```text
1. Live Config를 읽는다 (revision r)
2. r이 마지막 반영 revision보다 크면 P2 항목의 변경분을 계산한다
3. 변경분을 등급 규칙으로 검증한다
4. 변경분을 호스트에 반영한다
5. Action Trail에 config_applied(r)를 기록한다
6. 다음 입력을 조립한다 = 사용자 입력 + 활성 Steering
7. turn을 실행한다 (turn 안의 판정은 판정마다 Live Config를 읽는다: P1)
8. turn이 끝나면 사용량으로 Budget Guard를 갱신한다
9. 완료 보고가 있으면 Output Check를 실행한다
```

## 7.4 Agent Control

**Agent Control은 실행 중인 Agent에 개입하는 고정된 다섯 명령입니다.** Live Config 변경의 주 경로입니다.

| 명령 | 효과 | 반영 | 예 |
|---|---|---|---|
| `stop` | 이후의 모든 도구 판정을 거부하고 세션을 끝냅니다 | P1 | `plugness control stop s-mig-07` |
| `pause` | 다음 turn을 시작하지 않습니다. 작업은 `waiting(paused)` | P2 | `plugness control pause s-mig-07` |
| `resume` | 일시 정지를 풉니다 | P2 | `plugness control resume s-mig-07` |
| `steer` | 지시를 다음 입력 앞에 붙이고, 압축 뒤 재주입 블록에도 넣습니다 | P2 | `plugness control steer s-lead "금액 컬럼은 Decimal을 유지한다"` |
| `change-class` | Class를 바꿉니다. 확대는 승인이 필요합니다 | P2 | `plugness control change-class s-mig-11 worker-strong` |

### Steering

- Steering은 **Brief를 바꾸지 않습니다.** 별도 블록으로 붙으며, 목표 자체를 바꾸려면 새 세션을 시작해야 합니다.
- Agent가 지시를 읽기 전에 일을 끝내면 결과를 내기 전에 한 turn을 더 돌아 지시를 읽습니다. `max_turns`를 다 썼으면 그대로 끝납니다.
- 한 지시는 4096바이트 이하, 세션당 활성 지시는 8개 이하입니다. 넘으면 거부됩니다(PLG-9068).
- 지시를 거두려면 `resume`에 지시 ID를 붙이세요. 다음 입력과 다음 재주입 블록에서 빠집니다. 없는 ID는 PLG-9040입니다.

```sh
plugness control resume s-lead --clear-steer steer-3
```

- Main Agent에게 준 지시는 Main이 이후 만드는 Brief에 반영할 수 있습니다. 이미 실행 중인 Sub-agent에게도 적용하려면 그 세션에 따로 보내세요.

### 처리 순서

명령은 다음 순서로 처리되며, 앞 단계가 실패하면 아무것도 적용하지 않습니다.

1. 발행자 확인 (허용되지 않은 발행자는 PLG-9039)
2. Action Trail에 `control` 기록
3. 세션 범위 Live Config에 기록 (`config_change`)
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

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `allow` | 다섯 명령 모두 | 허용할 명령 |
| `issuers` | `[operator]` | 명령을 낼 수 있는 주체. `main_agent`를 넣으면 Main Agent가 `plugness_control` 도구로 자기 Sub-agent에 명령할 수 있습니다 |
| `stop_grace` | `10s` | `stop` 후 호스트 프로세스를 강제 종료하기 전 유예 시간 |

다섯 개 밖의 명령은 PLG-9038, 현재 상태에서 낼 수 없는 명령(이미 멈춘 세션을 `pause` 등)은 PLG-9040입니다.

### 라이브러리

```ts
const session = plugness.session("s-mig-07");
await session.control.steer("금액 컬럼은 Decimal을 유지한다");
await session.control.changeClass("worker-strong");
await session.control.pause();
```

## 7.5 Human Attach

**Human Attach는 사람이 실행 중인 일에 들어가 확인, 승인, 인계를 하는 경로입니다.**

### 승인이 필요한 경우

| 경우 | 출처 |
|---|---|
| Policy 판정이 `ask` | [3.3](03-boundaries.md#33-action-policy) |
| Input Shield의 `on_flag: ask` | [3.4](03-boundaries.md#34-input-shield) |
| Class 확대(`change-class`) | [7.4](#74-agent-control) |
| Budget 상한 확대 | [6.6](06-run-many-agents.md#66-budget-guard) |
| Intent Router가 담당을 정하지 못함 | [6.1](06-run-many-agents.md#61-intent-router) |
| 실행 여부가 불확실한 Connector 쓰기의 조정 | [4.3](04-connect-outside.md#43-private-connector) |

### 처리

```sh
plugness approve --list
plugness approve apr-15 --reason "오배송 사진 확인, 39,000원 환불"
plugness deny apr-16
```

```text
apr-15  support@cs  orders.issue_refund {amount: 39000, order_id: ORD-20261203}  rule refund-policy/refund-needs-human  expires in 9m
```

- 승인을 기다리는 동안 Agent는 그 호출에서 멈추고 작업은 `waiting(approval)`이 됩니다. 승인하면 멈춰 있던 호출이 그대로 실행되고, 거부하면 거부 이유가 도구 결과로 전달됩니다. 두 호스트 모두 같습니다.
- 목록에 보이는 인자는 비밀값을 가린 것입니다. `retention.payload: hash_only`면 인자를 보여 주지 않습니다.
- `notify: webhook`이면 요청이 생길 때마다 `notify_target`으로 JSON을 POST합니다. `stdout`은 `run`이나 `serve`를 실행한 터미널에 출력합니다.
- **시한이 지나면 거부됩니다**(PLG-9014). 대답하지 않은 요청이 허용으로 바뀌는 일은 없습니다.
- 승인·거부와 사유는 Action Trail에 기록됩니다.
- 승인 권한이 없는 주체는 결정할 수 없습니다(PLG-9043). 운영자 연산에는 운영자 토큰이 필요하며(PLG-9049) Agent에게는 승인 도구가 주어지지 않습니다.
- 없는 요청은 PLG-9041, 이미 결정된 요청은 PLG-9042입니다.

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

| 필드 | 기본값 | 뜻 | 실행 중 변경 |
|---|---|---|---|
| `timeout` | `15m` | 승인 시한 | 자유, P1(다음 요청) |
| `grant_ttl` | `10m` | 승인받은 호출을 다시 시도해야 하는 호스트에서 쓰는 1회용 승인의 수명. 지금 지원하는 두 호스트는 호출이 승인을 직접 기다리므로 이 값이 동작에 영향을 주지 않습니다 | 자유, P1 |
| `notify` | `stdout` | 알림 방식: `stdout`, `file`, `webhook` | 불변 |
| `notify_target` | — | 파일 경로나 웹훅 주소 | 불변 |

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
