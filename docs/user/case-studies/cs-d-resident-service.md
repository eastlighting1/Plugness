# CS-D 하루 수백 건을 처리하는 상주 개발 지원 서비스

> 언어: [English](../../en/case-studies/cs-d-resident-service.md) | **한국어** | [简体中文](../../zh-CN/case-studies/cs-d-resident-service.md)

> **핵심 질문:** 사람이 지켜보지 않는 Agent 서비스를 어떻게 운영할까요?
> **주연:** Intent Router · Work Dispatcher · Agent Scaler · Task Ledger · Agent Handle · Budget Guard · Agent Watch · Backend 교체와 라이브러리 진입점
> **조연:** Agent Hub(→ [CS-F](cs-f-shared-platform-audit.md)) · Output Check(→ [CS-A](cs-a-first-agent-team.md)) · Human Attach(→ [CS-B](cs-b-customer-data.md))
> **검증 상태:** `모의 모델 실행`. 이 글의 설정으로 Codex와 Claude Code에서 전체 흐름을 실행했습니다. 모델 응답과 회사 시스템은 시험용 서버로 대신했습니다. 요청 수백 건의 부하는 재현하지 않았습니다.

## 1. 등장인물과 상황

**이준호**는 개발자 300명이 일하는 B2B SaaS 회사의 개발자 플랫폼팀 SRE입니다. 플랫폼팀은 사내 이슈 트래커에 "DevAssist"라는 Agent 서비스를 붙이기로 했습니다. 이슈에 라벨을 달면 Agent가 일을 맡습니다.

- `bug` 라벨: 재현하고 수정 PR 초안을 만듭니다.
- `question` 라벨: 사내 문서를 찾아 답변을 답니다.
- `deps` 라벨: 의존성 버전을 올리고 테스트를 돌립니다.

하루 요청은 평일 300~500건이며, 월요일 오전과 릴리스 직전에 몰립니다. 준호의 상사인 플랫폼팀장 **배수진**은 조건을 두 개 걸었습니다. "이 서비스의 누적 예산은 6천 달러로 시작해요. 그리고 문제가 생기면 사람보다 먼저 시스템이 알아야 해요." 월별 예산이 필요하면 별도 기간 관리가 필요합니다. 아래 `domain_usd`는 월마다 초기화되지 않습니다.

## 2. Plugness 없이 하면

준호는 이미 사내에 익숙한 도구가 있습니다. 웹훅, 작업 큐, 워커, 모니터링입니다. 하지만 이 도구들을 그대로 이어 붙여 Agent 서비스를 돌리자 여섯 가지 운영 사고가 연달아 발생했습니다.

먼저 요청 분기와 작업 소유권이 어긋났습니다. 이슈 트래커 웹훅에 라벨별 `if` 분기를 달아 두었더니, 라벨이 없거나 `bug, question`처럼 라벨이 둘 붙은 이슈는 어디로도 가지 못하고 그대로 사라졌습니다(**사고 1**). Celery나 SQS 같은 작업 큐에 워커를 붙였을 때도 문제가 남았습니다. 큐는 "메시지 전달"만 보장할 뿐 "작업 상태"를 알지 못하기 때문에, 가시성 타임아웃이 Agent의 긴 작업보다 짧아 같은 이슈를 두 워커가 동시에 처리하는 충돌이 생겼습니다(**사고 2**). 고정된 워커에 cron 헬스체크를 붙여 두었지만, 모델 호출에서 멈춘 워커는 프로세스가 살아 있어 헬스체크를 통과했고 그사이 이슈 30개가 한나절 묶여 버렸습니다(**사고 3**).

비용 통제와 운영 가시성도 기존 도구만으로는 부족했습니다. 클라우드 청구 대시보드는 비용을 다음 날 집계했기 때문에, 루프에 빠진 작업 하나가 밤새 200달러를 쓰는 일을 막지 못했습니다(**사고 4**). 외부 시스템과 연결하려고 봇 계정 하나로 코멘트를 달게 했지만 워커를 재시작하면 세션이 바뀌어, 리뷰어가 "@devassist 이거 다시 봐줘"라고 불러도 이전 작업과 이어지지 않았습니다(**사고 5**). 로그를 모아 대시보드를 만들어 두어도 성공률 하락은 이틀 뒤에야 눈에 띄었고, 허용·거부 판정 수 같은 Agent 고유 지표는 아예 잡히지 않았습니다(**사고 6**).

익숙한 도구들은 각자 잘 작동합니다. 문제는 그 도구들이 **Agent 작업의 상태**를 모른다는 것입니다. 큐는 메시지를, 모니터링은 프로세스를, 청구서는 금액을 압니다. "이 이슈는 지금 누가 무엇을 하고 있고, 얼마를 썼고, 끝났는가"를 아는 곳이 없습니다.

## 3. Best practice

아래 구조도는 상주 프로세스(`plugness serve`) 안에서 Intent Router, Task Ledger, Work Dispatcher, Agent Scaler, Budget Guard, 그리고 Agent Watch가 어떻게 맞물려 동작하는지 보여 줍니다.

```mermaid
flowchart TD
    Webhook["이슈 웹훅 (Plugness.open)"] --> Router["Intent Router (task_type -> 키워드 -> 분류)"]
    Router -- "미일치" --> Human["사람 검토 큐 (human_review)"]
    Router -- "담당 확정" --> Ledger["Task Ledger + Queue (Postgres Backend)"]
    Ledger --> Dispatcher["Work Dispatcher (원자적 claim + 20분 lease)"]
    Scaler["Agent Scaler (최대 12, idle 10분)"] --> Dispatcher
    Budget["Budget Guard (작업 4 USD, 일 250 USD, 도메인 6000 USD)"] -. "소진 시 배정 중단" .-> Dispatcher
    Dispatcher --> Workers["워커 풀 (bugfixer / doc-answerer / dep-bumper)"]
    Workers --> Watch["Agent Watch (OTLP 내보내기 + 알람)"]
```

### 3.1 설정 파일

```yaml
# .plugness/routes/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: devassist-routes}
spec:
  intent:
    task_types: {bugfix: bugfixer, doc-answer: doc-answerer, dep-bump: dep-bumper}
    keywords:
      - {id: kw-bug,  any: [버그, 에러, 재현, exception, stack trace], blueprint: bugfixer}
      - {id: kw-deps, any: [의존성, 업그레이드, CVE, bump], blueprint: dep-bumper}
    classify:
      enabled: true
      class: router
      choices: [bugfixer, doc-answerer, dep-bumper]
    on_no_match: human_review
```

```yaml
# .plugness/operations/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Operations
metadata: {name: devassist-ops}
spec:
  dispatch:
    max_concurrent: 12
    lease: 20m
    heartbeat: 30s
    policies:
      - {id: keep-one-bugfixer, blueprint: bugfixer, min_queue: 1}
  scale:
    k: 4
    max: 12
    interval: 30s
    idle_timeout: 10m
    retries: {max: 2, backoff_base: 1m, backoff_cap: 10m, jitter_permille: 200}
```

```yaml
# .plugness/budgets/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Budget
metadata: {name: devassist-budget}
spec:
  limits:
    task_usd: "4"
    day_usd: "250"
    domain_usd: "6000"
  pricing:
    version: "2026-12"
    models:
      claude-sonnet-5-5: {input_per_mtok: "3", output_per_mtok: "15"}
      claude-haiku-5-5:  {input_per_mtok: "1", output_per_mtok: "5"}
  on_exhausted: waiting
  waiting_timeout: 12h
```

```yaml
# .plugness/watch/devassist.yaml
apiVersion: plugness/v1alpha1
kind: Watch
metadata: {name: devassist-watch}
spec:
  alarms:
    - {id: success-drop, metric: task_success_permille, op: lt, threshold: 850, window: 1h}
    - {id: cost-spike,   metric: cost_micro_usd,        op: gt, threshold: 40000000, window: 1h}
    - {id: deny-burst,   metric: decisions_deny,        op: gt, threshold: 50, window: 15m}
  export:
    otlp: {enabled: true, endpoint: https://otel.internal.example:4318, protocol: http_protobuf, interval: 30s}
```

```yaml
# plugness.yaml (일부)
spec:
  include: [.plugness/extensions/postgres-ledger.yaml, .plugness/extensions/postgres-queue.yaml]
  domains:
    - id: devassist
  backends:
    ledger: {extension: postgres-ledger, options: {dsn_secret: secret://ledger_pg}}
    queue:  {extension: postgres-queue,  options: {dsn_secret: secret://ledger_pg}}
  retention: {ledger: 180d, trail: 400d, payload: redacted}
```

```yaml
# .plugness/blueprints/bugfixer.yaml (일부) — doc-answerer, dep-bumper도 같은 형식
spec:
  handle: bugfixer@devassist
  class: worker
  budget: devassist-budget
  check: bugfix-check
```

```ts
// services/devassist/webhook.ts — 회사의 기존 웹훅 서버에 라이브러리로 붙인다
import { Plugness } from "plugness";

const plugness = await Plugness.open("/srv/devassist", {
  domain: "devassist",
  endpoint: process.env.PLUGNESS_ENDPOINT, tokenPath: process.env.PLUGNESS_TOKEN, // 실행 중인 serve에 연결한다
}); // 웹훅 서버 종료 시 plugness.close()를 호출한다.

export async function onIssueLabeled(issue: Issue) {
  // 담당은 Plugness가 고른다. bug 라벨이 있으면 작업 유형을 함께 보낸다.
  return await plugness.tasks.submit({
    text: issue.title + "\n" + issue.body,
    ...(issue.labels.includes("bug") ? {task_type: "bugfix"} : {}),
    inputs: [issue.url], base_commit: issue.headSha, done_criteria: ["Check passes"],
  });
}
```

이 연산은 Intent Router가 고른 담당에게 `queued` 작업을 만들고 바로 돌아옵니다. 실행은 상주 프로세스가 맡습니다.

```sh
plugness --root /srv/devassist serve
```

### 3.2 실행과 결과

**월요일 09:00~09:40, 요청이 몰립니다.** 다음은 그때 일어난 일을 시간순으로 정리한 예시입니다. 작업 ID는 읽기 쉽게 줄였습니다.

**동시성 전제:** `bugfixer@devassist`는 한 자리입니다. 12자리 풀은 `bugfixer-01@devassist`, `bugfixer-02@devassist`처럼 각 자리의 Blueprint·Handle을 따로 선언합니다. 다른 내용이 같으면 배정기가 빈 자리를 고릅니다. 위에 보여 준 단일 Blueprint만으로 12개 세션을 만들 수 없습니다. 아래 `w-07` 같은 이름은 이런 서로 다른 자리를 뜻합니다.

```text
09:00:12 router   iss-4410  task_type=bugfix            → bugfixer   (rule: task_type)
09:00:13 router   iss-4411  no label, "CVE-2026-1182 대응" → dep-bumper (rule: kw-deps)
09:00:15 router   iss-4412  no label, "온보딩 문서 어디?"   → doc-answerer (rule: classify)
09:00:16 router   iss-4413  no label, "이번 분기 OKR 정리"  → human_review (classify: out of choices)
09:00:30 scaler   queue 37 → target min(12, ceil(37/4)) = 10 workers (was 3)
09:00:31 dispatch iss-4410 queued → claimed by w-07 (lease 20m)
09:00:31 dispatch iss-4410 claim by w-09 rejected (already claimed)
09:14:02 scaler   w-04 no events for 10m on iss-4398 → stop, requeue (retry 1/2, backoff 1m)
09:22:40 core     iss-4401 checking → failed (bugfix-check: regression exit 1 after 1 retry)
09:23:05 core     iss-4405 running → waiting (input: reproduction steps missing)
09:40:00 watch    alarm deny-burst: decisions_deny 63 > 50 in 15m (blueprint dep-bumper)
```

준호는 `deny-burst` 알람을 보고 원인을 찾습니다. `dep-bumper`가 허용되지 않은 패키지 레지스트리에 반복 접근하고 있었습니다. 정책이 막고 있었으므로 피해는 없었습니다. 준호는 Blueprint의 안내 문구를 고칩니다.

**작업 상태를 확인합니다.**

```sh
plugness --root /srv/devassist ledger ls
```

```text
TASK      TYPE        HANDLE                  STATE      ATTEMPT  COST
iss-4398  bugfix      bugfixer-04@devassist      running    2        $1.12
iss-4401  bugfix      bugfixer-01@devassist      failed     2        $2.40
iss-4405  bugfix      bugfixer-05@devassist      waiting    1        $0.31
iss-4410  bugfix      bugfixer-07@devassist      running    1        $0.18
…
```

분류되지 않은 `iss-4413`은 Ledger에 오르기 전 단계에 있으며, 담당자 선택을 기다리며 승인 큐에 있습니다(`plugness approve --list`). 준호가 담당 Blueprint를 고르면 그때 작업이 만들어지고, 거절하면 요청이 끝납니다.

**목요일 오후 4시, 일 예산 소진.**

```text
16:05:41 budget   day_usd 250.00 reached → new claims paused, 9 tasks waiting (timeout 12h)
16:05:41 scaler   target 0 new workers (budget exhausted)
```

진행 중인 작업은 다음 turn을 시작하지 않고 멈춥니다. 일 합계는 UTC 00:00(한국 시간 09:00)에 새 구간으로 넘어갑니다. 새 claim은 그 이후 task·session·Domain 누적 상한도 허용할 때만 가능합니다. 이미 `waiting`인 작업은 대기 시한과 재개 조건을 따르므로 날짜가 바뀌었다고 자동 완료되거나 반드시 재개되는 것은 아닙니다.

## 4. 톺아보기

### 조각 1. 요청을 담당자에게 — 규칙이 먼저, 모델은 마지막

```yaml
intent:
  task_types: {bugfix: bugfixer, ...}
  keywords:   [...]
  classify:   {enabled: true, choices: [bugfixer, doc-answerer, dep-bumper]}
  on_no_match: human_review
```

- **무엇을 했나.** Intent Router가 세 단계로 담당 Blueprint를 고릅니다. 1순위는 요청의 `task_type` 필드, 2순위는 키워드 표, 3순위는 모델 분류입니다. 모델 분류의 출력은 선택지(enum)로 제한하며, 선택지 밖이면 사람 검토 큐로 보냅니다. 선택 결과와 근거는 모두 기록됩니다.
- **왜 필요한가.** **사고 1**은 분기 규칙이 처리하지 못한 요청이 버려졌기 때문에 발생했습니다. 여기서는 처리하지 못한 요청도 `human_review`라는 갈 곳이 있습니다. 결정론적인 규칙을 앞에 두면 대부분의 요청이 모델 없이 분류되고, 모델은 정말 애매한 요청에만 쓰입니다.
- **변경.** 라우팅 규칙은 세션 밖의 계층이므로 자유롭게 바꿀 수 있으며 다음 요청부터 적용됩니다.

### 조각 2. 한 작업은 한 작업자만 — claim과 lease

```yaml
dispatch: {max_concurrent: 12, lease: 20m, heartbeat: 30s}
```

- **무엇을 했나.** Work Dispatcher는 요청 내용을 보지 않습니다. 승인된 작업을 빈 Agent Instance에 원자적으로 배정(claim)할 뿐입니다. 배정에는 lease가 붙고, lease가 만료되면 작업은 `queued`로 돌아갑니다. 이미 배정한 작업의 lease 시간은 배정 시점의 값으로 고정됩니다.
- **왜 필요한가.** **사고 2**는 큐의 가시성 타임아웃이 Agent 작업 길이를 몰랐기 때문에 생겼습니다. claim은 Task Ledger 위의 원자적 갱신이므로 두 번째 claim은 거부됩니다(3.2절의 `claim by w-09 rejected`).

### 조각 3. 멈춘 작업자는 교체하고, 한도를 넘으면 실패로 끝낸다

```yaml
scale:
  k: 4
  max: 12
  idle_timeout: 10m
  retries: {max: 2, backoff_base: 1m, backoff_cap: 10m}
```

- **무엇을 했나.** Agent Scaler가 목표 작업자 수를 `min(max, ceil(큐 길이 / k))`로 계산합니다. 마지막 이벤트 뒤 10분 동안 이벤트가 없으면 세션을 멈추고 작업을 다시 큐에 넣습니다. 재시도가 상한에 닿으면 `failed`로 바꿉니다.
- **왜 필요한가.** **사고 3**은 "프로세스가 살아 있음"을 "일하고 있음"으로 착각했기 때문에 생겼습니다. Scaler는 Agent 이벤트(도구 호출, turn 완료)를 기준으로 판단합니다. 계산식이 고정되어 있으므로 "왜 지금 10개인가"를 언제든 설명할 수 있습니다.

### 조각 4. 작업 상태의 단일 원본

```text
queued → claimed → running → checking → done | failed
         + waiting · reconcile · cancelling · cancelled
```

- **무엇을 했나.** 모든 작업의 상태를 Task Ledger 하나에 둡니다. 상태 전이는 트랜잭션이고, 전이 규칙은 Plugness 코어에 고정되어 있어 Agent가 직접 상태를 바꿀 수 없습니다.
- **왜 필요한가.** 실패 원인마다 다른 상태로 갑니다. 이것이 Ecosystem 설계의 "실패 원인에 따른 대응"입니다.
  - 입력 부족 → `waiting`. 재현 절차가 없는 `iss-4405`는 재시도해도 소용없으므로 이슈 작성자의 답을 기다립니다.
  - 도구·환경 실패 → 재큐잉과 백오프. 멈춘 `iss-4398`은 다른 작업자가 이어받습니다.
  - 결과 미달 → `failed`. 검사를 통과하지 못한 `iss-4401`은 검사 보고와 함께 끝납니다.
  - 외부 쓰기 결과 불확실 → `reconcile`. 이 경우는 [CS-B](cs-b-customer-data.md)에서 다룹니다.

### 조각 5. 세션이 바뀌어도 이름은 그대로

```yaml
handle: bugfixer@devassist
```

- **무엇을 했나.** Agent Handle은 다른 Agent, 사람, 시스템이 이 Agent를 찾는 고정 이름입니다. Handle은 현재 활성 세션을 가리키며, 매핑은 Ledger에 저장되고 compare-and-set으로 갱신됩니다.
- **왜 필요한가.** **사고 5**는 외부가 세션 ID를 직접 알아야 했기 때문에 생겼습니다. 작업자가 교체되어도 Handle의 매핑만 바뀌므로 이슈 트래커는 계속 같은 이름으로 메시지를 보낼 수 있습니다. 여러 Handle 사이의 메시지 중개는 [CS-F](cs-f-shared-platform-audit.md)의 Agent Hub에서 다룹니다.

### 조각 6. 돈의 상한은 집행된다

```yaml
limits: {task_usd: "4", day_usd: "250", domain_usd: "6000"}
pricing: {version: "2026-12", ...}
on_exhausted: waiting
```

- **무엇을 했나.** Budget Guard가 turn이 끝날 때마다 "사용량 × 단가표"로 누적 비용을 계산합니다. 상한을 넘으면 그 세션은 다음 turn을 시작하지 않고, Scaler는 새 claim을 멈춥니다. 상한은 작업, 세션, 일, Domain 단위로 걸 수 있으며 단가표 버전은 Run Fingerprint에 남습니다.
- **왜 필요한가.** **사고 4**는 비용을 사후에 집계했기 때문에 발생했습니다. `task_usd: "4"`는 다음 turn 시작을 막는 기준입니다. 진행 중인 turn의 비용까지 미리 예약하는 절대 최대 청구액은 아니므로 마지막 turn에서 초과할 수 있습니다. `day_usd`는 UTC 일 합계, `domain_usd`는 Domain 전체 누적 상한입니다. `waiting` 작업은 승인된 예산과 재개 조건·대기 시한에 따라 처리됩니다.
- **변경.** 상한을 줄이는 것은 즉시 가능하지만, 늘리려면 승인이 필요합니다. 그 장면은 [CS-E](cs-e-live-intervention.md)에서 다룹니다.

### 조각 7. 사람보다 먼저 시스템이 안다

```yaml
alarms:
  - {id: success-drop, metric: task_success_permille, op: lt, threshold: 850, window: 1h}
  - {id: deny-burst,   metric: decisions_deny,        op: gt, threshold: 50,  window: 15m}
```

- **무엇을 했나.** Agent Watch가 지표를 모아 OpenTelemetry로 내보내고, 고정 임계값 규칙으로 알람을 냅니다. 지표에는 판정 지연, 허용·승인 요청·거부 판정 수, 토큰, 비용, 작업 성공률처럼 Agent에만 있는 신호가 포함됩니다.
- **왜 필요한가.** **사고 6**은 범용 지표만 있었기 때문에 생겼습니다. 거부 판정이 갑자기 늘었다는 것은 정책은 제대로 막고 있지만 Agent의 지시나 환경이 잘못됐다는 신호입니다. 3.2절에서 준호가 `dep-bumper`의 문제를 찾은 경로가 바로 이것입니다. 지표 이름과 단위는 Plugness 버전에 고정되므로 대시보드가 깨지지 않습니다.

### 조각 8. 회사의 인프라 위에 올린다

```yaml
backends:
  ledger: {extension: postgres-ledger, ...}
  queue:  {extension: postgres-queue, ...}
```
```ts
const plugness = await Plugness.open("/srv/devassist", {
  domain: "devassist", endpoint: process.env.PLUGNESS_ENDPOINT, tokenPath: process.env.PLUGNESS_TOKEN,
});
```

- **무엇을 했나.** Ledger와 큐의 기본 구현(SQLite)을 회사 Postgres 어댑터로 바꿨습니다. 어댑터는 `type: backend`인 Extension 리소스로 선언하고 `include`로 불러옵니다. 기존 웹훅 서버에는 CLI가 아니라 라이브러리로 붙였습니다.
- **왜 필요한가.** Plugness는 프로젝트의 인프라를 알지 못합니다. 외부 인프라는 Backend 인터페이스 뒤에 있고, 프로젝트가 어댑터로 교체합니다. 어댑터가 인터페이스를 지키는지는 `plugness backend test postgres-ledger`로 확인할 수 있습니다. 라이브러리와 CLI는 같은 코어를 쓰므로 판정 결과가 같습니다. 준호는 운영 중 상태 확인에는 CLI(`ledger ls`)를, 서비스 통합에는 라이브러리를 씁니다.

## 5. 이 케이스의 경계

- 이슈를 잘 고치는지는 각 Blueprint와 검사 명령의 품질에 달려 있습니다. Plugness는 작업이 공정하게 배정되고, 멈추지 않고, 예산 안에서 끝나도록 보장합니다.
- 컨테이너 오케스트레이션과 서버 배포는 준호의 인프라가 맡습니다. `plugness serve`는 그 위에서 도는 프로세스입니다.
- 알람 이후의 대응은 사람의 몫입니다. Plugness는 알람과 근거(어떤 Blueprint, 어떤 판정)를 제공합니다.
