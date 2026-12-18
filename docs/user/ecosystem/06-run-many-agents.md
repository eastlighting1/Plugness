# 6. 여러 Agent를 운영하기

> 언어 : [English](../../en/ecosystem/06-run-many-agents.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/06-run-many-agents.md)

이 장에서는 요청이 계속 들어오는 상주 서비스와 여러 팀의 Agent가 서로 연락하는 환경을 다룹니다.

```mermaid
flowchart LR
  Req["요청"] --> Router["Intent Router (Blueprint 선택)"]
  Router --> Ledger["Ledger (queued)"]
  Ledger --> Disp["Work Dispatcher (빈 자리 배정)"]
  Disp --> Agent["Agent Instance"]
  Scaler["Agent Scaler (자리 수 조정, 멈춘 세션 교체)"] --> Disp
  Budget["Budget Guard (비용 상한)"] --> Agent
  Agent <-->|"Agent Link (직접 호출)"| Peer1["다른 Agent"]
  Agent <-->|"Agent Hub (라우팅 표 중개, Domain 간 포함)"| Peer2["다른 팀 Agent"]
  Agent -.-> Watch["Agent Watch (지표와 알람)"]
```

상주 환경에서는 Intent Router가 요청에 맞는 Blueprint를 고르고, Work Dispatcher와 Agent Scaler가 대기 작업을 배정하며 실행 수를 조정합니다. Agent 간 협업은 Agent Link와 Agent Hub가 맡고, 비용과 관측·인프라 확장은 Budget Guard, Agent Watch, Backend가 담당합니다.

## 6.0 상주 서비스 시작

```sh
plugness serve
plugness serve --host claude     # 모든 세션을 한 호스트로 고정
```

`serve`는 적용할 설정을 검증한 뒤 종료할 때까지 대기 작업을 배정하고 호스트 세션을 시작합니다. 호스트를 지정하지 않으면 각 작업의 Blueprint Class에 적힌 모델 제공사에 따라 호스트를 자동으로 고릅니다.

동시에 멈춘 세션과 중단된 작업을 다시 대기열에 넣고, Hub 메시지를 전달하며, 승인 시한을 처리하고 지표와 알람을 계산합니다. 컴퓨터가 잠들었다 깨어나 lease가 만료된 세션도 같은 방식으로 대기열에 돌아가 다시 시작됩니다.

작업은 다른 터미널이나 프로그램에서 넣습니다.

```sh
plugness task submit --text "배송비가 세 번 청구되는 버그" --done "회귀 테스트 추가" --base-commit HEAD
plugness task delegate --blueprint bugfixer --task-type bugfix --goal "배송비 중복 청구 수정" --done "회귀 테스트 추가" --base-commit HEAD
```

`task submit`은 담당을 Intent Router가 고르고, `task delegate`는 직접 정합니다. 두 명령 모두 작업을 넣고 바로 끝나며, 결과는 `plugness ledger ls`와 `plugness task collect`로 확인하세요.

```ts
import { Plugness } from "plugness";

const plugness = await Plugness.open(".", {
  domain: "devassist",
  endpoint: process.env.PLUGNESS_ENDPOINT,   // serve가 시작할 때 출력하는 주소
  tokenPath: process.env.PLUGNESS_TOKEN,     // <프로젝트>/.plugness/state/run/operator.token
});
try {
  await plugness.tasks.delegate({
    blueprint: "bugfixer",
    task_type: "bugfix",
    task: {goal: issue.title, inputs: [issue.url],
      done_criteria: ["regression test added", "all tests pass"], base_commit: issue.headSha},
  });
} finally { await plugness.close(); }
```

## 6.1 Intent Router

**Intent Router는 요청 내용을 보고 담당 Blueprint를 고릅니다.** `plugness task submit`으로 넣은 요청에 쓰며, `task delegate`는 담당을 직접 적으므로 Router를 거치지 않습니다.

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

선택 근거는 세 단계이며, 앞 단계에서 정해지면 뒤 단계는 쓰지 않습니다.

1. **`intent.task_types`** : 요청의 `task_type` 필드와 Blueprint 대응을 먼저 확인합니다.
2. **`intent.keywords[]`** : `any`에 적은 단어가 하나라도 나오면 해당 Blueprint를 고릅니다.
3. **`intent.classify`** : 모델 분류를 수행합니다. 기본값은 `enabled: false`입니다.

```mermaid
flowchart TD
  Sub["요청 (task submit)"] --> S1{"1단계: task_type 일치?"}
  S1 -->|"일치"| Ledger["Ledger 작업 생성 (queued)"]
  S1 -->|"미일치"| S2{"2단계: keywords 규칙 일치?"}
  S2 -->|"일치"| Ledger
  S2 -->|"미일치"| S3{"3단계: classify 활성화 및 분류 성공?"}
  S3 -->|"choices 중 선택"| Ledger
  S3 -->|"none 또는 실패"| NM{"on_no_match 설정"}
  NM -->|"human_review (기본)"| Rev["승인 대기열 (approve --blueprint)"]
  Rev -->|"승인"| Ledger
  Rev -->|"거부 (deny)"| Drop["요청 폐기"]
  NM -->|"reject"| Rej["요청 거절"]
```

### 동작

모델 분류를 사용할 때 출력은 `choices`에 나열한 Blueprint 이름과 `none`으로 제한됩니다. 목록 밖의 값, 형식 오류, 분류 실패는 선택으로 인정하지 않습니다.

어느 단계에서도 담당이 정해지지 않으면 `on_no_match` 설정을 따릅니다. 기본값인 `human_review`를 쓰면 요청을 사람 검토 대기열에 넣으며, 이 요청은 아직 Ledger 작업이 아닙니다.

승인 대기열에서 사람이 담당을 지정하면 그때 작업이 만들어지고, `on_no_match: reject`면 즉시 거절됩니다.

```sh
plugness approve --list                                 # 검토 대기 요청 보기
plugness approve apr-12 --blueprint bugfixer            # 담당 지정 후 작업 생성
plugness deny apr-12                                    # 요청 폐기
```

모든 라우팅에서 선택 결과와 근거(어느 단계, 어떤 규칙)는 함께 기록됩니다.

**실행 중 변경** : 라우팅 규칙은 자유, P3(다음 요청)입니다. 진행 중인 세션에는 영향이 없습니다.

## 6.2 Work Dispatcher

**Work Dispatcher는 요청 내용을 보지 않고 대기 중인 작업을 빈 Agent 자리에 배정합니다.**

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

배정 동작은 `spec.dispatch` 아래 네 가지 필드로 제어합니다.

- `max_concurrent` (기본값 `4`) : 동시에 실행할 작업 수입니다. 실행 중 변경은 자유, P3(다음 claim)입니다.
- `lease` (기본값 `10m`)와 `heartbeat` (기본값 `1m`) : 배정 유효 시간과 살아 있음 신호 주기이며 둘 다 불변입니다. `lease`는 반드시 `heartbeat`의 3배 이상이어야 하며 어기면 `PLG-6019` 오류가 발생합니다.
- `policies[]` (기본값 `[]`) : `blueprint`와 `min_queue`를 지정해 Blueprint별 배정 조건을 둡니다. 불변입니다.

### 동작

배정(claim)은 원자적 갱신으로 이루어지므로 두 배정기가 같은 작업을 동시에 가져가지 않습니다. lease 시간은 claim 시점의 값으로 고정되므로 이미 가져간 작업의 lease는 설정을 바꿔도 변하지 않습니다.

lease가 만료되면 작업은 `queued`로 돌아가고 그 시도는 `lost`로 기록됩니다. 예산이나 동시 실행 상한에 막히면 `PLG-9061` 오류로 claim하지 않으며, `Operations` 리소스는 프로젝트에 하나만 둘 수 있고 중복 선언하면 `PLG-6022` 오류가 발생합니다.

## 6.3 Agent Scaler

**Agent Scaler는 실행 중인 Agent 수를 대기열 길이에 맞추고, 멈춘 세션을 교체합니다.**

스케일링과 재시도 기준은 `Operations`의 `spec.scale`에서 설정합니다.

- 수량과 주기
  - `k` (기본값 `1`) : Agent 하나가 맡을 대기 작업 수입니다.
  - `max` (기본값 `4`) : 최대 Agent 수입니다.
  - `interval` (기본값 `30s`) : Scaler가 상태를 평가하는 주기입니다.
  - `idle_timeout` (기본값 `10m`) : 이벤트가 없을 때 세션을 멈춘 것으로 판단하는 기준 시간입니다.
- 재시도 정책 (`retries`)
  - `max` (기본값 `3`) : 최대 재시도 횟수입니다.
  - `backoff_base` (기본값 `5s`), `backoff_cap` (기본값 `5m`), `jitter_permille` (기본값 `100`) : 재시도 간격을 조절합니다.

### 동작

목표 Agent 수는 `min(max, ceil(대기열 길이 / k))`로 계산하므로 같은 대기열이면 언제나 같은 수가 나옵니다. 마지막 이벤트 뒤 `idle_timeout` 동안 아무 일도 없으면 세션을 멈추고 작업을 다시 대기열에 넣습니다.

다만 맡긴 하위 작업이나 사람 승인, Connector 호출의 `timeout` 안에서 기다리는 시간은 유휴 시간으로 세지 않습니다.

같은 호출만 되풀이해 무진전으로 멈춘 세션의 작업도 재시도 상한까지 대기열로 돌아갑니다. `handle`이 있는 Blueprint는 자리가 하나뿐이므로 앞 작업이 수용될 때까지 같은 Handle의 다음 작업은 기다립니다.

여러 인스턴스가 서로 대신하도록 하려면 `fixer`, `fixer-01`, `fixer-02`처럼 Handle만 다른 Blueprint를 두면 됩니다.

재시도가 상한에 닿으면 작업은 `failed`가 되며, Budget Guard가 예산 소진을 알리면 Scaler는 새 claim을 멈춥니다.

**실행 중 변경** : 모든 파라미터가 자유, P3(다음 평가 주기)입니다.

## 6.4 Agent Link

**Agent Link는 Agent A가 Agent B를 도구 하나처럼 직접 호출하는 관계입니다.** 정산 Agent가 환율 Agent에게 환율을 묻는 경우처럼 위임보다 가벼운 질의에 씁니다.

```yaml
# 정산 Agent (일부)
spec:
  links:
    allow: [{to: fx-rate}]
    max_depth: 2
```

```yaml
# 환율 Agent (일부): links 없음, 이 Agent는 아무도 부르지 못한다
spec:
  handle: fx-rate@payments
```

설정 필드는 두 가지입니다. `links.allow[].to`(기본값 `[]`)에 이 Agent가 호출할 수 있는 대상을 Blueprint 이름이나 Handle로 적고, `links.max_depth`(기본값 `2`)로 호출 체인의 최대 깊이를 제한합니다.

### 동작

`links.allow`가 있는 Agent는 `plugness_link` 도구를 받습니다. 호출된 Agent는 자기 도구와 경계로 별도 세션을 실행하고, Check를 통과한 답이 도구 결과로 돌아옵니다.

별도의 수용 절차는 없으며 최대 5분 동안 기다리고 입력과 출력을 모두 스키마로 검증합니다.

Link에는 방향이 있어 A → B를 허용해도 B → A는 허용되지 않습니다. 설정에서 순환(A → B → … → A)이 보이면 `PLG-6006` 오류가 발생하며, 실행 중에도 호출 체인을 메시지에 담아 같은 Handle이 체인에 다시 나오면 거부합니다.

`max_depth`는 `Project.limits.link_depth`를 넘을 수 없으며, Link 호출은 호스트 프로세스 밖에서 판정되므로 Codex에서도 P1로 통제됩니다.

Agent Link와 위임은 쓰임새가 다릅니다. Agent Link는 도구 호출 1회로 바로 응답을 받고 스키마로 결과를 검사하므로 환율 조회나 규정 확인 같은 짧은 질의에 알맞습니다.

반면 위임은 별도 작업을 생성해 Ledger로 추적하고 Output Check와 수용 절차를 거치므로 독립된 산출물이 나오는 일에 씁니다.

**실행 중 변경** : 허용 목록과 깊이 상한은 축소만, P1입니다.

## 6.5 Agent Hub

**Agent Hub는 Agent 사이, Domain 사이의 메시지를 정책과 기록에 따라 중개합니다.** 라우팅 표에 있는 경로로만 전달하며 모델을 쓰지 않습니다.

```yaml
# .plugness/routes/cross-team.yaml
apiVersion: plugness/v1alpha1
kind: Routes
metadata: {name: cross-team}
spec:
  hub:
    max_payload_bytes: 16384
    queue_limit: 500
    routes:
      - {id: support-asks-settlement, from: support-bot@support, to: settlement@payments,
         types: [question], cross_domain: true}
      - {id: settlement-answers, from: settlement@payments, to: support-bot@support,
         types: [submit], cross_domain: true}
      - {id: operator-asks-settlement, from: operator@payments, to: settlement@payments,
         types: [question]}
```

Hub 스펙은 라우팅 표와 용량 제한으로 구성됩니다.

- `hub.routes[]` (기본값 `[]`) : 각 항목에 `id`, 출발·도착 Handle(`from`, `to`), 허용 메시지 유형 `types`(`assign`, `amend`, `question`, `progress` 등), Domain 간 전송 허용 여부 `cross_domain`(기본값 `false`)을 적습니다.
- `hub.max_payload_bytes` (기본값 64 KiB)와 `hub.queue_limit` (기본값 `1000`) : 메시지 크기 상한과 대기열 상한을 제한합니다.

### 동작

메시지 필드는 `from`, `to`, `task_id`, `type`, `payload`, `chain`으로 고정되어 있습니다.

라우팅 표에 없는 경로나 허용되지 않은 유형은 `no_route`로, 허용하지 않은 Domain 간 전송은 `domain_mismatch`로 거부됩니다.

거부됐거나 스키마 검증에 실패한 메시지는 dead-letter 대기열로 이동해 나중에 조사할 수 있으며, 대기열이 가득 차면 `PLG-9031` 오류로 새 메시지를 거절합니다.

`question`을 받은 Handle에 실행 중인 세션이 없으면 새 작업으로 세션을 시작합니다. 그 Agent의 답은 물은 쪽에 `submit`으로 돌아가고, 작업은 Check를 통과하면 자동으로 끝납니다.

답을 기다리는 Agent는 turn을 쓰지 않고 기다리다가 답이 오면 이어서 일하며, 시한 안에 답이 오지 않으면 `failed(input_timeout)`으로 끝납니다.

전달된 메시지는 Input Shield(`applies_to: agent_message`)를 지나며, 기본 대기열인 SQLite는 `Project.backends.queue`로 교체할 수 있습니다.

```sh
plugness --domain payments hub send --to settlement@payments --type question --payload '{"merchant":"M-2231","question":"정산 보류 사유"}'
```

사람이 보낸 메시지의 출발지는 `operator@<domain>`이므로, 이 명령을 쓰려면 위 예의 `operator-asks-settlement`처럼 라우팅 표에 경로가 있어야 합니다. 라우팅 표를 고친 뒤에는 `plugness serve`를 다시 시작하거나 `plugness apply`를 실행하세요. 그 전에는 앞서 활성화된 표로 판정합니다. Agent는 `plugness_hub_send` 도구로 메시지를 보냅니다.

**실행 중 변경** : 라우팅 표는 자유, P3(다음 메시지)입니다. 메시지 스키마는 불변입니다.

## 6.6 Budget Guard

**Budget Guard는 비용 상한을 집행합니다.** 적용 단위는 세션, 작업, Domain, 일입니다.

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
# Blueprint (일부)
spec:
  budget: devassist-budget
```

Budget 스펙은 세 부분으로 설정합니다.

- **비용 상한 (`limits`)** : `session_usd`, `task_usd`, `day_usd`, `domain_usd`로 각각 세션, 작업, UTC 일, Domain 누적 상한을 문자열로 적습니다. 월별 초기화는 없습니다.
- **단가표 (`pricing`)** : Run Fingerprint에 기록되는 `version`과 모델별 단가 `models.<모델>`(`input_per_mtok`, `output_per_mtok`, `cache_read_per_mtok`, `cache_write_per_mtok`, `max_output_tokens`)을 지정합니다.
- **소진 시 동작** : `on_exhausted`(기본값 `waiting`, 또는 `failed`)와 예산 대기 최대 시간 `waiting_timeout`(기본값 `1h`)을 정합니다.

### 동작

turn이 끝날 때마다 "사용량 × 단가표"로 누적 비용을 계산하며, 사용량 기록에 실패하면 `PLG-9051` 오류로 진행하지 않습니다. 상한을 넘으면 진행 중인 turn을 중간에 끊지는 않지만 **다음 turn을 시작하지 않으며**, Scaler는 새 claim을 멈춥니다.

`on_exhausted: waiting`이면 작업이 `waiting(budget_exhausted)` 상태가 되고, 승인된 예산 변경 뒤에 재개됩니다.

Blueprint의 Class 모델이 단가표에 없으면 `PLG-6016` 오류가 발생합니다. 위임할 때 하위 작업의 예산은 위임자의 남은 예산을 넘을 수 없으며 넘으면 `PLG-9052` 오류가 발생합니다.

`Project.limits.budget`이 있으면 모든 Budget이 그 안에 있어야 하고 모든 Blueprint가 `budget`을 선언해야 합니다.

**실행 중 변경** : 상한 축소는 축소만 등급으로 P2에 반영되고, 상한 확대는 승인 등급으로 P2에 반영됩니다.

```sh
plugness live set "Budget/devassist-budget:spec.limits.day_usd" '"300"' --scope domain --id devassist
plugness approve apr-77     # 승인하면 값이 적용되고 기다리던 작업이 이어집니다
```

## 6.7 Agent Watch

**Agent Watch는 상태를 수치로 모으고, 이상이 생기면 알람을 보냅니다.**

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

- **알람 규칙 (`alarms[]`, 기본값 `[]`)** : `id`, `metric`, 비교 연산자 `op`(`gt`, `gte`, `lt`, `lte`), `threshold`, 집계 창 `window`(기본값 `5m`), 선택적 `domain`·`blueprint`를 정의합니다.
- **외부 내보내기 (`export.otlp`, 기본값 꺼짐)** : 활성화 시 `endpoint`, `protocol`(`http_protobuf` 또는 `grpc`), `interval`, `headers`를 설정합니다.

### 동작

지표 이름과 단위는 Plugness 버전에 고정되어 있으므로 목록에 없는 지표 이름은 `PLG-4007` 오류가 됩니다. 알람은 60초 주기로 평가하므로 `window`가 그보다 짧으면 `PLG-6029` 경고가 발생합니다.

알람 설정과 내보내기는 `plugness serve` 시작 시 활성화한 설정으로 동작하므로 설정을 바꾸면 `serve`를 다시 시작하세요. Watch의 내보내기 실패는 보안 판정에 영향을 주지 않으며 표본을 버퍼에 보관합니다.

`Watch` 리소스는 프로젝트에 하나만 둘 수 있으며 중복 선언하면 `PLG-6022` 오류가 발생합니다.

```sh
plugness watch --name plugness.queue.length --window 15m
```

**실행 중 변경** : 알람 임계값은 자유, P3(다음 평가)입니다. 지표 목록은 불변입니다.

## 6.8 Backend

**Backend는 Plugness가 외부 인프라를 쓸 때 거치는 교체 가능한 어댑터입니다.** 기본 구현은 모두 로컬(파일, SQLite)이며, 팀 규모가 커지면 프로젝트가 어댑터를 붙입니다.

```yaml
# plugness.yaml (일부)
spec:
  include: [.plugness/extensions/postgres-ledger.yaml, .plugness/extensions/postgres-queue.yaml]
  backends:
    ledger: {extension: postgres-ledger, options: {dsn_secret: secret://ledger_pg}}
    queue:  {extension: postgres-queue,  options: {dsn_secret: secret://ledger_pg}}
```

| Backend | 기본 | 쓰는 기능 |
|---|---|---|
| `ledger` | SQLite | Task Ledger, Handle 대응 |
| `queue` | SQLite | Agent Hub |
| `trail` | 로컬 파일 | Action Trail (WORM 저장소 등으로 교체) |
| `live` | 파일 | Live Config |
| `artifact` | 로컬 디렉터리 | Artifact Store |
| `cache` | 로컬 | Result Cache |
| `index` | 로컬 키워드 | Knowledge Index (`vector`·`hybrid` 검색에 필요) |
| `secret` | 환경 변수·파일 | Credential Broker |
| `scanner` | 없음 | Output Shield 외부 스캐너 |
| `classifier` | 없음 | Input Shield 분류기 |
| `metrics` | 로컬 | Agent Watch |
| `notifier` | `serve`의 표준 출력 | 승인 요청·알람 알림 |

어댑터는 `type: backend` Extension으로 만들고 `include`로 읽습니다. 어댑터를 붙이기 전에 계약 시험을 먼저 돌리세요.

```sh
plugness backend test postgres-ledger --interface LedgerStore
plugness backend test vault-secrets --interface SecretStore
```

`--interface`는 시험할 계약의 이름이며, 어댑터를 아직 `backends`에 붙이지 않았다면 반드시 적어야 합니다. 쓸 수 있는 이름은 `LedgerStore`, `QueueStore`, `TrailStore`, `LiveStore`, `ArtifactStore`, `CacheStore`, `IndexStore`, `SecretStore`, `MetricsSink`, `Notifier`입니다.

명령에 넘기는 이름은 Extension 이름입니다. 이 시험은 격리된 임시 저장소에서 어댑터 계약을 확인하고 그 코드 해시를 기억합니다. 시험을 통과하지 않았거나 통과한 뒤 코드가 바뀐 어댑터는 쓰지 않으며, 세션은 시작 전에 이유와 함께 종료됩니다.

어댑터는 `mode: resident`, `protocol: 1`로 선언하며 한 프로그램이 여러 인터페이스를 맡아도 됩니다. 저장소의 `examples/file-backend`에 모든 인터페이스를 파일로 구현한 예제가 있습니다.

참고로 `ledger`, `queue`, `trail`, `live` 어댑터를 붙여도 로컬 SQLite는 계속 쓰며, 로컬 기록이 어댑터로 순서대로 복사되고 어댑터가 거부하면 작업이 진행되지 않습니다.

**실행 중 변경** : 불변.

---

**이전 장** : [5장. 일을 맡기고 결과 받기](05-delegate-and-collect.md) | **다음 장** : [7장. 실행 중 개입하기](07-intervene-live.md)에서 Live Config, 변경 등급, 반영 시점, Agent Control, Human Attach를 다룹니다.
