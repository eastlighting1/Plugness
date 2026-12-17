# 6. 여러 Agent를 운영하기

> 언어: [English](../../en/ecosystem/06-run-many-agents.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/06-run-many-agents.md)

이 장에서는 요청이 계속 들어오는 상주 서비스와 여러 팀의 Agent가 서로 연락하는 환경을 다룹니다.

```text
요청 ─→ Intent Router ─→ Ledger(queued) ─→ Work Dispatcher ─→ Agent Instance
         담당 Blueprint 선택                  빈 자리에 배정          │
                                              ↑                      │
                                        Agent Scaler            Budget Guard
                                        자리 수 조정·멈춘 세션 교체   비용 상한

Agent ←── Agent Link (직접 호출) ──→ Agent
Agent ←── Agent Hub (라우팅 표로 중개, Domain 간 포함) ──→ Agent
                      Agent Watch: 지표와 알람
```

| 기능 | 하는 일 | 설정 |
|---|---|---|
| [Intent Router](#61-intent-router) | 요청 내용을 보고 담당 Blueprint를 고릅니다 | `Routes.spec.intent` |
| [Work Dispatcher](#62-work-dispatcher) | 작업을 빈 Agent 자리에 배정합니다 | `Operations.spec.dispatch` |
| [Agent Scaler](#63-agent-scaler) | 실행 중인 Agent 수를 조정하고 멈춘 세션을 교체합니다 | `Operations.spec.scale` |
| [Agent Link](#64-agent-link) | Agent가 다른 Agent를 도구처럼 직접 호출합니다 | `Blueprint.spec.links` |
| [Agent Hub](#65-agent-hub) | Agent 사이의 메시지를 라우팅 표대로 중개합니다 | `Routes.spec.hub` |
| [Budget Guard](#66-budget-guard) | 비용 상한을 집행합니다 | `.plugness/budgets/` |
| [Agent Watch](#67-agent-watch) | 지표를 모으고 이상하면 알립니다 | `.plugness/watch/` |
| [Backend](#68-backend) | 저장소·큐 등 인프라를 교체합니다 | `Project.spec.backends` |

## 6.0 상주 서비스 시작

```sh
plugness serve
plugness serve --host claude     # 모든 세션을 한 호스트로 고정
```

`serve`는 적용할 설정을 검증한 뒤 종료할 때까지 다음 일을 수행합니다.

- 대기 작업을 배정하고 호스트 세션을 시작합니다. 호스트는 작업마다 Blueprint의 Class로 정합니다([1장](01-getting-started.md#호스트-고르기)).
- 멈춘 세션과 중단된 작업을 다시 대기열에 넣고, Hub 메시지를 전달하며, 승인 시한을 처리하고 지표와 알람을 계산합니다.

컴퓨터가 잠들었다 깨어나 배정 시간(lease)이 지난 세션도 같은 방식으로 대기열에 돌아가 다시 시작됩니다.

작업은 다른 터미널이나 프로그램에서 넣습니다.

```sh
plugness task submit --text "배송비가 세 번 청구되는 버그" --done "회귀 테스트 추가" --base-commit HEAD
plugness task delegate --blueprint bugfixer --task-type bugfix --goal "배송비 중복 청구 수정" --done "회귀 테스트 추가" --base-commit HEAD
```

`task submit`은 담당을 [Intent Router](#61-intent-router)가 고르고, `task delegate`는 직접 정합니다. 두 명령 모두 작업을 넣고 바로 끝납니다. 결과는 `plugness ledger ls`와 `plugness task collect`로 확인하세요.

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

**Intent Router는 요청 내용을 보고 담당 Blueprint를 고릅니다.** 선택 근거는 세 단계이며, 앞 단계에서 정해지면 뒤 단계는 쓰지 않습니다.

`plugness task submit`으로 넣은 요청에 쓰며, `task delegate`는 담당을 직접 적으므로 거치지 않습니다.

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

| 순위 | 근거 | 설정 |
|---|---|---|
| 1 | 요청의 `task_type` 필드 | `intent.task_types` (작업 유형 → Blueprint) |
| 2 | 키워드 규칙 | `intent.keywords[]` (`any`에 있는 단어가 나오면 그 Blueprint) |
| 3 | 모델 분류 | `intent.classify` (`enabled: false`가 기본) |

### 동작

- 모델 분류의 출력은 `choices`의 Blueprint 이름과 `none`으로 제한됩니다. 목록 밖의 값, 형식 오류, 분류 실패는 선택으로 인정하지 않습니다.
- 어느 단계에서도 정해지지 않으면 `on_no_match`를 따릅니다.
  - `human_review`(기본): 사람 검토 대기열에 넣습니다. 이 요청은 **아직 Ledger 작업이 아닙니다.** 승인 대기열(`plugness approve --list`)에 나타나며, 사람이 `plugness approve apr-12 --blueprint bugfixer`로 담당을 정하면 그때 작업이 만들어집니다. `plugness deny apr-12`는 요청을 버립니다.
  - `reject`: 거절합니다.
- 선택 결과와 근거(어느 단계, 어떤 규칙)는 기록됩니다.

**실행 중 변경:** 라우팅 규칙은 자유, P3(다음 요청)입니다. 진행 중인 세션에는 영향이 없습니다.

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

| 필드 | 기본값 | 뜻 | 실행 중 변경 |
|---|---|---|---|
| `dispatch.max_concurrent` | 4 | 동시에 실행할 작업 수 | 자유, P3(다음 claim) |
| `dispatch.lease` | `10m` | 배정 한 번의 유효 시간 | 불변 |
| `dispatch.heartbeat` | `1m` | 살아 있음 신호 주기. `lease`는 heartbeat의 3배 이상(PLG-6019) | 불변 |
| `dispatch.policies[]` | `[]` | Blueprint별 배정 조건 (`blueprint`, `min_queue`) | 불변 |

### 동작

- 배정(claim)은 원자적 갱신입니다. 두 배정기가 같은 작업을 동시에 가져가지 않습니다.
- lease 시간은 claim 시점의 값으로 고정되므로 이미 가져간 작업의 lease는 설정을 바꿔도 변하지 않습니다.
- lease가 만료되면 작업은 `queued`로 돌아가고 그 시도는 `lost`로 기록됩니다.
- 예산이나 동시 실행 상한에 막히면 claim하지 않습니다(PLG-9061).
- Operations 리소스는 프로젝트에 하나만 둡니다(PLG-6022).

## 6.3 Agent Scaler

**Agent Scaler는 실행 중인 Agent 수를 대기열 길이에 맞추고, 멈춘 세션을 교체합니다.**

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `scale.k` | 1 | Agent 하나가 맡을 대기 작업 수 |
| `scale.max` | 4 | 최대 Agent 수 |
| `scale.interval` | `30s` | 평가 주기 |
| `scale.idle_timeout` | `10m` | 이 시간 동안 이벤트가 없으면 멈춘 세션으로 봅니다 |
| `scale.retries.max` | 3 | 재시도 상한 |
| `scale.retries.backoff_base` / `backoff_cap` / `jitter_permille` | `5s` / `5m` / 100 | 재시도 간격 |

### 동작

- 목표 Agent 수 = `min(max, ceil(대기열 길이 / k))`입니다. 같은 대기열이면 언제나 같은 수가 나옵니다.
- 마지막 이벤트 뒤 `idle_timeout` 동안 아무 일도 없으면 세션을 멈추고 작업을 다시 대기열에 넣습니다. 맡긴 하위 작업을 기다리는 시간, 사람의 승인을 기다리는 시간, Connector 호출이 자기 `timeout` 안에서 걸리는 시간은 세지 않습니다.
- 같은 호출만 되풀이해 무진전으로 멈춘 세션의 작업도 재시도 상한까지 대기열로 돌아갑니다.
- `handle`이 있는 Blueprint는 자리가 하나입니다. 앞 작업이 수용될 때까지 같은 Handle의 다음 작업은 기다립니다. `fixer`, `fixer-01`, `fixer-02`처럼 Handle만 다른 Blueprint를 두면 서로 대신할 수 있습니다.
- 재시도가 상한에 닿으면 작업은 `failed`가 됩니다.
- Budget Guard가 예산 소진을 알리면 새 claim을 멈춥니다.

**실행 중 변경:** 모든 파라미터가 자유, P3(다음 평가 주기)입니다.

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
# 환율 Agent (일부) — links 없음: 이 Agent는 아무도 부르지 못한다
spec:
  handle: fx-rate@payments
```

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `links.allow[].to` | `[]` | 이 Agent가 호출할 수 있는 대상 |
| `links.max_depth` | 2 | 호출 체인의 최대 깊이 |

### 동작

- `links.allow`가 있는 Agent는 `plugness_link` 도구를 받습니다. `to`에는 Blueprint 이름이나 Handle을 적습니다. 불린 Agent는 자기 도구와 경계로 별도 세션을 실행하고, Check를 통과한 답이 도구 결과로 돌아옵니다. 따로 수용하지 않으며 최대 5분 기다립니다.
- Link에는 방향이 있어 A → B를 허용해도 B → A는 허용되지 않습니다.
- 설정에서 순환(A → B → … → A)이 보이면 검증 오류(PLG-6006)가 발생합니다.
- 실행 중에는 호출 체인을 메시지에 담고, 같은 Handle이 체인에 다시 나오면 거부합니다.
- 입력과 출력은 스키마로 검증합니다.
- `max_depth`는 `Project.limits.link_depth`를 넘을 수 없습니다.
- Link 호출은 호스트 프로세스 밖에서 판정되므로 Codex에서도 P1로 통제됩니다.

**Link와 위임의 차이.**

| | Agent Link | 위임 (Dispatch Table) |
|---|---|---|
| 형태 | 도구 호출 1회, 바로 응답 | 작업 생성, Ledger 추적 |
| 결과 검사 | 스키마 | Output Check + 수용 |
| 쓰는 곳 | 짧은 질의 (환율 조회, 규정 확인) | 독립된 산출물이 나오는 일 |

**실행 중 변경:** 허용 목록과 깊이 상한은 축소만, P1입니다.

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
```

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `hub.routes[]` | `[]` | `id`, `from`, `to`(Handle), `types`, `cross_domain` |
| `routes[].types` | `assign`, `amend`, `question`, `progress` 등 | 허용할 메시지 유형 |
| `routes[].cross_domain` | `false` | Domain을 넘는 경로를 허용할지 |
| `hub.max_payload_bytes` | 64 KiB | 메시지 크기 상한 |
| `hub.queue_limit` | 1000 | 대기열 상한 |

### 동작

- 메시지 필드는 `from`, `to`, `task_id`, `type`, `payload`, `chain`으로 고정되어 있습니다.
- 라우팅 표에 없는 경로, 허용되지 않은 유형, `cross_domain: false`인 Domain 간 전송은 거부됩니다(PLG-9009).
- 스키마 검증에 실패한 메시지는 dead-letter 대기열로 갑니다. 버려지지 않고 조사할 수 있습니다.
- 대기열이 가득 차면 새 메시지를 받지 않으므로(PLG-9031) 보낸 쪽이 바로 알 수 있습니다.
- `question`을 받은 Handle에 실행 중인 세션이 없으면 새 작업으로 세션을 시작합니다. 그 Agent의 답은 물은 쪽에 `submit`으로 돌아가고, 작업은 Check를 통과하면 자동으로 끝납니다. 답을 기다리는 Agent는 turn을 쓰지 않고 기다리다가 답이 오면 이어서 일합니다. 답이 시한 안에 오지 않으면 작업은 `failed(input_timeout)`으로 끝납니다.
- 받는 Agent에게 전달된 메시지는 Input Shield(`applies_to: agent_message`)를 지납니다.
- 기본 대기열은 SQLite이며 `Project.backends.queue`로 교체할 수 있습니다.

```sh
plugness hub send --to settlement@payments --type question --payload '{"merchant":"M-2231","question":"정산 보류 사유"}'
```

사람이 보낸 메시지의 출발지는 `operator@<domain>`입니다. 이 명령을 쓰려면 라우팅 표에 `from: operator@payments, to: settlement@payments` 경로가 있어야 합니다.

Agent는 `plugness_hub_send` 도구로 보냅니다.

**실행 중 변경:** 라우팅 표는 자유, P3(다음 메시지)입니다. 메시지 스키마는 불변입니다.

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

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `limits.session_usd` / `task_usd` / `day_usd` / `domain_usd` | — | 세션·작업·UTC 일·Domain 전체 누적 상한. 월별 초기화는 없으며 금액은 문자열로 적습니다 |
| `pricing.version` | — | 단가표 버전. Run Fingerprint에 기록 |
| `pricing.models.<모델>` | — | `input_per_mtok`, `output_per_mtok`, `cache_read_per_mtok`, `cache_write_per_mtok`, `max_output_tokens` |
| `on_exhausted` | `waiting` | 소진 시 `waiting`(예산 대기) 또는 `failed` |
| `waiting_timeout` | `1h` | 예산 대기의 최대 시간 |

### 동작

- turn이 끝날 때마다 "사용량 × 단가표"로 누적 비용을 계산합니다. 사용량 기록에 실패하면 진행하지 않습니다(PLG-9051).
- 상한을 넘으면 **다음 turn을 시작하지 않습니다.** 진행 중인 turn을 중간에 끊지는 않으며 Scaler는 새 claim을 멈춥니다.
- `on_exhausted: waiting`이면 작업이 `waiting(budget_exhausted)`가 되고, 승인된 예산 변경 뒤에 재개됩니다.
- Blueprint의 Class 모델이 단가표에 없으면 검증 오류(PLG-6016)가 발생합니다.
- 위임할 때 하위 작업의 예산은 위임자의 남은 예산을 넘을 수 없습니다(PLG-9052).
- `Project.limits.budget`이 있으면 모든 Budget이 그 안에 있어야 하고 모든 Blueprint가 `budget`을 선언해야 합니다([3.7](03-boundaries.md#37-projectlimits-조직의-바닥선)).

**실행 중 변경.**

| 변경 | 등급 | 시점 |
|---|---|---|
| 상한 축소 | 축소만 | P2 |
| 상한 확대 | 승인 | P2. 명령은 승인 요청을 만들고, 승인되면 바로 적용됩니다 |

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

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `alarms[]` | `[]` | `id`, `metric`, `op`(`gt`·`gte`·`lt`·`lte`), `threshold`, `window`(`5m`), 선택적 `domain`·`blueprint` |
| `export.otlp` | 꺼짐 | OpenTelemetry 내보내기 (`endpoint`, `protocol`: `http_protobuf`·`grpc`, `interval`, `headers`) |

### 동작

- 지표 이름과 단위는 Plugness 버전에 고정되어 있습니다. 목록에 없는 지표 이름은 검증 오류(PLG-4007)입니다.
- 알람은 고정 임계값 규칙입니다. 평가 주기는 60초이므로 `window`가 그보다 짧으면 경고(PLG-6029)가 발생합니다.
- 알람 설정과 내보내기는 `plugness serve`가 시작할 때 활성화한 설정으로 동작합니다. 설정을 바꾸면 `serve`를 다시 시작하세요.
- Watch의 실패(내보내기 실패 등)는 보안 판정에 영향을 주지 않으며, 내보내기에 실패하면 표본을 버퍼에 보관합니다.
- Watch 리소스는 프로젝트에 하나만 둡니다(PLG-6022).

```sh
plugness watch --name plugness.queue.length --window 15m
```

**실행 중 변경:** 알람 임계값은 자유, P3(다음 평가)입니다. 지표 목록은 불변입니다.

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

- 어댑터는 `type: backend` Extension으로 만들고 `include`로 읽습니다([4.6](04-connect-outside.md#46-extension)).
- 어댑터를 붙이기 전에 계약 시험을 돌리세요.

```sh
plugness backend test postgres-ledger
plugness backend test vault-secrets
```

이름은 Extension 이름입니다. 이 시험은 격리된 임시 저장소에서 어댑터 계약을 확인하고 그 코드 해시를 기억합니다. 시험을 통과하지 않았거나 통과한 뒤 코드가 바뀐 어댑터는 쓰지 않으며, 세션은 시작 전에 이유와 함께 종료됩니다.

- 어댑터는 `mode: resident`, `protocol: 1`로 선언합니다. 한 프로그램이 여러 인터페이스를 맡아도 됩니다.
- 동작하는 예제가 저장소의 `examples/file-backend`에 있습니다. 모든 인터페이스를 파일로 구현한 프로그램 하나입니다.
- `ledger`, `queue`, `trail`, `live` 어댑터를 붙여도 로컬 SQLite는 계속 씁니다. 로컬 기록이 어댑터로 순서대로 복사되고, 어댑터가 거부하면 작업이 진행되지 않습니다.

**실행 중 변경:** 불변.
