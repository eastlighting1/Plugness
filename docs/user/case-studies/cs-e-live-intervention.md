# CS-E 사흘짜리 마이그레이션 중 개입하기

> 언어 : [English](../../en/case-studies/cs-e-live-intervention.md) | **한국어** | [简体中文](../../zh-CN/case-studies/cs-e-live-intervention.md)

**핵심 질문** : 실행 중인 Agent의 방향과 권한을 멈추지 않고 바꿀 수 있을까요?

- **다루는 기능** : Agent Control · Live Config(등급·반영 시점·축소 결합) · Working Context · Session Volume · 종료 요청과 늦은 결과 · Main 재시작과 소유권 · 두 호스트의 같은 반영 시점
- **함께 참고** : Human Attach([CS-B](cs-b-customer-data.md)) · Budget Guard([CS-D](cs-d-resident-service.md)) · Agent Class([CS-C](cs-c-web-research.md)) · 무진전 감지([CS-A](cs-a-first-agent-team.md)) · Agent Handle([CS-D](cs-d-resident-service.md)) · Action Trail([CS-F](cs-f-shared-platform-audit.md))
- **검증 상태** : 모의 모델로 Codex와 Claude Code 양쪽 전체 흐름을 실행했습니다. 모델 응답과 회사 시스템은 시험용 서버로 대신했으며, 사흘 기간은 압축했습니다.

## 1. 등장인물과 상황

**한지민**은 온라인 결제 대행사의 결제 플랫폼 테크리드입니다. 주문 서비스의 모듈 40개를 사내 ORM에서 SQLAlchemy 2.0으로 옮기는 마이그레이션을 맡았습니다. 사람이 하면 2주, Agent 팀에 맡기면 사흘로 예상합니다.

구성은 이렇습니다. Main Agent(Claude)가 모듈 순서를 정하고 위임하면, 구현 Agent(Codex) 서너 개가 모듈 하나씩 맡아 고치고 테스트를 돌립니다. 지민은 사흘 동안 계속 지켜볼 수 없으므로, 대신 **필요할 때 개입**할 수 있어야 합니다.

이 케이스는 사흘 동안 일어난 일을 시간순으로 따라갑니다. 등장하는 사람은 지민 외에 둘입니다. 보안팀 **강태오**는 스테이징 DB에서 진행 중인 데이터 이관을 알려 오고, 같은 팀 개발자 **문성민**은 실수로 권한을 되돌리려 합니다.

## 2. Plugness 없이 하면 생기는 일곱 가지 사고

지민은 지난 분기에 비슷한 작업을 Claude Code와 Codex 세션으로 직접 돌렸지만, 사흘짜리 장기 작업 도중 개입하려 하자 일곱 군데서 사고가 연달아 터졌습니다.

### 사고 1 : 컨텍스트 압축 시 핵심 지시가 사라집니다

- **시도** : 진행 중인 대화창에 새 요구사항을 일반 메시지로 덧붙였습니다.

  ```text
  [사용자 메시지]
  참고로 금액 컬럼(amount, fee, vat)은 꼭 Decimal 유지해 줘. float 쓰지 마.
  ```

- **결과** : 대화가 길어져 컨텍스트가 압축되는 순간 해당 메시지가 증발했고, 이후 마이그레이션된 모듈 세 개가 `float`로 바뀌었습니다.

### 사고 2 : 권한을 바꾸려면 전체 세션을 재시작해야 합니다

- **시도** : 보안팀의 긴급 차단 요청을 반영하려고 설정 파일을 수정한 뒤 실행 중인 세션을 재시작했습니다.

  ```sh
  # 설정 파일 수정 후 세션 강제 재시작
  vim .claude/settings.json
  kill -TERM $AGENT_PID && claude --project .
  ```

- **결과** : 진행 중이던 모듈 다섯 개의 작업 맥락을 통째로 잃어 처음부터 다시 파악해야 했습니다.

### 사고 3 : 누가 권한을 풀었는지 추적할 수 없습니다

- **시도** : 같은 팀 개발자가 테스트가 막힌다는 이유로 로컬 설정에서 차단 규칙을 직접 지웠습니다.

  ```json
  // .claude/settings.json에서 deny 규칙 임의 삭제
  {
    "permissions": { "allow": ["Bash(alembic *)"] }
  }
  ```

- **결과** : 누가 언제 어떤 권한을 풀었는지 기록이 전혀 남지 않아 사후 감사가 불가능했습니다.

### 사고 4 : 승인 없이 상위 모델이 투입됩니다

- **시도** : 테스트가 계속 실패하는 어려운 모듈에 실행 옵션으로 상위 모델을 직접 지정했습니다.

  ```sh
  codex --model gpt-6.2-sol --reasoning-effort high "settlement 모듈 수정"
  ```

- **결과** : 예산 승인 절차 없이 비용이 급증했고, 어느 세션이 어떤 모델과 옵션으로 돌았는지 사후 추적도 불가능했습니다.

### 사고 5 : 취소한 작업의 늦은 결과가 통합됩니다

- **시도** : 범위에서 빠진 모듈을 중단하려고 터미널에서 `Ctrl+C`로 Agent를 끊었습니다.

  ```sh
  ^C
  # 중단 직전 실행된 백그라운드 pytest가 완료되며 결과 파일을 덮어씀
  ```

- **결과** : 중단 직전 시작된 테스트가 끝나며 보낸 결과가 그대로 Main에 통합되어 불필요한 변경이 섞였습니다.

### 사고 6 : 재개 시 작업 상태가 유실되고 이중 Main이 충돌합니다

- **시도** : VM 재부팅 뒤 호스트의 대화 재개 옵션으로 Main 세션을 다시 띄웠습니다.

  ```sh
  claude --resume s-lead
  ```

- **결과** : `--resume`은 대화만 복구할 뿐 모듈별 완료 상태를 알지 못했고, 죽은 줄 알았던 이전 Main과 새 Main이 동시에 지시를 보내 충돌했습니다.

### 사고 7 : 밤새 같은 테스트를 반복하는 루프를 못 잡습니다

- **시도** : 사람이 가끔 터미널 로그를 들여다보는 방식으로 야간 실행을 감시했습니다.

  ```text
  01:12 pytest tests/report_export -> FAILED
  01:14 pytest tests/report_export -> FAILED (동일 패치, 동일 실패 40회 반복)
  ```

- **결과** : 한 구현자가 밤새 같은 테스트를 40번 반복하는 루프에 빠졌지만 아침이 될 때까지 멈추지 않았습니다.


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

### 3.1 제어 권한, Class, 승인 설정과 구현자 Blueprint (사고 1 · 사고 4 · 사고 6 해결)

사흘짜리 장기 마이그레이션에서 가장 먼저 부딪히는 문제는 "실행 중에 방향을 바꾸거나 능력을 올리고 싶은데, 기존 방식은 컨텍스트 압축·예산 통제·세션 복구에서 모두 무너진다"는 점입니다.

대화창에 일반 메시지로 덧붙인 요구사항은 컨텍스트 압축 때 증발하고(**사고 1**), 터미널 옵션으로 상위 모델을 바로 투입하면 승인 기록 없이 비용이 폭증합니다(**사고 4**).

그래서 먼저 `plugness.yaml`에 허용할 실시간 제어 명령, 상위 Class, 승인 웹훅을 미리 선언합니다.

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

이 설정에서 `control.allow`에 `steer`와 `change-class`를 명시해 두면 두 가지 보호 장치가 작동합니다.

첫째, `control steer`로 보낸 지시는 원래 Brief를 고치지 않고 Action Trail과 Live Config에 먼저 기록된 뒤 다음 turn 앞에 `<plugness-directive rev="r">` 블록으로 붙습니다.

대화가 길어져 컨텍스트가 압축되더라도 코어가 Brief·Ledger 요약·활성 지시를 자동으로 재주입하므로 **사고 1**의 지시 증발이 일어나지 않습니다.

둘째, `worker`에서 `worker-strong`(`effort: high`)으로 올리는 `change-class`와 예산 상한 증액은 `approvals`에 연결된 Human Attach 승인 큐를 거치도록 묶여, 승인 전에는 옵션과 예산이 바뀌지 않으며 승인자·사유·적용 revision이 모두 남아 **사고 4**를 차단합니다.

구현자 Blueprint에는 기본 Class(`worker`), 작업 공간 격리(`workcell`), 그리고 영속 Handle을 연결합니다.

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

위 설정은 구현자 한 자리입니다.

네 자리를 병렬로 쓰려면 Blueprint를 `migrator-01`~`migrator-04`, Handle을 `migrator-01@orders`~`migrator-04@orders`로 각각 선언하고 Main의 위임 표에도 네 대상을 적습니다.

Policy·Check·Budget은 공유해도 되지만 활성 Handle은 공유하지 않으며, 한 자리의 작업이 끝난 뒤에는 같은 Handle을 재사용할 수 있습니다.

또한 호스트의 단순 대화 재개(`--resume`)는 모듈별 완료 상태를 모르고 죽은 줄 알았던 이전 Main과 새 Main이 동시에 지시를 보내는 **사고 6**을 일으킵니다. Plugness에서는 재개 시 Task Ledger가 모듈별 상태를 복원하고 Session Volume이 git commit 체크포인트를 이어받으며, Handle은 compare-and-set으로 새 Main만 소유자로 인정해 구 프로세스 메시지를 거부하므로 **사고 6**이 해결됩니다.

### 3.2 Command Connector와 Live Config 가능 정책 구성 (사고 2 · 사고 3 · 사고 5 · 사고 7 해결)

구현자에게 일반 셸을 열어 두면 어떤 명령이든 실행할 수 있을 뿐 아니라, 긴급 차단 요청이 왔을 때 세션을 강제 재시작해야 해서 진행 중이던 모듈 맥락을 통째로 잃게 됩니다(**사고 2**). 그래서 셸(`shell: off`)을 닫는 대신 꼭 필요한 명령 두 개(`run_tests`, `migrate_staging`)만 Command Connector로 좁혀 노출합니다.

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

`run_tests`는 `^tests/[a-z_/]+$` 정규식과 `additionalProperties: false`로 테스트 경로 외의 인자를 막고, `migrate_staging`은 인자 없이 정해진 Alembic 명령만 실행합니다. Blueprint에서는 이 두 도구를 `devtools.run_tests`와 `devtools.migrate_staging`으로 부르며, 스테이징 DB를 바꾸는 마이그레이션은 처음부터 사람이 확인하도록 `ask`로 둡니다.

> **Command 도구의 한계.** Command Connector의 도구에는 `idempotency`와 `status` 필드가 없습니다. 그래서 `write: true`인 `migrate_staging`에는 `PLG-6014` 경고가 남습니다. 경고는 스냅샷 생성을 막지 않지만, 실행 결과가 불확실할 때 `reconcile`할 근거가 없다는 뜻입니다. 그래서 아래처럼 `ask` 규칙을 두어 사람이 확인하게 합니다. 이 케이스의 설정은 이 경고만 남기고 검증을 통과합니다.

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

이 정책이 실행 중 개입에서 강력한 이유는 Live Config의 **네 등급**(불변 · 축소만 · 승인 · 자유)과 **네 반영 시점**(P1 다음 도구 판정 · P2 다음 turn · P3 세션 밖 다음 주기 · P4 다음 세션)이 Codex와 Claude Code에 똑같이 적용되기 때문입니다.

보안팀 요청으로 `staging-ask`를 `deny`로 좁히면 세션을 재시작하지 않고 같은 turn 안의 다음 도구 판정(P1)부터 즉시 차단되어 **사고 2**를 해결합니다.

반대로 시작 값(`ask`)보다 느슨한 `allow`로 풀려는 시도는 `PLG-9045` 오류로 거부되고, 시작 범위 안의 되돌리기도 모두 `live history`에 남아 **사고 3**을 막습니다.

여기에 두 가지 안전망이 더 맞물립니다.

`control.stop_grace: 30s`와 `task cancel`은 터미널 `Ctrl+C`처럼 세션을 거칠게 끊지 않고 `cancelling` 상태를 거쳐 중지 요청 뒤 도착한 늦은 결과를 Main에 통합하지 않고 보류해 **사고 5**를 막습니다.

또 `module-check`에 걸어 둔 `no_progress: {same_call: 3, idle_turns: 2}`는 같은 테스트를 밤새 반복하는 구현자를 사람 없이 자동으로 멈추고 재큐잉해 **사고 7**을 차단합니다.

### 3.3 사흘 동안 일어난 일

사흘간의 마이그레이션 중 실제로 개입이 필요했던 여섯 장면을 시간순으로 살펴봅니다. 아래 기록은 나올 만한 예시이며 세션 ID는 줄였습니다.

#### Day 1 14:10 : Steering으로 방향 수정

정산 담당자가 금액 필드를 `float`로 바꾸면 반올림 오차가 생긴다고 알려 왔습니다. 지민은 Main과 실행 중인 구현자 세 개에 같은 지시를 붙입니다.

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

출력에서 볼 부분은 마지막 두 줄입니다. 다음 날 토큰이 182k에서 61k로 압축되었지만 코어가 `directive rev 12`를 고정 블록으로 다시 주입해 지시가 사라지지 않았습니다. 이후 Main이 새로 만드는 구현자 Brief에도 이 조건이 자연스럽게 반영됩니다.

#### Day 1 18:30 : Live Config로 권한 축소

강태오가 연락해 왔습니다. "스테이징 DB에 다른 팀의 데이터 이관이 진행 중이에요. 지금부터 내일 오전까지 스테이징 마이그레이션은 절대 돌리지 마세요." 지민은 세션을 멈추지 않고 도메인 전체의 정책을 좁힙니다.

Live Config의 키는 `<Kind>/<이름>:spec.<키 경로>` 형식이고 값은 JSON입니다. 정책 규칙 목록 전체를 보내되, 스테이징 규칙만 `deny`로 바꿉니다.

이 블록은 PowerShell 7.3 이상(`pwsh`)에서 실행하세요. Windows PowerShell 5.1은 JSON 인자 안의 따옴표를 없앱니다. 또 `serve`나 실행으로 설정이 활성화된 상태여야 하며, 아니면 `snapshot_absent`로 끝납니다.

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

세션 재시작 없이 같은 turn 안의 다음 호출(P1)부터 `live rev 13`이 즉시 집행되었습니다. 20분 뒤 문성민이 "모듈 테스트가 스테이징 마이그레이션을 요구한다"며 같은 규칙을 `allow`로 바꾸려 시도합니다.

```text
PLG-9045 LIVE_RELAXATION_REJECTED
{reason: relaxation_beyond_start, key: "Policy/migrator-policy:spec.rules", rule: staging-ask,
 requested: allow, start: ask, effective: deny}
```

`start: ask`보다 느슨한 `requested: allow`는 `PLG-9045` 오류로 거부되고 revision도 쓰이지 않습니다. 문성민이 할 수 있는 일은 규칙을 시작 값인 `ask`로 되돌리는 것뿐이며, 그 경우에도 각 호출은 리드 승인을 거쳐야 하고 되돌린 사실 자체는 `live history`에 누가 언제 바꿨는지 그대로 남습니다.

#### Day 2 10:30 : 승인으로 능력과 예산 확대

정산 모듈 `settlement`가 세 번째 시도에도 테스트를 통과하지 못했습니다. 지민은 이 구현자의 Class를 `worker-strong`으로 올리기로 합니다.

```sh
plugness control change-class s-mig-11 worker-strong
```

```text
[control]  change-class s-mig-11 worker → worker-strong  requires approval (model/effort: approval)
[approval] apr-9031 queued (expires 2h)
```

모델·추론 강도 상향은 승인 등급이므로 지민 혼자 결정할 수 없고 승인 요청(`apr-9031`)이 큐에 등록됩니다. 플랫폼 예산 담당인 팀장이 알림을 받고 승인합니다.

```sh
plugness approve apr-9031 --reason "settlement 모듈 한정, effort high 승인"
```

```text
[control]  change-class applied at next turn (P2): s-mig-11 resumed with effort=high
```

승인이 떨어진 뒤에야 다음 turn(P2)부터 `effort=high`로 재개되었습니다. 예산 상한 증액도 같은 방식으로 승인을 거치며, 승인 전까지는 옵션과 예산 모두 바뀌지 않습니다.

#### Day 2 15:00 : 작업 취소와 늦은 결과 보류

`legacy-report` 모듈은 다음 분기에 폐기된다는 결정이 내려왔습니다. 지민은 해당 작업을 취소합니다.

```sh
plugness task cancel orm-mig.17
```

```text
[core]  orm-mig.17 running → cancelling (stop requested, grace 30s)
[core]  orm-mig.17 devtools.run_tests finished after stop request → result held, not delivered to lead
[core]  orm-mig.17 cancelling → cancelled (session stop confirmed)
```

두 번째 줄이 핵심입니다. 취소 요청 직전에 시작된 테스트가 `stop_grace` 30초 안에 끝나 결과를 냈지만, 코어가 `result held, not delivered to lead`로 보류해 불필요한 변경이 Main에 섞이지 않았습니다.

#### Day 2 23:10 : Main 장애 복구와 소유권 전환

Main이 돌던 VM이 정기 패치로 재부팅됐습니다. 다음 날 아침 지민이 먼저 원장으로 전체 진행 상황을 확인합니다.

```sh
plugness ledger show orm-mig
```

```text
task       orm-mig   lead@orders   running (owner session s-lead, last event Day 2 23:09)
children   31 done · 3 running · 2 submitted (awaiting acceptance) · 1 cancelled · 3 queued
```

40개 모듈의 상태가 원장에 그대로 남아 있습니다. 이제 Main 세션을 재개합니다.

```ts
// 명령으로는 plugness run --resume s-lead
const session = await plugness.resume({ task_id: "orm-mig" });
```

Plugness는 끊긴 세션을 확인해 저장된 대화와 Workcell 체크포인트에서 새 시도를 시작합니다. 상주 서비스(`plugness serve`)로 운영한다면 이 명령 없이 스스로 이어 갑니다.

```text
[core]  resume orm-mig from ledger session s-lead (checkpoint Day 2 23:02, commit 8a1f3c0)
[core]  reconcile with runtime: s-mig-12 actually finished → submitted; s-mig-13, s-mig-14 alive
[core]  handle lead@orders → s-lead' (compare-and-set ok)
[core]  message from stale process (s-lead, pid 4410) rejected: not the current owner of lead@orders
```

복구 로그에서 세 가지가 확인됩니다.

첫째, `commit 8a1f3c0` 체크포인트에서 맥락을 이어받으며 하위 구현자(`s-mig-12`~`14`)의 실제 상태를 런타임과 대조해 맞췄습니다.

둘째, `lead@orders` Handle 소유권을 compare-and-set으로 새 세션(`s-lead'`)에 넘겼습니다.

셋째, 뒤늦게 살아난 구 프로세스(`pid 4410`)의 메시지는 소유자 불일치로 즉시 거부되어 이중 Main 충돌을 막았습니다.

#### Day 3 02:15 : 무진전 루프 자동 중단

지민이 자는 새벽 시간, 한 구현자가 `tests/report_export`에서 같은 실패를 반복했습니다.

```text
[s-mig-15] devtools.run_tests {path: tests/report_export}  (3rd identical call, diff unchanged for 2 turns)
[core]     no_progress detected → stop, orm-mig.22 requeued (retry 1/2)
```

`module-check`의 `no_progress` 기준(동일 호출 3회, 2턴 동안 diff 변화 없음)이 발동해 사람이 확인하기 전에 자동으로 세션을 멈추고 재큐잉했습니다. 밤새 40번 헛돌던 **사고 7**이 세 번째 시도에서 끝났습니다.

## 4. 한눈에 보는 사고별 해결 요약

| 사고 | 해결한 구성 | 효과 |
| --- | --- | --- |
| 사고 1 (압축 시 핵심 지시 소실) | `control steer` + 고정 블록 재주입 | 컨텍스트 압축 뒤에도 지시 자동 유지 |
| 사고 2 (권한 변경 시 전체 재시작) | Live Config 축소 + Command Connector | 재시작 없이 같은 turn(P1) 즉시 차단 |
| 사고 3 (권한 완화 추적 불가) | Live Config 등급 + `live history` | 시작 값 초과 완화 거부, 변경 이력 보존 |
| 사고 4 (승인 없는 상위 모델 투입) | `change-class` + Human Attach 승인 | 팀장 승인 전 옵션·예산 변경 차단 |
| 사고 5 (취소 작업의 늦은 결과 통합) | `task cancel` (`cancelling` · `stop_grace`) | 중지 요청 뒤 도착한 결과 자동 보류 |
| 사고 6 (재개 시 상태 유실·이중 Main) | Ledger·체크포인트 + Handle CAS 갱신 | 모듈 상태 복원, 구 프로세스 메시지 거부 |
| 사고 7 (야간 동일 테스트 무한 루프) | `module-check` (`no_progress`) | 반복 실패 자동 감지·중지 후 재큐잉 |

---

**다음 케이스** : [CS-F 여러 팀이 공유하는 Agent 플랫폼과 감사](cs-f-shared-platform-audit.md)에서 Agent Domain, `Project.limits`, Agent Link·Hub, Action Trail, Run Fingerprint를 다룹니다.
