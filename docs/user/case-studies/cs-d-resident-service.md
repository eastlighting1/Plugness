# CS-D 하루 수백 건을 처리하는 상주 개발 지원 서비스

> 언어 : [English](../../en/case-studies/cs-d-resident-service.md) | **한국어** | [简体中文](../../zh-CN/case-studies/cs-d-resident-service.md)

**핵심 질문** : 사람이 지켜보지 않는 Agent 서비스를 어떻게 운영할까요?

- **다루는 기능** : Intent Router · Work Dispatcher · Agent Scaler · Task Ledger · Agent Handle · Budget Guard · Agent Watch · Backend 교체와 라이브러리 진입점
- **함께 참고** : Agent Hub([CS-F](cs-f-shared-platform-audit.md)) · Output Check([CS-A](cs-a-first-agent-team.md)) · Human Attach([CS-B](cs-b-customer-data.md))
- **검증 상태** : 모의 모델로 Codex와 Claude Code 양쪽 전체 흐름을 실행했습니다. 모델 응답과 회사 시스템은 시험용 서버로 대신했으며, 수백 건 부하는 재현하지 않았습니다.

## 1. 등장인물과 상황

**이준호**는 개발자 300명이 일하는 B2B SaaS 회사의 개발자 플랫폼팀 SRE입니다. 플랫폼팀은 사내 이슈 트래커에 "DevAssist"라는 Agent 서비스를 붙이기로 했습니다. 이슈에 라벨을 달면 Agent가 일을 맡습니다.

- `bug` 라벨 : 재현하고 수정 PR 초안을 만듭니다.
- `question` 라벨 : 사내 문서를 찾아 답변을 답니다.
- `deps` 라벨 : 의존성 버전을 올리고 테스트를 돌립니다.

하루 요청은 평일 300~500건이며, 월요일 오전과 릴리스 직전에 몰립니다. 준호의 상사인 플랫폼팀장 **배수진**은 조건을 두 개 걸었습니다.

"이 서비스의 누적 예산은 6천 달러로 시작해요. 그리고 문제가 생기면 사람보다 먼저 시스템이 알아야 해요." 월별 예산이 필요하면 별도 기간 관리가 필요합니다.

아래 `domain_usd`는 월마다 초기화되지 않습니다.

## 2. Plugness 없이 하면 생기는 여섯 가지 사고

준호는 웹훅, 작업 큐, 워커, 모니터링처럼 사내에 익숙한 도구를 그대로 이어 붙여 Agent 서비스를 돌렸지만 여섯 군데서 운영 사고가 연달아 터졌습니다.

### 사고 1 : 라벨 예외 이슈가 사라집니다

- **시도** : 웹훅 핸들러에 라벨 이름별 `if` 분기를 직접 적어 담당 Agent를 골랐습니다.

  ```ts
  if (labels.includes("bug")) enqueue("bugfixer", issue);
  else if (labels.includes("question")) enqueue("doc-answerer", issue);
  else if (labels.includes("deps")) enqueue("dep-bumper", issue);
  // 라벨 없음 또는 복합 라벨은 분기 누락
  ```

- **결과** : 라벨이 없거나 `bug`와 `question`이 함께 붙은 이슈가 어디로도 배정되지 못하고 조용히 누락되었습니다.

### 사고 2 : 같은 이슈를 두 워커가 동시에 처리합니다

- **시도** : 일반 메시지 큐에 가시성 타임아웃 5분을 걸어 Agent 워커에 작업을 분배했습니다.

  ```yaml
  # queue-worker.yaml
  visibility_timeout: 300s
  concurrency: 12
  ```

- **결과** : 일반 큐는 Agent 작업 상태를 모르고 가시성 타임아웃이 실제 실행 시간보다 짧아, 아직 처리 중인 이슈가 다른 워커에 중복 배정되었습니다.

### 사고 3 : 멈춘 워커를 헬스체크가 못 잡습니다

- **시도** : 워커 장애를 감지하려고 프로세스 생존 여부만 보는 cron 헬스체크를 붙였습니다.

  ```sh
  # 5분마다 워커 PID 확인
  pgrep -f "devassist-worker" || systemctl restart devassist-worker
  ```

- **결과** : 모델 호출에서 응답 없이 멈춘 워커도 프로세스는 살아 있어 헬스체크를 통과했고, 그사이 이슈 30개가 한나절 동안 묶였습니다.

### 사고 4 : 비용 폭주를 다음 날에야 압니다

- **시도** : 별도의 실시간 비용 제한 없이 클라우드 청구 대시보드로 사용량을 확인했습니다.

  ```sh
  # 일일 배치로 전날 LLM 청구 금액 조회
  aws ce get-cost-and-usage --time-period Start=2026-12-09,End=2026-12-10
  ```

- **결과** : 청구가 다음 날 집계되다 보니 루프에 빠진 작업 하나가 밤새 200달러를 쓰는 일을 막지 못했습니다.

### 사고 5 : 워커 재시작 뒤 대화가 끊깁니다

- **시도** : 공용 봇 계정 하나로 이슈에 코멘트를 달게 하고 세션 ID는 워커 메모리에만 두었습니다.

  ```ts
  const activeSessions = new Map<string, string>(); // 워커 재시작 시 초기화
  postComment(issue.id, reply, { as: "devassist-bot" });
  ```

- **결과** : 워커가 재시작되면 세션 연결이 끊어져 리뷰어가 다시 호출해도 이전 작업 맥락과 이어지지 않았습니다.

### 사고 6 : Agent 고유 이상 신호가 보이지 않습니다

- **시도** : 기존 서버 로그 대시보드에서 HTTP 상태 코드와 오류 건수만 모니터링했습니다.

  ```text
  # 기존 알람 규칙
  http_5xx_rate > 1% for 5m -> pagerduty
  ```

- **결과** : 성공률 하락을 이틀 뒤에야 발견했고, 정책 거부 판정 급증 같은 Agent 고유 지표는 아예 잡히지 않았습니다.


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

### 3.1 Intent Router와 Operations로 라우팅·배정·확장 고정 (사고 1 · 사고 2 · 사고 3 해결)

웹훅 핸들러에 `if` 분기를 직접 적어 두면 라벨이 없거나 복합 라벨이 붙은 이슈가 조용히 사라집니다(**사고 1**). 그렇다고 모든 요청을 모델에 던져 분류하면 비용과 지연이 커집니다.

Plugness의 Intent Router는 결정적 규칙을 먼저 쓰고 모델 분류는 마지막 수단으로만 두며, 그래도 갈 곳이 없는 이슈는 사람 검토 큐로 보냅니다.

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

평가 순서는 위에서 아래입니다. 명시적 `task_type`이 있으면 즉시 배정하고, 없으면 `keywords` 표에서 `CVE`나 `stack trace` 같은 단어를 찾습니다.

둘 다 맞지 않을 때만 경량 `router` Class로 `choices` 셋 중 하나를 고르고, 선택지 밖의 요청은 `on_no_match: human_review`로 승인 큐에 넘겨 **사고 1**의 조용한 누락을 없앱니다.

라우팅 규칙은 세션 밖 계층이므로 운영 중에도 다음 요청부터 바로 수정할 수 있습니다.

배정과 확장은 일반 메시지 큐와 PID 헬스체크 대신 `Operations` 리소스로 묶습니다. 일반 큐에 5분 가시성 타임아웃을 걸면 오래 걸리는 Agent 작업이 다른 워커에 중복 배정되고(**사고 2**), `pgrep`으로 프로세스 생존 여부만 보면 모델 호출에서 멈춘 워커를 정상으로 오판합니다(**사고 3**).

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

`dispatch`는 Task Ledger 트랜잭션 위에서 원자적 `claim`을 집행하고 20분 `lease`와 30초 `heartbeat`를 유지합니다.

이미 점유된 작업에 다른 워커가 `claim`을 시도하면 트랜잭션 단계에서 즉시 거부되므로 **사고 2**의 중복 실행이 차단됩니다. `policies`의 `keep-one-bugfixer`는 큐에 버그 작업이 남아 있을 때 최소 한 자리를 보장합니다.

`scale`은 30초마다 `min(max, ceil(큐 길이 / k))` 공식으로 목표 워커 수를 계산해 최대 12개까지 자동으로 늘립니다.

특히 `idle_timeout: 10m`은 프로세스 PID가 아니라 도구 호출·turn 완료 같은 실제 진행 이벤트를 감시합니다.

10분 동안 이벤트가 없는 워커는 멈춘 것으로 판단해 중지하고 지수 백오프(`backoff_base: 1m`, `backoff_cap: 10m`, `jitter_permille: 200`)로 재큐잉하므로 **사고 3**을 사람 개입 없이 복구합니다.

### 3.2 Budget Guard와 Agent Watch로 비용·이상 신호 통제 (사고 4 · 사고 6 해결)

다음 날 집계되는 클라우드 청구 대시보드만 바라보고 있으면 야간 루프 하나로 200달러가 사라지는 **사고 4**를 막을 수 없습니다. Plugness에서는 `Budget` 리소스로 작업·일·도메인 세 층의 상한을 실시간으로 집행합니다.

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

Budget Guard는 고정된 단가표(`pricing.version: "2026-12"`)를 기준으로 매 turn이 끝날 때마다 비용을 즉시 누적합니다.

`task_usd: "4"`, `day_usd: "250"`, `domain_usd: "6000"` 중 어느 하나라도 닿으면 다음 turn과 새 배정을 바로 멈추고 작업을 `waiting` 상태(`waiting_timeout: 12h`)로 돌려 **사고 4**를 차단합니다.

상한을 낮추는 변경은 즉시 적용되지만, 상한을 올리려면 승인 절차를 거쳐야 합니다([CS-E](cs-e-live-intervention.md)).

운영 이상을 잡는 관측 역시 기존 서버의 HTTP 5xx 알람만으로는 부족합니다. Agent가 정책에 계속 막히거나 작업 성공률이 떨어져도 웹 서버는 200 OK를 반환하기 때문입니다(**사고 6**). 그래서 Agent 고유 지표를 감시하는 `Watch` 리소스를 붙입니다.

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

1시간 성공률 85% 미만(`task_success_permille < 850`), 1시간 비용 40달러 초과(`cost_micro_usd > 40000000`), 15분 정책 거부 50건 초과(`decisions_deny > 50`) 세 조건을 알람으로 걸고, 모든 지표를 30초마다 회사 OpenTelemetry 수집기로 내보냅니다. 덕분에 사람보다 시스템이 먼저 이상 패턴을 잡아 **사고 6**을 해결합니다.

### 3.3 Postgres Backend, Agent Handle, 웹훅 라이브러리 연동 (사고 5 해결)

세션 ID를 워커 프로세스 메모리에만 들고 있으면 워커가 재시작되는 순간 진행 중이던 대화가 끊어지는 **사고 5**가 발생합니다. 상주 서비스에서는 기본 SQLite 대신 회사 Postgres를 영속 Backend로 연결하고, 워커 수명과 분리된 Agent Handle을 부여합니다.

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

`backends`에 `postgres-ledger`와 `postgres-queue` 확장을 연결하되 DB 접속 문자열은 평문 대신 `secret://ledger_pg` 참조로 넘깁니다.

교체한 어댑터가 코어 계약을 만족하는지는 운영 전에 `plugness backend test postgres-ledger`로 검증할 수 있습니다. `retention`으로 원장 180일, 감사 기록 400일 보관과 페이로드 마스킹(`redacted`)까지 함께 고정합니다.

각 워커 Blueprint에는 고정된 `handle`과 예산, 완료 검사를 연결합니다.

```yaml
# .plugness/blueprints/bugfixer.yaml (일부) — doc-answerer, dep-bumper도 같은 형식
spec:
  handle: bugfixer@devassist
  class: worker
  budget: devassist-budget
  check: bugfix-check
```

`bugfixer@devassist` 같은 Handle은 Postgres Ledger 위에서 compare-and-set으로 현재 활성 세션을 가리킵니다.

워커가 재시작되거나 다른 프로세스로 교체돼도 같은 Handle로 대화를 이어 갈 수 있어 **사고 5**가 해결됩니다(Handle 간 메시지 중개는 [CS-F](cs-f-shared-platform-audit.md) 참고).

또한 모든 작업 상태는 Task Ledger 트랜잭션으로만 전이되어 입력 부족은 `waiting`, 환경·도구 실패는 재큐잉, 검사 미달은 `failed`, 불확실한 외부 쓰기는 `reconcile`([CS-B](cs-b-customer-data.md))로 명확히 구분됩니다.

기존 이슈 트래커 웹훅 서버에서는 별도 HTTP 래퍼를 만들지 않고 `Plugness.open` 라이브러리로 실행 중인 상주 프로세스에 직접 연결합니다.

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

`plugness.tasks.submit`은 Intent Router가 고른 담당에게 `queued` 작업을 만들고 바로 반환하며, 웹훅 라이브러리와 운영자 CLI가 같은 코어를 공유하므로 어느 경로로 호출해도 판정 결과가 일치합니다. 실제 큐 소비와 워커 확장은 상주 프로세스 하나가 맡습니다.

```sh
plugness --root /srv/devassist serve
```

### 3.4 실행과 결과

평일 중 가장 트래픽이 몰리는 월요일 오전과 주 후반 일 예산 소진 시점을 세 단계로 나누어 살펴봅니다. 작업 ID는 읽기 쉽게 줄였습니다.

> **동시성 전제** : `bugfixer@devassist`는 한 자리입니다. 12자리 풀은 `bugfixer-01@devassist`, `bugfixer-02@devassist`처럼 각 자리의 Blueprint·Handle을 따로 선언합니다. 다른 내용이 같으면 배정기가 빈 자리를 고릅니다. 위에 보여 준 단일 Blueprint만으로 12개 세션을 만들 수 없습니다. 아래 `w-07` 같은 이름은 이런 서로 다른 자리를 뜻합니다.

#### 1단계 : 월요일 오전 폭주와 자동 라우팅·배정·경보

월요일 09:00~09:40 사이에 요청이 한꺼번에 밀려들 때 상주 프로세스 로그에서 일어나는 일입니다.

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

이 로그에서 주목할 장면은 네 군데입니다.

- **4단계 라우팅** : `iss-4410`은 `task_type`, `iss-4411`은 `kw-deps` 키워드, `iss-4412`는 `classify` 모델 분류로 배정되었고, 선택지 밖인 `iss-4413`은 버려지지 않고 `human_review`로 넘어갔습니다.
- **자동 확장과 중복 배정 차단** : 큐가 37건으로 늘자 Scaler가 워커를 3개에서 10개(`min(12, ceil(37/4))`)로 늘렸고, 같은 시각 `iss-4410`을 잡으려던 `w-09`의 중복 `claim`은 즉시 거부되었습니다.
- **무응답 워커 자동 복구와 상태 분리** : `w-04`가 10분간 이벤트를 내지 못하자 Scaler가 자동으로 중지하고 1분 백오프로 재큐잉했습니다. 또한 테스트 실패(`iss-4401`)는 `failed`, 재현 단계 누락(`iss-4405`)은 `waiting`으로 원인이 갈라집니다.
- **조기 경보(`deny-burst`)** : 09:40에 15분 정책 거부가 63건으로 임계값(50건)을 넘기자 알람이 울렸습니다. 준호가 확인해 보니 `dep-bumper`가 허용되지 않은 패키지 레지스트리에 반복 접근하고 있었고, 정책이 이미 막고 있었으므로 피해 없이 Blueprint 안내 문구만 고쳐 해결했습니다.

#### 2단계 : 작업 원장 조회와 사람 검토 큐 확인

운영 중 전체 작업 현황과 누적 비용은 `ledger ls` 한 줄로 확인합니다.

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

각 작업의 담당 Handle, 현재 상태, 시도 횟수, 실시간 누적 비용이 한 표에 나타납니다. 앞서 `human_review`로 빠진 `iss-4413`은 아직 Ledger에 오르기 전 단계로 승인 큐(`plugness approve --list`)에 대기하고 있으며, 준호가 담당 Blueprint를 고르면 그때 작업이 생성되고 거절하면 요청이 종료됩니다.

#### 3단계 : 일 예산 소진과 안전한 배정 정지

목요일 오후 4시, 누적 비용이 일 상한(`day_usd: "250"`)에 닿으면 Budget Guard와 Scaler가 동시에 브레이크를 겁니다.

```text
16:05:41 budget   day_usd 250.00 reached → new claims paused, 9 tasks waiting (timeout 12h)
16:05:41 scaler   target 0 new workers (budget exhausted)
```

진행 중이던 작업은 다음 turn을 시작하지 않고 멈추며, 대기 중이던 9건은 `waiting`(시한 12시간) 상태로 보존되고 Scaler의 새 워커 목표도 `0`으로 내려갑니다.

일 합계는 UTC 00:00(한국 시간 09:00)에 새 구간으로 넘어가며, 새 claim은 그 이후 작업·세션·Domain 누적 상한도 허용할 때만 재개됩니다.

이미 `waiting`에 들어간 작업은 각자의 대기 시한과 재개 조건을 따르므로 날짜가 바뀌었다고 자동 완료되거나 무조건 재개되지는 않습니다.

## 4. 한눈에 보는 사고별 해결 요약

| 사고 | 해결한 구성 | 효과 |
| --- | --- | --- |
| 사고 1 (라벨 예외 이슈 누락) | Intent Router (`task_types`·키워드·분류) | 미분류 이슈도 `human_review`로 보전 |
| 사고 2 (이슈 중복 처리) | Work Dispatcher (원자적 `claim` + `lease`) | 중복 claim 거부, 만료 시 자동 재큐잉 |
| 사고 3 (멈춘 워커 미감지) | Agent Scaler (`idle_timeout: 10m`) | 이벤트 무응답 감지, 자동 중지·재시도 |
| 사고 4 (비용 폭주 지연 파악) | Budget Guard (`task`·`day`·`domain_usd`) | turn 단위 실시간 집계, 상한 도달 시 정지 |
| 사고 5 (재시작 뒤 대화 단절) | Agent Handle + Postgres Ledger Backend | 세션 교체 후에도 동일 Handle로 연속 호출 |
| 사고 6 (Agent 고유 신호 미관측) | Agent Watch (OTLP + `deny-burst` 알람) | 성공률·비용·거부 급증 조기 탐지 |

---

**다음 케이스** : [CS-E 사흘짜리 마이그레이션 중 개입하기](cs-e-live-intervention.md)에서 Steering, Live Config, 승인 기반 Class 변경, 작업 취소와 재개를 다룹니다.
