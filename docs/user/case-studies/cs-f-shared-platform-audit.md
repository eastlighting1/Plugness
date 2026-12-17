# CS-F 여러 팀이 공유하는 Agent 플랫폼과 감사

> 언어: [English](../../en/case-studies/cs-f-shared-platform-audit.md) | **한국어** | [简体中文](../../zh-CN/case-studies/cs-f-shared-platform-audit.md)

> **핵심 질문:** 여러 팀의 Agent를 하나의 기준으로 묶고, 나중에 무슨 일이 있었는지 증명할 수 있을까요?
> **주연:** Agent Domain · 설정 병합 순서와 `Project.limits` · 확장 규칙 · Agent Link · Agent Hub · Action Trail · Run Fingerprint
> **조연:** Reader(→ [CS-A](cs-a-first-agent-team.md)) · Credential Broker(→ [CS-B](cs-b-customer-data.md)) · Egress Proxy(→ [CS-C](cs-c-web-research.md)) · Live Config(→ [CS-E](cs-e-live-intervention.md)) · Artifact Store(→ [CS-A](cs-a-first-agent-team.md))
> **검증 상태:** `모의 모델 실행`. 이 글의 설정으로 Codex와 Claude Code에서 전체 흐름을 실행했습니다. 모델 응답과 회사 시스템은 시험용 서버로 대신했습니다.

## 1. 등장인물과 상황

**오현우**는 전자금융업 인가를 받은 핀테크 회사의 플랫폼 거버넌스 엔지니어입니다. 회사에는 Agent를 운영하는 팀이 둘 있습니다.

- **정산팀**은 가맹점 정산 Agent를 운영합니다. 정산 내역을 조회하고, 환율이 필요하면 환율 Agent를 부릅니다.
- **고객지원팀**은 가맹점 문의 Agent를 운영합니다. "이번 주 정산 왜 늦어요?"라는 문의에 답하려면 정산팀 Agent에게 물어야 합니다.

현우의 일은 두 팀이 각자 빠르게 움직이되 **회사의 바닥선**은 아무도 넘지 못하게 하는 것입니다. 그리고 분기마다 내부감사팀 **윤가람**이 묻습니다. "12월 3일 R가맹점 문의에 Agent가 '정산 보류'라고 답했습니다. 그 답의 근거와 당시 적용된 규칙을 보여 주세요."

이번 분기에는 사고도 하나 있었습니다. 보안관제 담당 **남궁선**이 제휴 PG사 API 키가 외부 저장소에 노출된 정황을 발견했습니다.

## 2. Plugness 없이 하면

현우의 회사도 처음에는 팀별로 각자 Agent를 운영했고, 회사 차원의 통제는 기존 인프라로 해결하려 했습니다. 하지만 팀 경계와 감사 요구가 겹치자 일곱 가지 허점이 드러났습니다.

먼저 팀 간 격리와 기준선 유지가 무너졌습니다. 팀별 하네스와 설정을 각자 운영하자 두 팀의 "금지 명령" 목록이 어긋났고, 고객지원팀 Agent가 정산 DB 읽기 전용 계정을 그대로 받아 쓰는 일까지 벌어졌습니다(**사고 1**). 회사 공통 설정 템플릿을 배포해 보았지만 팀이 값을 덮어써도 막을 방법이 없어, 한 팀이 작업당 예산을 템플릿의 네 배로 올려 버렸습니다(**사고 2**). API 게이트웨이와 서비스 메시는 서비스 단위 호출만 알 뿐 "어느 Agent가 어느 Agent를 어떤 체인으로 불렀는가"는 알지 못해, 환율 Agent가 정산 Agent를 되부르는 순환으로 호출이 폭증했습니다(**사고 3**). 팀 간 Agent 질의를 공용 Slack 채널로 주고받았더니 형식이 없는 메시지가 오가다 잘못된 메시지가 그대로 사라져 질의가 응답 없이 묻혔습니다(**사고 4**).

사후 감사와 보안 사고 대응에서도 기존 도구는 빈틈을 남겼습니다. ELK나 Splunk 같은 중앙 로그 수집기는 검색에는 좋지만, 감사팀이 "이 로그가 수정되지 않았다는 것을 어떻게 증명하나요?"라고 물었을 때 답을 내놓지 못했습니다(**사고 5**). Git 기록 역시 12월 3일에 **실제로 적용된** 설정을 말해 주지 못했습니다. 실행 중 바뀐 값, 호스트 버전, 확장 코드 버전이 빠져 있었기 때문입니다(**사고 6**). 마지막으로 키 노출 사고가 났을 때 키를 교체하려고 모든 Agent 서비스를 재시작해야 했고, 그사이 가맹점 문의 처리가 통째로 멈췄습니다(**사고 7**).

각 수단은 자기 층에서는 충분합니다. 빠진 것은 **Agent라는 층**의 경계와 기록입니다.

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

### 3.1 설정 파일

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

### 3.2 실행과 결과

**① 정산팀이 예산을 올리려 합니다.** 정산팀이 `payments-budget`의 `task_usd`를 `"20"`으로 올렸습니다.

```sh
plugness --root . validate
```

```text
Configuration validation failed
teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
hint: lower the value or raise the limit in Project.spec.limits
```

정산팀은 현우에게 상향을 요청하거나 작업을 나눠야 합니다. 팀 설정이 회사 상한을 조용히 덮어쓰지 못합니다.

새로 합류한 팀원이 Blueprint를 하나 더 만들면서 `budget`과 `requires`를 빠뜨려도 같은 단계에서 걸립니다.

```text
error  PLG-5102
Blueprint/refund-helper has no spec.budget, but limit spec.limits.budget.task_usd exists
error  PLG-5101
Blueprint/refund-helper spec.requires.egress = "L1" exceeds limit spec.limits.requires.egress = "L3"
```

**② 가맹점 문의가 팀 경계를 넘습니다.** 12월 3일 R가맹점이 "이번 주 정산이 왜 안 들어왔나요?"라고 묻습니다. 나올 만한 기록은 다음과 같습니다.

```text
[support-bot@support] hub_send → settlement@payments  type question  route support-asks-settlement  ok
[settlement@payments] settle.get_status {merchant: M-20931}        allow
[settlement@payments] settle.get_hold_reason {merchant: M-20931}   allow
[settlement@payments] link → fx-rate@payments  chain [support-bot@support, settlement@payments]  depth 1  ok
[fx-rate@payments]    fx.get_rate {pair: USD/KRW}                  allow (egress api.fx-provider.example)
[settlement@payments] hub_send → support-bot@support  type submit   ok
[support-bot@support] draft: "해외 결제분의 환율 확정 대기로 정산이 12월 5일로 보류되었습니다."
```

같은 날 고객지원팀 Agent가 정산 DB를 직접 보려 하면 Domain 검사가 먼저 막습니다.

```text
[support-bot@support] settle.get_status  DENY  PLG-9009 domain_mismatch (support → payments)
```

정산팀 개발자가 환율 Agent에 "정산 상태도 확인해 줘" 기능을 넣으려고 `fx-rate`가 `settlement`를 부르게 했다면 순환이 거부됩니다.

```text
[fx-rate@payments] link → settlement@payments  DENY  not in link allowlist (fx-rate has no links)
                   (allowlist가 있었더라도: chain already contains settlement@payments → cycle rejected)
```

형식이 틀린 Hub 메시지는 dead-letter 큐로 갑니다.

```text
[hub] message from support-bot@support type "urgent" → schema invalid (types) → dead-letter dl-0412
```

**③ 2027년 2월, 감사.** 윤가람의 질문에 현우는 세 가지를 보여줍니다.

먼저 기록이 수정되지 않았음을 증명합니다.

```sh
plugness trail verify --domain payments
```

```text
trail payments: 1284551 records, seq 1..1284551, head sha256:c03e…71fa
chain: ok
```

다음으로 그 작업에 실제로 일어난 일을 조회합니다.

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

마지막으로 당시의 설정과 실행 환경을 재현합니다.

```sh
plugness --json read run_config --snapshot sha256:aa19…3e07
plugness --json read effective_config --role settlement --snapshot sha256:aa19…3e07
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

위는 `fingerprint` 부분만 옮긴 것입니다. 윤가람은 "그 답은 이 규칙, 이 코드, 이 설정에서 나왔고 기록은 변조되지 않았다"는 근거를 받습니다.

**④ 키 노출 사고.** 남궁선이 제휴 PG 키 노출 정황을 알립니다. 현우는 Agent를 멈추지 않고 대응합니다.

```text
[vault]  secret settle_db_ro, pg_partner rotated → v2
[broker] settle connector next call uses v2 (P1)          ← 재시작 없음
[live]   config_change rev 52 egress allow -= api.pg-partner.example  (tighten, P1)
[proxy]  api.pg-partner.example  403 (live rev 52)
```

## 4. 톺아보기

### 조각 1. 팀마다 Domain — 모든 검사의 첫 번째

```yaml
domains:
  - {id: payments, paths: [teams/payments]}
  - {id: support,  paths: [teams/support]}
```

- **무엇을 했나.** 팀마다 Agent Domain을 나눴습니다. 세션 시작에는 Domain ID가 필수이며, Workcell, Trail 레코드, Ledger 행, 산출물 키 같은 모든 리소스에 Domain ID가 붙습니다. 판정 엔진은 "요청 Domain = 대상 Domain"을 가장 먼저 검사합니다.
- **팀이 자기 파일을 관리합니다.** 팀 설정은 `teams/<팀>/agents/`에 두고 회사 `plugness.yaml`의 `include`로 읽습니다. 팀은 자기 폴더만 고치고, 회사 상한과 공통 규칙은 플랫폼팀 파일에 남습니다. 모든 파일은 하나의 스냅샷으로 함께 검증됩니다.
- **왜 필요한가.** **사고 1**은 팀 경계가 계정 공유로 무너졌기 때문에 생겼습니다. Domain이 다르면 데이터와 Agent에 접근할 수 없으며, 팀 사이에 필요한 교류는 조각 5의 Hub로만 이루어집니다. Domain은 세션 중에 바꿀 수 없습니다.

### 조각 2. 회사의 바닥선은 팀 설정이 넘을 수 없다

```yaml
limits:
  budget: {task_usd: "5", day_usd: "400"}
  requires: {fence: L3, egress: L3, policy: L2}
  deny_rules: [...]
```

- **무엇을 했나.** 설정 병합 순서는 고정입니다. Plugness 기본값, `plugness.yaml`, Blueprint, 실행 인자 순서로 뒤의 값이 앞의 값을 덮습니다. 단 `Project.limits`를 넘는 값은 덮어쓰지 않고 구성 오류로 처리합니다. `deny_rules`는 모든 팀의 정책 위에 거부 규칙으로 얹힙니다.
- **왜 필요한가.** **사고 2**는 템플릿이 단순한 권고였기 때문에 발생했습니다. 여기서는 상한을 넘는 설정으로는 스냅샷 자체가 만들어지지 않습니다(3.2 ①). 팀은 상한 **안에서는** 자유로우며, 정산팀은 자기 정책과 Blueprint를 스스로 관리합니다.
- **빠뜨림도 오류입니다.** 회사가 예산 상한을 두면 모든 Blueprint는 `budget`을 선언해야 하고(PLG-5102), 요구 집행 수준도 회사 기준 이상으로 명시해야 합니다. 선언하지 않은 Blueprint의 기본 요구 수준(L1)은 회사 기준 L3보다 약하므로 거부됩니다(PLG-5101). "안 적으면 기본값"이 바닥선을 뚫는 길이 되지 않습니다.

### 조각 3. 규칙 언어 밖의 회사 정책은 확장 규칙으로 — 더 엄격하게만

```yaml
kind: Extension
spec: {type: rule, run: [node, plugness_ext/after-hours-write/main.mjs], timeout: 1s}
```

- **무엇을 했나.** "평일 18시 이후 정산 쓰기 도구는 승인 필요" 같은 시간 조건을 회사 공통 확장 규칙으로 넣었습니다.
- **왜 필요한가.** 확장 코드는 판정을 더 엄격하게만 바꿀 수 있습니다. 최종 판정은 규칙 판정과 확장 판정 중 더 엄격한 쪽을 택하므로, 회사가 확장을 추가해도 팀 정책이 허용하지 않은 일이 허용되는 일은 없습니다. 타임아웃과 예외는 거부로 처리됩니다. 확장 코드의 해시는 Fingerprint에 남아 감사 때 "어떤 코드가 판정했는가"까지 답할 수 있습니다. 금액 조건 예시는 [CS-B](cs-b-customer-data.md)에서 볼 수 있습니다.

### 조각 4. 팀 안의 직접 호출은 방향과 깊이가 정해져 있다

```yaml
# settlement.yaml                         # fx-rate.yaml
links:                                    # links 없음
  allow: [{to: fx-rate}]
  max_depth: 2
```

- **무엇을 했나.** Agent Link는 한 Agent가 다른 Agent를 도구처럼 부르는 관계입니다. 허용 목록은 "호출자 → 피호출자" 방향으로 쓰며, 호출 체인은 메시지에 실려 다니고 같은 Handle이 체인에 다시 나오면 거부됩니다. 입력과 출력은 스키마로 검증되며 회사 상한 `link_depth: 2`가 깊이의 최대치입니다.
- **왜 필요한가.** **사고 3**의 순환은 서비스 메시가 Agent 호출 체인을 몰랐기 때문에 생겼습니다. Link 허용 목록과 깊이 상한은 실행 중 줄이는 방향으로만 바꿀 수 있습니다.

### 조각 5. 팀 사이 메시지는 Hub의 라우팅 표로만

```yaml
routes:
  - {id: support-asks-settlement, from: support-bot@support, to: settlement@payments,
     types: [question], cross_domain: true}
```

- **무엇을 했나.** Domain을 넘는 메시지는 Agent Hub가 중개합니다. Hub는 모델을 쓰지 않고 라우팅 표로만 전달합니다. 메시지 형식(`from`, `to`, `task_id`, `type`, `payload`, `chain`)은 Plugness 버전에 고정되며, 표에 없는 경로, 허용되지 않은 유형, 스키마 오류는 전달되지 않고 dead-letter 큐로 갑니다.
- **왜 필요한가.** **사고 4**는 형식 없는 채널이 실패를 삼켰기 때문에 발생했습니다. dead-letter 큐에 남은 메시지는 원인과 함께 다시 볼 수 있습니다. 고객지원팀은 정산 데이터를 직접 보지 않고 **질문**만 보낼 수 있으며, 정산팀 Agent가 **답**을 보냅니다. Link가 팀 안의 직접 호출이라면 Hub는 팀 사이의 중개입니다.
- **변경.** 라우팅 표는 세션 밖 계층이므로 자유롭게 바꿀 수 있으며 다음 메시지부터 적용됩니다. 메시지 스키마는 바꿀 수 없고, 큐 저장소는 Backend로 바꿀 수 있습니다([CS-D](cs-d-resident-service.md)).

### 조각 6. 지울 수 없는 기록 — 기록한 다음 실행한다

```yaml
retention: {trail: 1825d, payload: redacted}
backends: {trail: {extension: worm-trail-store}}
```

- **무엇을 했나.** Action Trail은 추가만 가능하고, 레코드는 해시 체인으로 연결됩니다. 레코드에는 그 판정이 쓴 Live Config revision이 들어가며, 두 호스트 모두 먼저 기록하고 그다음 허용합니다. 보관 기간은 5년, 페이로드는 개인정보를 가린 형태로 저장되며 저장소는 회사의 WORM 스토리지 어댑터입니다.
- **왜 필요한가.** **사고 5**의 질문("수정되지 않았음을 어떻게 증명하나")에 `trail verify`가 답합니다. 레코드 하나라도 바뀌면 체인이 깨집니다. "기록한 다음 실행"이므로 기록 없이 일어난 행동은 없으며, 기록에 실패하면 실행하지 않습니다.

### 조각 7. 그날 그 설정을 다시 꺼낸다

```sh
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
```

- **무엇을 했나.** 모든 세션은 Run Fingerprint를 남깁니다. Plugness·SDK·CLI 버전, Blueprint 해시, 병합된 설정 해시, 확장 코드와 Connector 코드 해시, 시작 시점의 Live Config revision, 단가표 버전, 측정한 집행 수준이 들어갑니다. Reader는 최신 설정이 아니라 **그 실행에 고정된 스냅샷** 기준으로 조회할 수 있습니다.
- **왜 필요한가.** **사고 6**은 git이 "선언된 설정"만 알기 때문에 생겼습니다. Fingerprint와 스냅샷 조회는 "실제로 적용된 설정"을 알려 줍니다. Agent의 출력은 비결정적이어서 같은 답을 다시 만들 수는 없지만, "항상 같은 경계 안의 결과"였다는 사실은 증명할 수 있습니다.

### 조각 8. 사고 대응은 멈추지 않고, 좁히는 방향으로

```text
[broker] settle connector next call uses v2 (P1)
[live]   egress allow -= api.pg-partner.example  (tighten, P1)
```

- **무엇을 했나.** 비밀값 자체는 실행 중 자유롭게 교체할 수 있습니다. Connector가 호출마다 Credential Broker에서 값을 받기 때문입니다. Egress allowlist는 줄이는 방향으로 즉시 적용됩니다.
- **왜 필요한가.** **사고 7**은 키가 프로세스에 박혀 있었기 때문에 발생했습니다. 여기서는 키 회전이 다음 호출부터 적용되고, 위험한 목적지는 다음 요청부터 막힙니다. 반대로 Connector와 비밀값의 **대응 관계**는 바꿀 수 없으므로, 사고 중이라도 "이 Connector가 다른 키를 쓰게" 하려면 새 세션이 필요합니다. 실행 중 변경의 전체 규칙은 [CS-E](cs-e-live-intervention.md)에서 다룹니다.

## 5. 이 케이스의 경계

- 팀이 Agent로 무엇을 할지는 팀이 정합니다. 플랫폼은 바닥선과 기록을 제공합니다.
- Trail은 Agent 층의 기록입니다. DB 접근 로그, 네트워크 로그 같은 다른 층의 감사 기록을 대체하지 않습니다.
- WORM 저장소, Vault 같은 인프라는 회사가 제공합니다. Plugness는 Backend 인터페이스로 그것을 연결해 씁니다.
