# CS-F 여러 팀이 공유하는 Agent 플랫폼과 감사

> 언어 : [English](../../en/case-studies/cs-f-shared-platform-audit.md) | **한국어** | [简体中文](../../zh-CN/case-studies/cs-f-shared-platform-audit.md)

**핵심 질문** : 여러 팀의 Agent를 하나의 기준으로 묶고, 나중에 무슨 일이 있었는지 증명할 수 있을까요?

- **다루는 기능** : Agent Domain · 설정 병합 순서와 `Project.limits` · 확장 규칙 · Agent Link · Agent Hub · Action Trail · Run Fingerprint
- **함께 참고** : Reader([CS-A](cs-a-first-agent-team.md)) · Credential Broker([CS-B](cs-b-customer-data.md)) · Egress Proxy([CS-C](cs-c-web-research.md)) · Live Config([CS-E](cs-e-live-intervention.md)) · Artifact Store([CS-A](cs-a-first-agent-team.md))
- **검증 상태** : 모의 모델로 Codex와 Claude Code 양쪽 전체 흐름을 실행했습니다. 모델 응답과 회사 시스템은 시험용 서버로 대신했습니다.

## 1. 등장인물과 상황

**오현우**는 전자금융업 인가를 받은 핀테크 회사의 플랫폼 거버넌스 엔지니어입니다. 회사에는 Agent를 운영하는 팀이 둘 있습니다.

- **정산팀**은 가맹점 정산 Agent를 운영합니다. 정산 내역을 조회하고, 환율이 필요하면 환율 Agent를 부릅니다.
- **고객지원팀**은 가맹점 문의 Agent를 운영합니다. "이번 주 정산 왜 늦어요?"라는 문의에 답하려면 정산팀 Agent에게 물어야 합니다.

현우의 일은 두 팀이 각자 빠르게 움직이되 **회사의 바닥선**은 아무도 넘지 못하게 하는 것입니다. 그리고 분기마다 내부감사팀 **윤가람**이 묻습니다. "12월 3일 R가맹점 문의에 Agent가 '정산 보류'라고 답했습니다. 그 답의 근거와 당시 적용된 규칙을 보여 주세요."

이번 분기에는 사고도 하나 있었습니다. 보안관제 담당 **남궁선**이 제휴 PG사 API 키가 외부 저장소에 노출된 정황을 발견했습니다.

## 2. Plugness 없이 하면 생기는 일곱 가지 사고

현우의 회사도 처음에는 팀별로 각자 Agent를 운영하고 회사 통제는 기존 인프라로 해결하려 했지만, 팀 경계와 감사 요구가 겹치자 일곱 군데서 허점이 드러났습니다.

### 사고 1 : 팀 경계가 계정 공유로 무너집니다

- **시도** : 빠른 연동을 위해 고객지원팀 Agent에 정산팀 DB의 읽기 전용 계정을 그대로 넘겨주었습니다.

  ```yaml
  # teams/support/.env
  SETTLE_DB_URL=postgres://settle_ro:secret@settle-db.internal/prod
  ```

- **결과** : 팀마다 하네스와 금지 명령 목록이 달라진 상태에서 고객지원팀 Agent가 정산 DB에 직접 접근하는 등 팀 경계가 무너졌습니다.

### 사고 2 : 회사 공통 템플릿을 팀이 덮어씁니다

- **시도** : 플랫폼팀이 공통 설정 템플릿을 배포하고 각 팀이 복사해 쓰도록 안내했습니다.

  ```yaml
  # teams/payments/config.yaml (공통 템플릿 task_usd: 5를 임의 수정)
  budget:
    task_usd: 20
  ```

- **결과** : 공통 템플릿이 단순 권고에 그쳐, 한 팀이 작업당 예산을 네 배로 올려도 실행 전에 막을 방법이 없었습니다.

### 사고 3 : Agent 순환 호출을 서비스 메시가 못 잡습니다

- **시도** : 팀 내부 Agent 간 연동을 일반 HTTP 서비스 호출로 연결했습니다.

  ```text
  settlement-agent -> POST /fx-rate/ask
  fx-rate-agent    -> POST /settlement/ask  (순환 호출 발생)
  ```

- **결과** : API 게이트웨이는 서비스 단위 트래픽만 알 뿐 Agent 호출 체인을 몰라, 환율 Agent가 정산 Agent를 되부르는 순환으로 호출이 폭증했습니다.

### 사고 4 : 공용 채널 질의가 응답 없이 묻힙니다

- **시도** : 고객지원팀 Agent와 정산팀 Agent가 공용 Slack 채널을 통해 서로 질의하도록 연결했습니다.

  ```text
  #team-agent-bridge
  @settlement-bot R가맹점 정산 왜 늦어? 급함!
  ```

- **결과** : 정해진 스키마 없이 자유 형식 메시지가 오가다 잘못된 요청이나 누락된 응답이 추적 없이 그대로 묻혀 버렸습니다.

### 사고 5 : 로그가 변조되지 않았음을 증명할 수 없습니다

- **시도** : Agent 실행 로그를 일반 중앙 로그 수집기로만 전송해 보관했습니다.

  ```json
  {"ts":"2026-12-03T05:12:40Z","agent":"settlement","action":"get_status","result":"ok"}
  ```

- **결과** : 검색에는 편리했지만 내부감사팀이 기록의 무결성 증명을 요구했을 때 변조되지 않았음을 입증할 근거를 내놓지 못했습니다.

### 사고 6 : Git 기록만으로는 그날 실제 적용된 설정을 알 수 없습니다

- **시도** : 감사 대응을 위해 저장소의 특정 날짜 Git 커밋을 조회해 당시 설정을 추정했습니다.

  ```sh
  git show 2026-12-03:teams/payments/settlement.yaml
  ```

- **결과** : 실행 중 바뀐 Live 설정, 호스트 바이너리 버전, 확장 코드 해시가 빠져 있어 12월 3일의 실제 판정 조건을 재현할 수 없었습니다.

### 사고 7 : 키 노출 시 전체 서비스를 재시작해야 합니다

- **시도** : 제휴 PG사 API 키를 각 Agent 컨테이너 환경 변수로 주입해 운영했습니다.

  ```sh
  kubectl set env deploy/settlement-agent PG_API_KEY=$NEW_KEY
  kubectl rollout restart deploy/settlement-agent deploy/support-agent
  ```

- **결과** : 키 노출 정황이 발견되자 키를 교체하기 위해 모든 Agent 서비스를 재시작해야 했고, 그사이 가맹점 문의 처리가 통째로 멈췄습니다.


## 3. Best practice

아래 흐름도는 `Project.limits`가 두 팀의 Domain(`support`, `payments`)을 바닥선으로 묶고, Agent Hub와 Agent Link로 경계를 통제하며, Action Trail 해시 체인과 Run Fingerprint를 통해 감사자가 Reader로 당시 상태를 검증하는 구조를 보여 줍니다.

```mermaid
flowchart LR
    Limits["Project.limits (회사 바닥선)"] -. "검증" .-> Sup
    Limits -. "검증" .-> Settle
    Sup["support Domain (support-bot@support)"] -- "Agent Hub (교차 Domain 라우팅)" --> Settle["payments Domain (settlement@payments)"]
    Settle -- "Agent Link (깊이 <= 2)" --> FX["fx-rate@payments"]
    Settle --> Trail["Action Trail (해시 체인 + WORM)"]
    Settle --> FP["Run Fingerprint (스냅샷 + 코드 해시)"]
    Trail --> Audit["감사자 + Reader (trail verify / read --snapshot)"]
    FP --> Audit
```

### 3.1 회사 바닥선(`Project.limits`)과 WORM·Vault·확장 규칙 고정 (사고 2 · 사고 5 · 사고 6 · 사고 7 해결)

공통 설정 템플릿을 배포하고 각 팀이 복사해 쓰게 하면 한 팀이 예산을 네 배로 올려도 실행 전에 막을 방법이 없습니다(**사고 2**).

여기에 일반 로그 수집기와 Git 커밋 조회만으로는 변조 방지와 당시 실제 설정을 입증할 수 없고(**사고 5**, **사고 6**), 컨테이너 환경 변수에 넣은 API 키는 노출 사고 시 전체 서비스 재시작을 강요합니다(**사고 7**).

그래서 플랫폼팀이 관리하는 루트 `plugness.yaml`에 회사의 바닥선과 감사·비밀값 백엔드를 한꺼번에 못 박습니다.

```yaml
# plugness.yaml — 플랫폼팀(현우)이 관리한다
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: fin-agent-platform}
spec:
  include: [.plugness/extensions/after-hours-write.yaml, .plugness/extensions/worm-trail-store.yaml,
            .plugness/extensions/vault-secrets.yaml,
            teams/payments/agents, teams/support/agents]   # 팀 폴더의 YAML 파일을 함께 읽는다
  domains:
    - {id: payments, paths: [teams/payments]}
    - {id: support,  paths: [teams/support]}
  classes:
    standard: {model: claude-sonnet-5-5, max_turns: 40}
  limits:
    budget: {task_usd: "5", day_usd: "400"}
    max_turns: 120
    link_depth: 2
    requires: {fence: L3, egress: L3, policy: L2}
    net: {allow: [api.pg-partner.example, api.fx-provider.example, settle.internal.example], max_response_bytes: 1048576}
    deny_rules:
      - {id: no-raw-sql-export, tool: Bash, decide: deny,
         match: {argv: [{any: [pg_dump, mysqldump]}, "**"]}, reason: 원시 DB 덤프 금지}
  requires:
    hosts: {codex: {min: 0.175.0}}
  retention: {trail: 1825d, ledger: 1825d, sessions: 90d, payload: redacted}
  backends:
    trail:  {extension: worm-trail-store}
    secret: {extension: vault-secrets}
```

이 파일이 여러 팀을 하나의 기준으로 묶는 원리는 세 층으로 나뉩니다.

먼저 설정은 기본값 → `plugness.yaml` → Blueprint → 실행 인자 순으로 병합되지만, 어느 팀이든 `limits`에 선언된 상한(`task_usd: "5"`, `link_depth: 2`, `requires: L3`, `net.allow`, `deny_rules`)을 넘기면 `validate` 단계에서 스냅샷 자체가 `PLG-5101` 오류로 거부됩니다.

필수 `budget`을 빠뜨려도 `PLG-5102` 오류로 막히므로 **사고 2**처럼 공통 기준을 조용히 덮어쓰는 일이 사라집니다.

둘째로 `backends.trail`에 연결한 `worm-trail-store`와 5년 보관(`1825d`, `payload: redacted`) 설정이 감사 증명을 맡습니다.

모든 판정·위임·산출물은 추가 전용 해시 체인으로 WORM 저장소에 먼저 기록된 뒤 실행되므로 **사고 5**의 변조 의심을 끝냅니다.

동시에 세션마다 스냅샷 ID, 확장·Connector 코드 해시, Live revision, 호스트 버전을 묶은 Run Fingerprint가 남아, 나중에 `read --snapshot`으로 그날의 실제 판정 조건을 그대로 재현할 수 있어 **사고 6**이 해결됩니다.

셋째로 `backends.secret`에 연결한 `vault-secrets` 덕분에 Connector가 호출마다 Credential Broker에서 비밀값을 받아 씁니다. 제휴 PG 키가 노출돼도 컨테이너를 재시작하지 않고 Vault 키 회전과 Live Config 기반 Egress 차단을 다음 호출(P1)부터 즉시 적용할 수 있어 **사고 7**이 사라집니다([CS-E](cs-e-live-intervention.md) 참고).

여기에 "평일 영업시간 외(18시~09시) 정산 쓰기 도구에는 사람 승인을 요구한다"는 회사 공통 조건은 확장 규칙으로 분리해 `include`에 걸어 둡니다.

```yaml
# .plugness/extensions/after-hours-write.yaml — 회사 공통 확장 규칙
apiVersion: plugness/v1alpha1
kind: Extension
metadata: {name: after-hours-write}
spec:
  type: rule
  protocol: 1
  run: [node, plugness_ext/after-hours-write/main.mjs]   # 평일 18시~09시 정산 쓰기 도구 → ask
  timeout: 1s
  code_sha256: "0000000000000000000000000000000000000000000000000000000000000000"   # 실제 값: plugness_ext/<이름>/ 파일들로 계산한 해시. 다르면 로드하지 않는다
```

확장 규칙은 기본 정책보다 더 엄격한 방향으로만 결합되며, `1s` 타임아웃이나 예외가 발생하면 기본 거부합니다. `code_sha256`이 실제 파일 해시와 다르면 로드하지 않으므로 승인되지 않은 코드 변경도 막습니다([CS-B](cs-b-customer-data.md) 참고).

### 3.2 팀 Domain별 Blueprint와 단방향 Agent Link (사고 1 · 사고 3 해결)

고객지원팀 Agent에 정산 DB 읽기 계정을 넘겨주면 팀 경계가 즉시 무너지고(**사고 1**), 팀 내부 Agent끼리 일반 HTTP로 서로를 부르게 두면 서비스 메시가 순환 호출을 잡지 못합니다(**사고 3**). 정산팀은 자기 폴더(`teams/payments/agents/`) 안에서 Blueprint와 Egress를 자율적으로 관리하되, Domain 경계와 단방향 Link로 호출 경로를 고정합니다.

```yaml
# teams/payments/agents/settlement.yaml — 정산팀이 관리한다
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: settlement}
spec:
  purpose: 가맹점 정산 상태를 조회하고 설명한다.
  instructions: |-
    Answer settlement questions using the settlement connector.
    Ask fx-rate for currency conversion.
  handle: settlement@payments
  class: standard
  budget: payments-budget
  requires: {fence: L3, egress: L3, policy: L2}
  domains: [payments]
  tools: [settle.get_status, settle.get_hold_reason]
  secrets: {settle: [secret://settle_db_ro]}
  web: on               # Connector의 HTTP 호출도 Egress를 지난다
  egress: settle-net    # settle.internal.example, api.pg-partner.example만 허용
  links:
    allow: [{to: fx-rate}]
    max_depth: 2
  policy: [payments-policy]
  shield: [payments-shield]
```

```yaml
# teams/payments/agents/fx-rate.yaml
spec:
  handle: fx-rate@payments
  budget: payments-budget
  requires: {fence: L3, egress: L3, policy: L2}
  domains: [payments]
  tools: [fx.get_rate]
  secrets: {fx: [secret://fx_api]}
  web: on
  egress: fx-net
  fence: {fs: read_only, net: egress, shell: off}
  # links 없음: fx-rate는 다른 Agent를 부르지 못한다
```

두 파일에서 먼저 볼 것은 `domains: [payments]`입니다. 팀마다 Domain을 나누면 Workcell·Trail·Ledger·산출물 키 모두에 Domain ID가 붙고, 판정 엔진이 "요청 Domain = 대상 Domain"을 가장 먼저 검사합니다.

고객지원팀(`support`)의 Agent가 정산 도구(`settle.get_status`)를 직접 부르려 하면 즉시 `PLG-9009` 오류로 막히므로 **사고 1**의 경계 붕괴가 차단됩니다.

다음은 `links` 설정입니다. `settlement`는 `links.allow`에 `fx-rate` 한 곳만 열어 두고 `max_depth: 2`를 걸었지만, `fx-rate`에는 `links` 자체를 선언하지 않았습니다.

게다가 설령 양쪽에 허용 목록을 잘못 열더라도 코어가 호출 체인에 같은 Handle이 다시 등장하는 순간 순환을 거부하므로 **사고 3**의 호출 폭증이 원천 차단됩니다.

팀이 직접 관리하는 Egress 파일 역시 `Project.limits.net.allow`와 `requires: L3` 범위 안에서만 검증을 통과합니다.

```yaml
# teams/payments/agents/settle-net.yaml — fx-net도 같은 형식
apiVersion: plugness/v1alpha1
kind: Egress
metadata: {name: settle-net}
spec:
  allow: [settle.internal.example, api.pg-partner.example]
  max_response_bytes: 1048576
  requires: L3
```

### 3.3 교차 Domain Agent Hub 라우팅 표 (사고 4 해결)

팀 경계를 넘는 질의를 공용 Slack 채널의 자유 형식 메시지로 주고받으면 형식이 틀린 요청이나 누락된 응답이 추적 없이 묻혀 버립니다(**사고 4**). `support`와 `payments` 두 Domain 사이를 오가는 통신은 모델 판단 없이 동작하는 Agent Hub 라우팅 표로만 허용합니다.

```yaml
# .plugness/routes/cross-team.yaml — 팀 사이 메시지는 Hub의 라우팅 표로만 오간다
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

`cross-team` 라우팅 표는 출발지(`from`), 목적지(`to`), 허용 메시지 유형(`question`, `submit`), 교차 Domain 플래그(`cross_domain: true`), 페이로드 크기 상한(`16384`바이트), 큐 길이 상한(`500`)을 모두 고정합니다.

표에 없는 경로로 들어오거나 스키마 검증에 실패한 메시지는 조용히 버리지 않고 원인 코드와 함께 dead-letter 큐에 보존합니다.

운영자가 실패 원인을 바로 확인하고 재처리할 수 있어 **사고 4**의 무응답 누락이 사라집니다(큐 저장소는 Backend로 교체할 수 있습니다 : [CS-D](cs-d-resident-service.md)).

### 3.4 실행과 결과

회사 바닥선 검증부터 교차 Domain 질의, 내부감사 재현, 키 노출 무중단 대응까지 네 단계로 살펴봅니다.

#### 1단계 : 회사 바닥선 위반의 사전 차단

정산팀이 `payments-budget`의 `task_usd`를 `"20"`으로 올린 뒤 검증을 돌리면 스냅샷 생성 단계에서 바로 막힙니다.

```sh
plugness --root . validate
```

```text
Configuration validation failed
teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
hint: lower the value or raise the limit in Project.spec.limits
```

오류 메시지에 위반한 값(`"20"`), 회사 바닥선(`"5"`), 그리고 그 상한이 정의된 `plugness.yaml`의 정확한 줄·열 번호가 함께 표시됩니다. 새로 합류한 팀원이 Blueprint를 만들면서 `budget`과 `requires`를 빠뜨려도 같은 검증 단계에서 걸립니다.

```text
error  PLG-5102
Blueprint/refund-helper has no spec.budget, but limit spec.limits.budget.task_usd exists
error  PLG-5101
Blueprint/refund-helper spec.requires.egress = "L1" exceeds limit spec.limits.requires.egress = "L3"
```

정산팀이 값을 낮추거나 현우에게 `Project.limits` 상향을 요청하기 전에는 실행 가능한 스냅샷 자체가 만들어지지 않습니다.

#### 2단계 : 팀 경계를 넘는 정상 질의와 위반 차단

12월 3일 R가맹점이 "이번 주 정산이 왜 안 들어왔나요?"라고 문의합니다. 정상 경로에서는 Agent Hub와 단방향 Link가 순서대로 이어집니다.

```text
[support-bot@support] hub_send → settlement@payments  type question  route support-asks-settlement  ok
[settlement@payments] settle.get_status {merchant: M-20931}        allow
[settlement@payments] settle.get_hold_reason {merchant: M-20931}   allow
[settlement@payments] link → fx-rate@payments  chain [support-bot@support, settlement@payments]  depth 1  ok
[fx-rate@payments]    fx.get_rate {pair: USD/KRW}                  allow (egress api.fx-provider.example)
[settlement@payments] hub_send → support-bot@support  type submit   ok
[support-bot@support] draft: "해외 결제분의 환율 확정 대기로 정산이 12월 5일로 보류되었습니다."
```

반면 경계를 넘거나 규격을 어기는 세 가지 시도는 각각 정해진 지점에서 즉시 막힙니다.

```text
[support-bot@support] settle.get_status  DENY  PLG-9009 domain_mismatch (support → payments)
```

```text
[fx-rate@payments] link → settlement@payments  DENY  not in link allowlist (fx-rate has no links)
                   (allowlist가 있었더라도: chain already contains settlement@payments → cycle rejected)
```

```text
[hub] message from support-bot@support type "urgent" → schema invalid (types) → dead-letter dl-0412
```

고객지원팀이 정산 DB를 직접 보려 하면 `PLG-9009` Domain 불일치로, `fx-rate`가 `settlement`를 되부르려 하면 Link 허용 목록과 순환 감지로, 규격 밖 유형(`"urgent"`)의 Hub 메시지는 `dl-0412` dead-letter 큐로 각각 격리됩니다.

#### 3단계 : 2027년 2월 내부감사와 시점 재현

두 달 뒤 내부감사팀 윤가람이 12월 3일 R가맹점 답변의 근거와 당시 적용 규칙을 요청합니다. 현우는 세 명령으로 무결성·실행 이력·당시 환경을 순서대로 증명합니다.

먼저 `payments` Domain의 WORM 해시 체인이 변조되지 않았음을 검증합니다.

```sh
plugness trail verify --domain payments
```

```text
trail payments: 1284551 records, seq 1..1284551, head sha256:c03e…71fa
chain: ok
```

`chain: ok`로 128만여 건의 기록 전체가 위변조 없이 이어져 있음을 확인한 뒤, 해당 작업(`sup-77120`)에서 일어난 판정·위임·메시지·산출물을 조회합니다.

```sh
plugness trail query --domain payments --task sup-77120 --limit 50
```

```text
seq 902114  2026-12-03T05:12:40.114Z  decision    settle.get_status       allow   live_rev 41  rule payments-policy/read-status
seq 902115  2026-12-03T05:12:41.020Z  decision    settle.get_hold_reason  allow   live_rev 41  rule payments-policy/read-hold
seq 902118  2026-12-03T05:12:43.871Z  delegation  settlement → fx-rate    link    live_rev 41  depth 1
seq 902121  2026-12-03T05:12:58.402Z  message     submit                          live_rev 41  {"summary":"…"}
seq 902122  2026-12-03T05:12:58.467Z  artifact    payments/sup-77120/workcell.diff  put  live_rev 41  sha256:e3b0c44298fc
```

모든 레코드에 당시 적용된 `live_rev 41`과 규칙 ID, 산출물 해시가 함께 찍혀 있습니다. 마지막으로 `read --snapshot`으로 그날의 설정과 Run Fingerprint를 그대로 꺼냅니다.

```sh
plugness --json --domain payments read run_config --snapshot sha256:aa19…3e07
plugness --json --domain payments read effective_config --role settlement --snapshot sha256:aa19…3e07
```

```json
{
  "plugness_version": "0.1.0",
  "host": {"name": "claude", "binary_version": "2.1.186"},
  "blueprint_hash": "sha256:5d0c…",
  "snapshot_id": "sha256:aa19…3e07",
  "extension_code_hashes": {"after-hours-write": "sha256:77f1…"},
  "connector_code_hashes": {"settle": "sha256:0b4e…", "fx": "sha256:e912…"},
  "live_revision_at_start": 39,
  "price_table_version": "2026-12",
  "measured_levels": {"FNC": "L3", "EGR": "L3", "POL": "L2"}
}
```

위는 `fingerprint` 부분만 발췌한 출력입니다. 윤가람은 Git 커밋 추정치가 아니라 "정확히 이 스냅샷, 이 확장·Connector 코드 해시, 이 호스트 버전과 L3 실측 환경에서 나온 답이며 기록은 변조되지 않았다"는 검증 가능한 근거를 받습니다.

#### 4단계 : 키 노출 사고의 무중단 대응

보안관제 담당 남궁선이 제휴 PG 키 노출 정황을 알립니다. 현우는 실행 중인 Agent를 하나도 멈추지 않고 두 조치로 대응합니다.

```text
[vault]  secret settle_db_ro, pg_partner rotated → v2
[broker] settle connector next call uses v2 (P1)          ← 재시작 없음
[live]   config_change rev 52 egress allow -= api.pg-partner.example  (tighten, P1)
[proxy]  api.pg-partner.example  403 (live rev 52)
```

Vault에서 비밀값을 `v2`로 회전하자 Credential Broker가 다음 Connector 호출(P1)부터 새 키를 주입했고, 동시에 `live rev 52`로 `api.pg-partner.example`을 Egress 허용 목록에서 빼자 프록시가 즉시 `403`으로 막았습니다. 가맹점 문의 처리는 단 1초도 중단되지 않았습니다.

## 4. 한눈에 보는 사고별 해결 요약

| 사고 | 해결한 구성 | 효과 |
| --- | --- | --- |
| 사고 1 (계정 공유로 팀 경계 붕괴) | Agent Domain (`payments` · `support`) | 교차 리소스 접근 `PLG-9009` 차단 |
| 사고 2 (공통 템플릿 임의 덮어쓰기) | `Project.limits` 상한·필수 검증 | 상한 초과 `PLG-5101`, 누락 `PLG-5102` 거부 |
| 사고 3 (Agent 순환 호출 폭증) | Agent Link (`links.allow` · `link_depth`) | 단방향 강제, 체인 순환 즉시 거부 |
| 사고 4 (공용 채널 질의 누락) | Agent Hub (`cross-team` 라우팅 표) | 스키마 검증, 오류는 dead-letter 보존 |
| 사고 5 (로그 무결성 증명 불가) | WORM Action Trail + 해시 체인 | 기록 후 실행, `trail verify`로 변조 검증 |
| 사고 6 (과거 적용 설정 재현 불가) | Run Fingerprint + `read --snapshot` | 당시 스냅샷·코드 해시·Live rev 재현 |
| 사고 7 (키 노출 시 전체 재시작) | Credential Broker + Live Config Egress | 다음 호출(P1)부터 무중단 키 회전·차단 |

---

**다음 단계** : [Agent Ecosystem 사용 설명서](../ecosystem/README.md)에서 각 기능의 상세 설정과 동작을 확인하거나, [케이스 스터디 목차](README.md)로 돌아가세요.
