# CS-E 사흘짜리 마이그레이션 중 개입하기

> 언어: [English](../../en/case-studies/cs-e-live-intervention.md) | **한국어** | [简体中文](../../zh-CN/case-studies/cs-e-live-intervention.md)

> **핵심 질문:** 실행 중인 Agent의 방향과 권한을 멈추지 않고 바꿀 수 있을까요?
> **주연:** Agent Control · Live Config(등급, 반영 시점, 축소 결합) · Working Context · Session Volume · 종료 요청과 늦은 결과 · Main 재시작과 소유권 · 두 호스트의 같은 반영 시점
> **조연:** Human Attach(→ [CS-B](cs-b-customer-data.md)) · Budget Guard(→ [CS-D](cs-d-resident-service.md)) · Agent Class(→ [CS-C](cs-c-web-research.md)) · Output Check의 무진전 감지(→ [CS-A](cs-a-first-agent-team.md)) · Agent Handle(→ [CS-D](cs-d-resident-service.md)) · Action Trail(→ [CS-F](cs-f-shared-platform-audit.md))
> **검증 상태:** `모의 모델 실행`. 이 글의 설정으로 Codex와 Claude Code에서 전체 흐름을 실행했습니다. 모델 응답과 회사 시스템은 시험용 서버로 대신했습니다. 사흘 동안의 시간은 줄였습니다.

## 1. 등장인물과 상황

**한지민**은 온라인 결제 대행사의 결제 플랫폼 테크리드입니다. 주문 서비스의 모듈 40개를 사내 ORM에서 SQLAlchemy 2.0으로 옮기는 마이그레이션을 맡았습니다. 사람이 하면 2주, Agent 팀에 맡기면 사흘로 예상합니다.

구성은 이렇습니다. Main Agent(Claude)가 모듈 순서를 정하고 위임하면, 구현 Agent(Codex) 서너 개가 모듈 하나씩 맡아 고치고 테스트를 돌립니다. 지민은 사흘 동안 계속 지켜볼 수 없으므로, 대신 **필요할 때 개입**할 수 있어야 합니다.

이 케이스는 사흘 동안 일어난 일을 시간순으로 따라갑니다. 등장하는 사람은 지민 외에 둘입니다. 보안팀 **강태오**는 스테이징 DB에서 진행 중인 데이터 이관을 알려 오고, 같은 팀 개발자 **문성민**은 실수로 권한을 되돌리려 합니다.

## 2. Plugness 없이 하면

지민은 지난 분기에 비슷한 일을 Claude Code와 Codex 세션 몇 개로 직접 돌렸습니다. 작업 자체는 돌아갔지만, 사흘짜리 장기 작업 중간에 개입하려 하자 일곱 가지 문제가 연달아 드러났습니다.

먼저 방향 수정과 권한 변경이 뜻대로 지켜지지 않았습니다. 긴 세션에 메시지로 지시를 덧붙였더니 컨텍스트가 압축되는 순간 이틀 전 추가한 "금액 필드는 Decimal 유지" 지시가 사라졌고, 이후 모듈 세 개가 `float`로 바뀌고 말았습니다(**사고 1**). 보안팀의 긴급 요청을 반영하려고 설정 파일을 고친 뒤 모든 세션을 재시작했더니 진행 중이던 모듈 다섯 개의 작업 맥락을 통째로 잃었습니다(**사고 2**). 협업 중에 다른 팀원이 "테스트가 막힌다"며 권한을 다시 풀어 버렸는데도 누가 언제 풀었는지 알 길이 없었고(**사고 3**), 어려운 모듈에 상위 모델을 직접 투입하자 비용 승인 없이 모델이 바뀐 데다 어느 세션이 어떤 모델로 돌았는지 사후 추적조차 불가능했습니다(**사고 4**).

중단과 복구, 감시 과정도 매끄럽지 못했습니다. 범위에서 빠진 모듈을 Ctrl+C로 중단했지만 중단 직전 시작된 테스트가 끝난 뒤 결과를 Main에게 보내면서 취소된 모듈의 변경이 그대로 통합되어 버렸습니다(**사고 5**). `--resume`으로 세션을 재개해도 대화만 돌아올 뿐 "어느 모듈이 끝났고 어느 모듈이 검토 대기인지"는 빠져 있었고, 재시작한 Main과 죽은 줄 알았던 이전 Main이 동시에 지시를 보내는 충돌이 났습니다(**사고 6**). 여기에 사람이 가끔 들여다보는 식으로 감시하다 보니, 한 구현자가 같은 테스트를 밤새 40번 반복하는 루프도 막지 못했습니다(**사고 7**).

세션 재개, 모델 변경, 중단 같은 개별 기능은 호스트가 이미 제공합니다. 빠진 것은 **변경의 규칙**입니다. 무엇을 언제 바꿀 수 있고, 누가 승인하며, 그 변경이 언제 적용됐는지에 대한 규칙입니다.

## 3. Best practice

아래 시퀀스 다이어그램은 실행 중인 세션을 멈추지 않고 `steer`, `live set`, `change-class`, `pause`·`cancel`을 적용할 때 각 변경이 P1~P4 반영 시점에 어떻게 집행되는지 보여 줍니다.

```mermaid
sequenceDiagram
    participant Op as 운영자 (한지민)
    participant Core as Plugness Core + Live Config
    participant Attach as Human Attach
    participant Agent as 실행 중 세션 (Codex / Claude)

    Op->>Core: control steer (rev 12)
    Core-->>Agent: P2 다음 turn: 지시 주입 (압축 시 재주입)

    Op->>Core: live set 정책 축소 (rev 13: staging -> deny)
    Core-->>Agent: P1 다음 판정: 같은 turn 안에서 즉시 DENY

    Op->>Core: control change-class (worker -> worker-strong)
    Core->>Attach: 승인 요청 등록 (승인 등급)
    Attach-->>Core: 팀장 승인
    Core-->>Agent: P2 다음 turn: effort=high로 재개

    Op->>Core: control pause / task cancel
    Core-->>Agent: P2 다음 turn 중단 또는 stop_grace 30초 (늦은 결과 보류)
    Note over Core,Agent: P3 세션 밖 다음 주기 · P4 불변 및 완화는 다음 세션부터
```

### 3.1 설정 파일

```yaml
# plugness.yaml (일부)
spec:
  domains:
    - id: orders
  classes:
    lead:          {model: claude-opus-5-5, max_turns: 400}
    worker:        {model: gpt-6.2-sol, effort: medium, max_turns: 60}
    worker-strong: {model: gpt-6.2-sol, effort: high,   max_turns: 60}
  control:
    allow: [stop, pause, resume, steer, change-class]
    issuers: [operator, main_agent]
    stop_grace: 30s
  approvals: {timeout: 2h, notify: webhook, notify_target: https://chat.internal.example/hooks/orders-lead}
```

```yaml
# .plugness/blueprints/migrator-01.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: migrator-01}
spec:
  purpose: 모듈 하나를 SQLAlchemy 2.0으로 옮기고 테스트를 통과시킨다.
  instructions: |-
    Migrate only the module in your brief. Keep public interfaces unchanged.
    Run tests only through the devtools.run_tests tool.
  handle: migrator-01@orders
  class: worker
  domains: [orders]
  tools: [Read, apply_patch, devtools.run_tests, devtools.migrate_staging]
  fence: {fs: workcell, net: off, shell: off}
  policy: [migrator-policy]
  shield: [migrator-shield]
  check: module-check
  budget: migration-budget
```

위 설정은 구현자 한 자리입니다. 네 자리를 병렬로 쓰려면 Blueprint를 `migrator-01`~`migrator-04`, Handle을 `migrator-01@orders`~`migrator-04@orders`로 각각 선언하고 Main의 위임 표에도 네 대상을 적습니다. Policy·Check·Budget은 공유해도 되지만 활성 Handle은 공유하지 않습니다. 한 자리의 작업이 끝난 뒤에는 같은 Handle을 재사용할 수 있습니다.

```yaml
# .plugness/connectors/devtools.yaml — 셸 대신 필요한 명령만 노출한다
apiVersion: plugness/v1alpha1
kind: Connector
metadata: {name: devtools}
spec:
  type: command
  timeout: 15m
  tools:
    - name: run_tests
      description: 지정한 테스트 경로를 실행한다.
      argv: [python, -m, pytest, "{path}", -q]
      input: {type: object, properties: {path: {type: string, pattern: '^tests/[a-z_/]+$'}},
              required: [path], additionalProperties: false}
      output: lines
      returns: [output]
      ok_exit: [0, 1]
    - name: migrate_staging
      description: 스테이징 DB에 Alembic 마이그레이션을 적용한다.
      argv: [alembic, -x, env=staging, upgrade, head]
      input: {type: object, properties: {}, additionalProperties: false}
      output: lines
      returns: [output]
      write: true
```

`devtools.run_tests`와 `devtools.migrate_staging`은 위 Connector의 도구를 Blueprint에서 부르는 이름입니다. 스테이징 DB를 바꾸는 마이그레이션은 처음부터 사람이 확인하도록 `ask`로 둡니다.

> **Command 도구의 한계.** Command Connector의 도구에는 `idempotency`와 `status` 필드가 없습니다. 그래서 `write: true`인 `migrate_staging`에는 PLG-6014 경고가 남습니다. 경고는 스냅샷 생성을 막지 않지만, 실행 결과가 불확실할 때 조정(reconcile)할 근거가 없다는 뜻입니다. 그래서 아래처럼 `ask` 규칙을 두어 사람이 확인하게 합니다. 이 케이스의 설정은 이 경고만 남기고 검증을 통과합니다.

```yaml
# .plugness/policies/migrator-policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: migrator-policy}
spec:
  rules:
    - {id: read,         tool: Read,                     decide: allow}
    - {id: patch,        tool: apply_patch,              decide: allow}
    - {id: tests,        tool: devtools.run_tests,       decide: allow}
    - {id: staging-ask,  tool: devtools.migrate_staging, decide: ask, reason: 스테이징 DB 변경은 리드가 확인한다}
```

`module-check`는 `no_progress: {same_call: 3, idle_turns: 2}`를 가집니다.

### 3.2 사흘 동안 일어난 일

아래 기록은 나올 만한 예시입니다. 세션 ID는 줄였습니다.

#### Day 1 14:10 — 방향 수정: Steering

정산 담당자가 금액 필드를 float로 바꾸면 반올림 오차가 생긴다고 알려 왔습니다. 지민은 Main과 실행 중인 구현자 세 개에 같은 지시를 붙입니다.

```sh
plugness control steer s-lead "금액 컬럼(amount, fee, vat)은 Numeric/Decimal을 유지한다. float로 바꾸지 않는다."
plugness control steer s-mig-07 "금액 컬럼(amount, fee, vat)은 Numeric/Decimal을 유지한다. float로 바꾸지 않는다."
# s-mig-08, s-mig-09도 같은 명령
```

```text
[control] steer s-lead     recorded rev 12 → applies at next turn (P2)
[s-lead]  turn 88 input = user input + <plugness-directive rev="12">…</plugness-directive>
…
Day 2 09:42 [s-lead] context compacted (tokens 182k → 61k)
Day 2 09:42 [core]   reinjected fixed block: brief, ledger summary, directive rev 12
```

다음 날 컨텍스트가 압축된 뒤에도 지시가 다시 주입됐습니다. 이후 Main이 만드는 새 구현자 Brief에도 이 조건이 들어갑니다.

#### Day 1 18:30 — 권한 축소: Live Config

강태오가 연락해 왔습니다. "스테이징 DB에 다른 팀의 데이터 이관이 진행 중이에요. 지금부터 내일 오전까지 스테이징 마이그레이션은 절대 돌리지 마세요."

지민은 세션을 멈추지 않고 정책을 좁힙니다.

Live Config의 키는 `<Kind>/<이름>:spec.<키 경로>` 형식이고 값은 JSON입니다. 정책 규칙 목록 전체를 보내되, 스테이징 규칙만 `deny`로 바꿉니다.

```powershell
plugness live set "Policy/migrator-policy:spec.rules" `
  ((@(
    @{id="read"; tool="Read"; decide="allow"},
    @{id="patch"; tool="apply_patch"; decide="allow"},
    @{id="tests"; tool="devtools.run_tests"; decide="allow"},
    @{id="freeze-staging"; tool="devtools.migrate_staging"; decide="deny";
      reason="스테이징 데이터 이관 중 (보안팀 강태오, ~Day 2 10:00)"}
  ) | ConvertTo-Json -Compress)) --scope domain --id orders
```

```text
[live]    config_change rev 13 (domain orders, by jimin.han) Policy/migrator-policy:spec.rules tighten
[s-mig-08] devtools.migrate_staging  DENY  rule freeze-staging (live rev 13)   ← 같은 turn 안, 다음 호출부터
```

20분 뒤 문성민이 "모듈 테스트가 스테이징 마이그레이션을 요구한다"며 같은 규칙을 `allow`로 바꾸려 합니다.

```text
PLG-9045 LIVE_RELAXATION_REJECTED
{reason: relaxation_beyond_start, key: "Policy/migrator-policy:spec.rules", rule: staging-ask,
 requested: allow, start: ask, effective: deny}
```

변경은 거부되고 revision도 쓰이지 않습니다. 시작 값이 `ask`였으므로 Live Config로 갈 수 있는 가장 느슨한 상태도 `ask`입니다. 문성민이 할 수 있는 일은 규칙을 `ask`로 되돌리는 것뿐이며, 그래도 각 호출은 리드 승인을 거칩니다. 되돌림은 시작 범위 안의 변경이라 허용되지만 `live history`에 누가 언제 바꿨는지 남습니다.

#### Day 2 10:30 — 능력과 예산 확대: 승인

정산 모듈 `settlement`가 세 번째 시도에도 테스트를 통과하지 못했습니다. 지민은 이 구현자의 Class를 올리고 작업 예산도 늘리기로 합니다.

```sh
plugness control change-class s-mig-11 worker-strong
```

```text
[control]  change-class s-mig-11 worker → worker-strong  requires approval (model/effort: approval)
[approval] apr-9031 queued (expires 2h)
```

지민 혼자 결정할 수 없습니다. 플랫폼 예산 담당인 팀장이 승인해야 합니다. 팀장은 알림을 받고 승인합니다.

```sh
plugness approve apr-9031 --reason "settlement 모듈 한정, effort high 승인"
```

```text
[control]  change-class applied at next turn (P2): s-mig-11 resumed with effort=high
```

예산 상한 증액도 같은 방식으로 승인을 거칩니다. 승인 전까지는 옵션과 예산 모두 바뀌지 않습니다.

#### Day 2 15:00 — 취소와 늦은 결과

`legacy-report` 모듈은 다음 분기에 폐기된다는 결정이 내려왔습니다. 지민은 해당 작업을 취소합니다.

```sh
plugness task cancel orm-mig.17
```

```text
[core]  orm-mig.17 running → cancelling (stop requested, grace 30s)
[core]  orm-mig.17 devtools.run_tests finished after stop request → result held, not delivered to lead
[core]  orm-mig.17 cancelling → cancelled (session stop confirmed)
```

취소 요청 전에 시작한 테스트가 끝나 결과를 만들었지만, 이 결과는 Main에게 자동으로 통합되지 않습니다.

#### Day 2 23:10 — Main이 죽다

Main이 돌던 VM이 정기 패치로 재부팅됐습니다. 지민은 다음 날 아침에 이를 알았습니다.

```sh
plugness ledger show orm-mig
```

```text
task       orm-mig   lead@orders   running (owner session s-lead, last event Day 2 23:09)
children   31 done · 3 running · 2 submitted (awaiting acceptance) · 1 cancelled · 3 queued
```

```ts
// 명령으로는 plugness run --resume s-lead
const session = await plugness.resume({ task_id: "orm-mig" });
```

Plugness는 끊긴 세션을 확인해 작업을 대기열로 돌려놓고, 저장된 대화와 Workcell에서 새 시도를 시작합니다. 상주 서비스(`plugness serve`)로 운영한다면 이 명령 없이 스스로 이어 갑니다.

```text
[core]  resume orm-mig from ledger session s-lead (checkpoint Day 2 23:02, commit 8a1f3c0)
[core]  reconcile with runtime: s-mig-12 actually finished → submitted; s-mig-13, s-mig-14 alive
[core]  handle lead@orders → s-lead' (compare-and-set ok)
[core]  message from stale process (s-lead, pid 4410) rejected: not the current owner of lead@orders
```

#### Day 3 02:15 — 헛도는 구현자

```text
[s-mig-15] devtools.run_tests {path: tests/report_export}  (3rd identical call, diff unchanged for 2 turns)
[core]     no_progress detected → stop, orm-mig.22 requeued (retry 1/2)
```

지민이 자는 동안 일어난 일입니다. 사람이 확인하기 전에 자동으로 멈췄습니다.

## 4. 톺아보기

### 조각 1. Brief는 그대로 두고, 방향은 Steering으로 바꾼다

```sh
plugness control steer s-lead "금액 컬럼(amount, fee, vat)은 ... 유지한다."
```

- **무엇을 했나.** 실행 중 추가 지시를 Steering으로 보냈습니다. Steering은 Brief를 고치지 않고, 다음 입력 앞에 `<plugness-directive rev="r">` 블록으로 별도로 붙입니다. 명령은 먼저 Action Trail과 Live Config에 기록되고 그다음 turn에 반영됩니다.
- **왜 필요한가.** Brief는 "이 작업을 무슨 조건으로 시작했는가"의 기록입니다. Brief를 고치면 이전 결과가 어떤 조건에서 나왔는지 알 수 없게 됩니다. Steering은 원래 계약과 추가 지시를 나눠 둡니다. 목표 자체가 바뀌면 Steering이 아니라 새 세션을 시작하는 것이 맞습니다.

### 조각 2. 압축돼도 잊지 않게, 잃으면 안 되는 정보는 Context 밖에 둔다

```text
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

- **무엇을 했나.** 호스트가 컨텍스트를 압축하면 Plugness가 고정 블록을 다시 주입합니다. 블록은 Boot Brief, Ledger의 작업 요약, 활성 Steering 지시로 이루어집니다.
- **왜 필요한가.** **사고 1**은 중요한 지시가 대화 안에만 있었기 때문에 생겼습니다. 압축은 확률적이라 무엇이 남을지 보장할 수 없습니다. 그래서 잃으면 안 되는 정보는 Working Context 밖(Brief 파일, Ledger, Live Config)에 두고 압축 뒤에 다시 넣습니다.

### 조각 3. 조이는 것은 즉시, 푸는 것은 다음 세션부터

```text
시작   staging-ask:    ask
rev 13 freeze-staging: deny    → 다음 호출부터 DENY
요청   freeze-staging: allow   → PLG-9045, 시작 값(ask)보다 느슨함. revision 없음
허용   freeze-staging: ask     → 시작 범위 안의 되돌림. history에 기록
```

- **무엇을 했나.** Live Config로 실행 중 정책을 좁혔습니다. 모든 설정 항목에는 등급이 있습니다.

  | 등급 | 의미 | 예 |
  |---|---|---|
  | 불변 | 세션 중 바꿀 수 없습니다 | Blueprint, Brief, Workcell, 도구 목록 |
  | 축소만 | 엄격한 방향은 즉시 적용됩니다. 시작 값까지 되돌리기는 허용되고, 시작 값보다 느슨하게는 다음 세션부터 적용됩니다 | Action Policy, Egress allowlist, 최대 turn |
  | 승인 | 확대에는 승인 기록이 필요합니다 | 모델, reasoning effort, 예산 상한 증액 |
  | 자유 | 양방향으로 바꿀 수 있는, 보안 경계와 무관한 값입니다 | 라우팅 표, 알람 임계값, 캐시 TTL |

- **어떻게 집행하나.** Plugness는 시작 값과 Live 값을 함께 씁니다. 집합은 교집합, 수치 상한은 최솟값, 하한은 최댓값, 판정은 두 정책 중 더 엄격한 쪽을 택합니다. 시작 값보다 느슨한 요청은 `PLG-9045`로 거부됩니다. 시작 범위 안의 되돌림은 허용되지만 `live history`에 수행자와 시각이 남습니다. 그래서 **사고 3**처럼 누가 몰래 시작 권한 이상으로 푸는 일은 일어나지 않고, 되돌림도 추적됩니다. 판정 기록에는 사용한 revision이 남습니다.
- **왜 필요한가.** **사고 2**는 권한을 바꾸려면 재시작해야 했기 때문에 발생했습니다. 축소는 안전한 방향이므로 즉시 적용해도 되지만, 완화는 위험하므로 새 세션의 새 Fingerprint로만 가능합니다.

### 조각 4. 반영 시점은 네 가지다

- **무엇을 했나.** 각 변경은 정해진 시점에 반영됩니다.
  - P1 다음 판정: 다음 도구 호출 판정부터이며 turn 안에서도 적용됩니다. 정책 축소가 여기 속합니다.
  - P2 다음 turn: 현재 turn이 끝난 뒤입니다. Steering, Class 변경, pause가 여기 속합니다.
  - P3 다음 주기: 배정기, Scaler 같은 세션 밖 계층의 다음 실행입니다.
  - P4 다음 세션: 불변 항목 전부입니다.
- **호스트 차이.** 반영 시점은 같습니다. Claude Code에서는 hook이, Codex에서는 Plugness가 제공하는 도구가 호출마다 Live Config를 읽습니다.
- **이 케이스의 선택.** 구현자는 Codex인데도 스테이징 차단은 3.2절에서 **같은 turn 안에** 적용됐습니다. 구현자에게 셸을 주지 않고 필요한 명령만 Command Connector(`devtools`)로 노출했기 때문입니다. 셸을 주었어도 명령마다 판정하지만, 도구 하나가 명령 하나이면 막을 대상을 이름으로 정확히 지정할 수 있습니다.

### 조각 5. 능력과 비용의 확대는 승인을 거친다

```sh
plugness control change-class s-mig-11 worker-strong
plugness approve apr-9031 --reason "..."
```

- **무엇을 했나.** Class 변경은 "승인" 등급입니다. 요청은 Human Attach의 승인 큐에 들어가고, 승인 뒤 다음 turn에 반영됩니다. 승인자, 이유, 적용 revision이 Trail에 남습니다. 예산 상한 증액도 같은 등급입니다.
- **왜 필요한가.** **사고 4**는 비용이 드는 변경이 기록 없이 일어났기 때문에 생겼습니다. 승인 전에는 옵션이 바뀌지 않으며, 승인이 만료되거나 거부돼도 바뀌지 않습니다. `control.issuers`에 `main_agent`가 있으므로 Main도 Class 변경을 **요청**할 수 있지만 승인은 사람이 합니다.

### 조각 6. 멈춤에는 종류가 있고, 종료 요청은 종료 확인이 아니다

```text
running → cancelling → cancelled
devtools.run_tests finished after stop request → result held, not delivered
```

- **무엇을 했나.** 명령마다 의미가 다릅니다. `pause`는 다음 turn을 시작하지 않고, `stop`은 이후의 도구 판정을 모두 거부하고 실행을 중단합니다. 작업 취소는 작업을 `cancelling`으로 바꾸고, 세션이 실제로 멈춘 것을 확인한 뒤 `cancelled`로 바꿉니다.
- **왜 필요한가.** **사고 5**는 취소 요청을 "이미 끝남"으로 취급했기 때문에 생겼습니다. 요청 전에 시작한 도구 호출은 나중에 결과를 만들 수 있습니다. 취소된 조건에서 나온 결과는 자동으로 통합하지 않으며, 이미 일어난 외부 변경은 종료로 되돌려지지 않으므로 필요하면 복구를 별도 작업으로 만들어야 합니다.

### 조각 7. 죽어도 이어 간다 — 단, 조정자는 하나

```text
resume orm-mig from ledger session s-lead (checkpoint …, commit 8a1f3c0)
handle lead@orders → s-lead' (compare-and-set ok)
message from stale process rejected: not the current owner
```

- **무엇을 했나.** 재개는 항상 Ledger에 저장된 세션 ID로 합니다. Session Volume은 단계마다 Workcell에 git commit 체크포인트를 남깁니다. 재개한 Main은 기록을 실제 런타임 상태와 대조하고, Handle은 compare-and-set으로 새 세션을 가리키며 이전 프로세스의 메시지는 거부됩니다.
- **왜 필요한가.** **사고 6**에는 두 문제가 섞여 있습니다. 첫째, 대화만 복구하면 작업 상태를 잃습니다. Ledger가 "31개 완료, 2개 수용 대기"를 알고 있으므로 Main은 이어서 판단할 수 있습니다. 둘째, 한 작업에 Main이 둘이면 실행 순서와 수용 기준이 충돌합니다. 작업 하나에는 활성 Main이 하나뿐이어야 하며, Handle의 소유권이 그것을 집행합니다.

### 조각 8. 헛도는 것을 사람보다 먼저 멈춘다

```yaml
no_progress: {same_call: 3, idle_turns: 2}   # module-check
```

- **무엇을 했나.** 같은 도구와 같은 인자를 세 번 반복하거나 두 turn 동안 diff가 변하지 않으면 Output Check가 무진전으로 판단해 중단합니다. 작업은 재시도 한도 안에서 다시 큐에 들어갑니다.
- **왜 필요한가.** **사고 7**은 사람이 감시자였기 때문에 생겼습니다. 재시도 상한과 무진전 기준은 실행 중 **줄이는 방향으로만** 바꿀 수 있습니다. 밤사이 더 보수적으로 바꾸는 것은 즉시 가능하고, 느슨하게 바꾸는 것은 다음 세션부터 적용됩니다.

## 5. 이 케이스의 경계

- 무엇을 바꿀지는 지민이 판단합니다. Plugness는 그 변경이 언제, 어떤 규칙으로 적용됐는지를 보장합니다.
- 취소나 중단은 이미 일어난 외부 변경을 되돌리지 않습니다. 스테이징 DB에 이미 적용된 마이그레이션의 복구는 별도 작업입니다.
- 재개는 저장된 체크포인트까지만 돌아갑니다. 체크포인트 이후 Agent가 생각했지만 기록하지 않은 내용은 복구되지 않습니다.
