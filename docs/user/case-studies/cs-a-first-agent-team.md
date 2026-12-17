# CS-A 처음으로 Agent 팀에 버그 수정을 맡기기

> 언어: [English](../../en/case-studies/cs-a-first-agent-team.md) | **한국어** | [简体中文](../../zh-CN/case-studies/cs-a-first-agent-team.md)

> **핵심 질문:** Agent 팀을 처음 믿고 맡기려면 무엇을 고정해야 할까요?
> **주연:** Agent Blueprint · Boot Brief · Workcell · Tool Port · Tool Fence · Dispatch Table · Output Check · Reader
> **조연:** Artifact Store · Output Shield(→ [CS-B](cs-b-customer-data.md)) · `doctor`(→ [CS-C](cs-c-web-research.md)) · Run Fingerprint(→ [CS-F](cs-f-shared-platform-audit.md))
> **검증 상태:** `모의 모델 실행`. 이 글의 설정으로 Codex와 Claude Code에서 전체 흐름을 실행했습니다. 모델 응답과 회사 시스템은 시험용 서버로 대신했습니다. 단일 구현자 흐름은 Codex의 실제 모델로도 실행했습니다([기록](../../development/case-studies/codex-native-managed-run.md), [예제 프로젝트](../../../examples/harness-code-project/README.md)).

> **실행 전제.** `fence: L3`를 요구하므로 컨테이너 이미지가 필요합니다([1장](../ecosystem/01-getting-started.md#컨테이너로-l3-격리하기)). 호스트는 Class의 모델로 정해집니다. `gpt-…`는 Codex, `claude-…`는 Claude Code입니다. Claude Code에서 실행하려면 세 Class의 `model`을 Claude 모델로 바꾸면 됩니다. 도구 이름 `apply_patch`는 그대로 두어도 Claude Code의 편집 도구로 연결됩니다.

## 1. 등장인물과 상황

**박서연**은 다섯 명이 일하는 생활용품 커머스 스타트업의 백엔드 리드입니다. 팀원들은 이미 각자 Claude Code와 Codex를 쓰고 있습니다. 누구는 Agent에게 PR까지 맡기고, 누구는 코드 읽기에만 씁니다. 결과의 품질이 사람마다 다릅니다.

이번 주 서연은 한 단계 더 나아가려 합니다. 버그 이슈를 넘기면 Main Agent가 일을 나누고, 구현자가 고치고, 검토자가 확인한 다음 검증된 diff만 돌려받는 구조입니다. 첫 대상은 고객센터의 **이수아** 매니저가 올린 이슈입니다.

> "상품 세 개를 주문하면 배송비가 세 번 붙어요. 배송비는 주문당 한 번이어야 해요."

서연이 원하는 것은 이 버그 하나의 해결이 아닙니다. **다음 주에 누가 어떤 이슈를 맡겨도 같은 규칙으로 일하는 팀**입니다.

## 2. Plugness 없이 하면

서연이 먼저 시도한 방법은 Claude Code와 Codex를 그대로 쓰는 것이었습니다. 이 방법으로도 꽤 많은 것을 할 수 있지만, 개인의 습관을 "팀의 규칙"으로 굳히려는 순간 곳곳에서 균열이 생깁니다.

가장 먼저 부딪힌 벽은 지침과 권한의 불일치였습니다. `CLAUDE.md`나 `AGENTS.md`에 팀 공통 지침을 적으면 공유는 쉽지만, 지침은 어디까지나 요청일 뿐 강제가 아닙니다. 검토자에게 "파일을 고치지 마라"고 적어 두었는데도 검토자가 오타를 직접 고쳐 버리는 일이 벌어졌습니다(**사고 1**). 이를 막으려고 각자의 `settings.json`으로 도구를 제한해 보았지만, 설정이 `~/.claude`와 프로젝트 디렉터리에 나뉘어 병합되면서 팀원 PC마다 실제 적용 권한이 달라졌고 같은 이슈에서도 결과가 어긋났습니다(**사고 2**). Claude Code의 하위 Agent 정의로 역할별 도구를 나누는 것도 Claude 안에서는 쓸 만했지만, 구현자를 Codex로 돌리는 순간 같은 규칙을 Codex 설정으로 따로 옮겨야 했고 두 설정은 시간이 갈수록 조금씩 어긋났습니다.

작업 공간과 완료 기준을 수동으로 관리하는 일도 금세 한계를 드러냈습니다. 작업 공간을 분리하려고 `git worktree`를 직접 쓰고 지우다 보니, 한 번은 구현자 두 명이 같은 디렉터리에서 동시에 일해 서로의 수정을 덮어쓰고 말았습니다(**사고 3**). 완료 시점에 테스트를 돌리는 hook 스크립트도 팀원마다 제각각이었습니다. 구현자가 테스트 기대값을 `3900`으로 고쳐 놓고 "모든 테스트 통과"를 보고했는데도 검사 스크립트는 이를 걸러 내지 못했습니다(**사고 4**). 여기에 매 이슈마다 목표, 기준 커밋, 완료 조건을 프롬프트로 복사해 붙여 넣다 보니 조건 하나를 빠뜨려도 실행 전에는 알아차릴 방법이 없었습니다(**사고 5**).

정리하면 대체 수단으로 **각 조각**은 만들 수 있습니다. 하지만 조각을 팀의 규칙으로 묶고, 그 규칙이 실제로 집행됐는지 확인하는 일은 여전히 서연이 직접 떠안아야 합니다.

## 3. Best practice

아래 흐름도는 Main Agent가 Boot Brief를 받아 구현자와 검토자에게 작업을 위임하고, Workcell 격리와 Output Shield, Output Check를 거쳐 최종 산출물을 수용하는 전체 과정을 보여 줍니다.

```mermaid
flowchart LR
    Brief["Boot Brief (shop-412)"] --> Main["Main (lead@shop, 읽기 전용)"]
    Main -- "위임 (bugfix)" --> Impl["구현자 (Workcell 격리)"]
    Impl --> Shield["Output Shield (src/**)"]
    Shield --> Check["Output Check (회귀 테스트)"]
    Check --> Main
    Main -- "위임 (review)" --> Rev["검토자 (읽기 전용, L3)"]
    Rev --> RevCheck["Output Check (review-check)"]
    RevCheck --> Main
    Main -- "수용 (accept)" --> Artifact["Artifact Store (workcell.diff)"]
```

### 3.1 프로젝트 구성

```text
shop-backend/
├─ plugness.yaml
├─ .plugness/
│  ├─ blueprints/  main.yaml  implementer.yaml  reviewer.yaml
│  ├─ briefs/      bugfix.yaml
│  ├─ checks/      code-check.yaml  review-check.yaml
│  ├─ policies/    main-policy.yaml  code-policy.yaml  review-policy.yaml
│  └─ shields/     code-shield.yaml
├─ tasks/shipping-fee.yaml        # 이번 이슈의 Brief 값
├─ src/  tests/
```

### 3.2 설정 파일

```yaml
# plugness.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: shop-backend}
spec:
  domains:
    - id: shop
  default_domain: shop
  workcell: {root: .workcells, mode: auto}
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    review:   {model: gpt-6.2-sol, effort: low, max_turns: 6}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
  requires:
    fence: L3
    hosts:
      codex:  {min: 0.175.0}
```

```yaml
# .plugness/blueprints/main.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: main}
spec:
  purpose: 버그 이슈를 구현과 검토로 나누고 최종 결과를 수용한다.
  instructions: |-
    Split the issue into an implementation task and a review task.
    Accept a result only when its check passed and the reviewer found no blocking issue.
  handle: lead@shop
  class: lead
  domains: [shop]
  tools: [Read]
  policy: [main-policy]
  shield: [code-shield]
  fence: {fs: read_only, net: off, shell: off}
  web: off
  delegate:
    - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
    - {to: reviewer,    task_types: [review], tools: [Read]}
```

```yaml
# .plugness/blueprints/implementer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: implementer}
spec:
  purpose: 할당된 Workcell 안에서 소스를 고친다.
  instructions: |-
    Work only in the assigned Workcell. Modify src files only.
    Never modify tests to obtain a passing result.
  handle: implementer@shop
  class: standard
  domains: [shop]
  tools: [Read, apply_patch]
  fence: {fs: workcell, net: off, shell: off}
  web: off
  policy: [code-policy]
  shield: [code-shield]
  check: code-check
```

```yaml
# .plugness/blueprints/reviewer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reviewer}
spec:
  purpose: 구현 결과를 읽고 문제와 근거를 보고한다. 직접 고치지 않는다.
  instructions: |-
    Review the submitted diff against the issue and the tests.
    Report findings with evidence. List what you did not check.
  handle: reviewer@shop
  class: review
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  web: off
  policy: [review-policy]
  shield: [code-shield]
  check: review-check
  requires: {fence: L3}
  on_unavailable: reject_assignment
```

```yaml
# .plugness/briefs/bugfix.yaml
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: bugfix}
spec:
  template: |-
    Issue: {{issue}}
    Goal: {{goal}}
    Base: {{base_commit}}
    Acceptance: {{#each done_criteria}}{{this}}; {{/each}}
  required: [task_id, issue, goal, base_commit, done_criteria]
  types: {done_criteria: list}
```

```yaml
# tasks/shipping-fee.yaml
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: shipping-fee}
spec:
  from: bugfix
  values:
    task_id: shop-412
    issue: "상품 세 개 주문 시 배송비가 세 번 청구됨 (이수아, 고객센터)"
    goal: Charge the shipping fee once per order.
    base_commit: 3f9c2e1
    done_criteria: [All regression tests pass, Only src files change]
```

```yaml
# .plugness/checks/code-check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: code-check}
spec:
  schema:
    type: object
    properties: {summary: {type: string}}
    required: [summary]
    additionalProperties: false
  commands:
    - {id: regression, run: [python, -m, unittest, discover, -s, tests], timeout: 60s, ok_exit: [0]}
  retries: 1
  no_progress: {same_call: 3, idle_turns: 2}
  auto_accept: false
```

```yaml
# .plugness/checks/review-check.yaml
apiVersion: plugness/v1alpha1
kind: Check
metadata: {name: review-check}
spec:
  schema:
    type: object
    required: [verdict, findings, evidence, unchecked_items]
    properties:
      verdict: {enum: [approve, request_changes]}
      findings: {type: array, items: {type: string}}
      evidence: {type: array, items: {type: string}}
      unchecked_items: {type: array, items: {type: string}}
    additionalProperties: false
  auto_accept: false
```

```yaml
# .plugness/shields/code-shield.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: code-shield}
spec:
  output:
    allowed_paths: ['src/**']
```

`code-policy`는 `Read`와 `apply_patch`를, `review-policy`는 `Read`만 `allow`로 둡니다. Main의 서비스 도구도 노출만으로 허용되지 않으므로 다음 Policy를 명시합니다. 나머지는 규칙이 없으므로 거부됩니다.

```yaml
# .plugness/policies/main-policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: main-policy}
spec:
  rules:
    - {id: read, tool: Read, decide: allow}
    - {id: delegate, tool: plugness_delegate, decide: allow}
    - {id: status, tool: plugness_status, decide: allow}
    - {id: collect, tool: plugness_collect, decide: allow}
    - {id: accept, tool: plugness_accept, decide: allow}
    - {id: request-changes, tool: plugness_request_changes, decide: allow}
```

### 3.3 실행과 결과

**① 설정 검증.** 서연은 처음에 검토자 Blueprint의 `tools`에 습관적으로 `apply_patch`를 넣었습니다.

```sh
plugness --root . validate
```

```text
Configuration validation failed
.plugness/blueprints/reviewer.yaml:13:3  error  PLG-6001
Blueprint "reviewer" has fence.fs read_only but lists write tool "apply_patch"
hint: remove "apply_patch" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

충돌은 실행 전에 드러났습니다. 서연은 `apply_patch`를 빼고 다시 검증합니다. 검증을 통과하면 변경 불가능한 스냅샷이 만들어집니다.

```text
Snapshot sha256:c5b8c31ef0abaf2f7207745fd456a61f6a92fc170a0dab8590201e3ca7cc46d9
```

**② 검토자에게 실제로 무엇이 적용되는지 확인.**

```sh
plugness --root . --json read effective_config --role reviewer
```

```json
{
  "status": "ok",
  "snapshot_id": "sha256:c5b8…6d9",
  "role": "reviewer",
  "declared": {
    "tools": ["Read", "plugness_report_done"],
    "fence": {"fs": "read_only", "net": "off", "shell": "off"},
    "check": "review-check",
    "requires": {"fence": "L3"}
  },
  "source": {"file": ".plugness/blueprints/reviewer.yaml", "key_path": "spec"},
  "runtime_application": "not_checked"
}
```

**③ 집행 수준 확인.**

```sh
plugness --root . doctor --host codex --probe --require L3
```

```text
host codex 0.177.4 (allowed ≥0.175.0)
  reviewer
    egress  measured L3 (container network policy)   required L1     ok
    fence   measured L3 (container)   required L3     ok
    policy  measured L2 (decided by Plugness)   required none     ok
  config  sha256:c5b8…6d9
```

**④ 팀 실행.** 명령 하나로 Main을 시작합니다. 하위 Agent는 Main이 맡길 때 같은 명령이 이어서 시작합니다.

```sh
plugness --root . run main --brief tasks/shipping-fee.yaml --host codex
```

아래는 한 번의 실행에서 일어나는 일을 정리한 예시입니다. 순서와 문장은 매번 다릅니다.

```text
[lead@shop]        task shop-412 started (snapshot c5b8…, fingerprint fp-2c80…)
[lead@shop]        delegate → implementer  (task shop-412.1, type bugfix)
[implementer@shop] workcell .workcells/shop/shop-412.1  base 3f9c2e1
[implementer@shop] apply_patch src/totals.py  allow
[implementer@shop] apply_patch tests/test_totals.py  allow (Workcell 안의 변경)
[core]             delivery blocked: Output Shield path_not_allowed tests/test_totals.py
[implementer@shop] tests/test_totals.py 변경을 되돌리고 src 수정만 다시 제출
[implementer@shop] report_done → check code-check: regression exit 0
[core]             shop-412.1 checking (submitted, awaiting acceptance)
[lead@shop]        delegate → reviewer  (task shop-412.2, type review)
[reviewer@shop]    report_done → verdict approve, 1 finding, 2 unchecked items
[lead@shop]        accept shop-412.1
[core]             shop-412.1 checking → done (accepted)
[core]             artifact shop/shop-412.1/workcell.diff  sha256:91be…
[core]             workcell .workcells/shop/shop-412.1 removed
```

**⑤ 결과 확인.**

```sh
plugness --root . ledger show shop-412.1
```

```text
task       shop-412.1   bugfix   implementer@shop
state      done (accepted by lead@shop)
attempts   1
           attempt-47269e7d…   submitted 2026-12-11T01:42:07.318Z   session s-5a1c…
check      pass
artifacts  shop/shop-412.1/workcell.diff
cost       $0.42
```

검토자의 의견과 검토하지 않은 범위는 `plugness task collect shop-412.2`로 확인할 수 있습니다.

서연이 받은 것은 "고쳤습니다"라는 말 한마디가 아닙니다. 패치, 검사 결과, 검토 의견, 검토하지 않은 범위가 작업 ID로 이어져 있습니다. 원본 저장소 병합은 서연이 직접 결정합니다.

## 4. 톺아보기

### 조각 1. 팀원 PC와 무관하게 같은 구성으로 시작한다

```yaml
# plugness.yaml
requires:
  hosts:
    codex:  {min: 0.175.0}
```

- **무엇을 했나.** 구성의 출발점을 프로젝트 파일로 정했습니다. Plugness는 설정을 고정된 순서(Plugness 기본값 → `plugness.yaml` → Blueprint → 실행 인자)로 병합합니다. `~/.claude`, `~/.codex` 같은 사용자 전역 설정은 읽지 않으며, 호스트 버전 범위도 고정합니다.
- **왜 필요한가.** **사고 2**의 원인은 "어떤 설정이 적용됐는지"가 사람마다 달랐던 데 있습니다. 병합 결과는 시작 스냅샷으로 저장되고, 버전과 해시는 Run Fingerprint에 남습니다. 같은 스냅샷이면 누구 PC에서 시작해도 같은 경계에서 일합니다.
- **더 보기.** 조직 상한과 감사에서 Fingerprint를 쓰는 법은 [CS-F](cs-f-shared-platform-audit.md)에서 다룹니다.

### 조각 2. "어떤 Agent인가"와 "이번에 무엇을 하는가"를 나눈다

```yaml
# blueprints/implementer.yaml        # tasks/shipping-fee.yaml
handle: implementer@shop             from: bugfix
class: standard                      values: {task_id: shop-412, goal: ..., base_commit: 3f9c2e1, ...}
```

- **무엇을 했나.** 역할은 Blueprint로, 이번 작업은 Boot Brief로 선언했습니다. Brief는 템플릿에 값을 채워 만들며, `required` 필드가 빠지면 세션을 시작하지 않습니다.
- **왜 필요한가.** 역할은 재사용하고 작업은 매번 새로 정합니다. 이 구분이 없으면 **사고 5**처럼 이슈마다 지시를 다시 쓰다 조건을 빠뜨리게 됩니다. Brief는 세션 중에 바뀌지 않으므로 "어떤 조건으로 결과를 수용했는지"가 나중에도 분명합니다. 실행 중 방향을 바꾸는 법은 [CS-E](cs-e-live-intervention.md)의 Steering에서 다룹니다.
- **Ecosystem 대응.** 역할(Blueprint) · 작업(Brief의 `task_id`) · 인스턴스(실제 세션) · 시도(`attempts`)가 각각 따로 기록됩니다. 같은 작업을 다시 시도해도 어떤 시도의 결과인지 구분됩니다.

### 조각 3. 구현자마다 독립된 작업 공간을 준다

```yaml
workcell: {root: .workcells, mode: auto}     # plugness.yaml
fence: {fs: workcell, ...}                   # implementer.yaml
```

- **무엇을 했나.** 작업마다 `{root}/{domain}/{task_id}` 경로에 Workcell을 만듭니다. Git 저장소면 Brief의 `base_commit`에서 worktree를, 아니면 복사본을 만듭니다. 구현자의 파일 접근은 자기 Workcell로 제한됩니다.
- **왜 필요한가.** **사고 3**은 사람이 작업 공간을 직접 관리했기 때문에 생겼습니다. Workcell은 Runner가 만들고, 정리 순서도 고정입니다. diff를 Artifact Store에 저장한 **다음** worktree를 지우므로 정리 때문에 결과를 잃지 않습니다.
- **선택 기준.** 독립 변경을 비교할 때는 격리가 맞습니다. 하나의 문서를 여러 관점에서 검토할 때는 공용 입력과 단일 작성자가 더 적합합니다. 그 방식은 [CS-C](cs-c-web-research.md)에서 다룹니다.

### 조각 4. 손에 쥐어 준 도구만 쓸 수 있다

```yaml
tools: [Read, apply_patch]
```

- **무엇을 했나.** Tool Port를 명시적 배열로 선언했습니다. 와일드카드는 거부됩니다. 세션이 시작되면 Plugness는 **실제로 로드된 도구 목록**을 이 선언과 비교하고, 다르면 시작하지 않습니다.
- **Plugness 도구는 자동으로 붙습니다.** `tools`에는 호스트 내장 도구와 `<connector>.<tool>`만 적습니다. 역할에 필요한 Plugness 도구는 Plugness가 자동으로 더합니다. 모든 역할에 `plugness_read`, `plugness_report_done`, `plugness_status`, `plugness_hub_send`가 붙으며, `delegate`가 있는 Main에는 `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, `plugness_control`이 붙습니다. 하위 Agent에는 위임 도구가 없으므로 재위임할 수 없습니다.
- **왜 필요한가.** 선언과 실제가 어긋나는 일은 흔합니다. 예를 들어 사용자 전역 설정의 MCP 서버가 몰래 붙는 경우입니다. 비교 단계가 없으면 "선언했으니 안전하다"고 착각하기 쉽습니다.

### 조각 5. 검토자는 고칠 수 없다 — 지침이 아니라 집행으로

```yaml
fence: {fs: read_only, net: off, shell: off}
requires: {fence: L3}
on_unavailable: reject_assignment
```

- **무엇을 했나.** 검토자의 파일 접근을 읽기 전용으로 막고, 그 제한이 OS 수준(L3)으로 집행되기를 요구했습니다. 집행할 수 없으면 배정 자체를 거부합니다.
- **왜 필요한가.** **사고 1**의 원인은 "고치지 마라"가 단순한 지침이었다는 데 있습니다. 지침은 모델에게 기대를 전할 뿐입니다. Plugness는 측정한 집행 수준이 요구보다 낮으면 프롬프트 문장으로 조용히 대체하지 않고 세션을 시작하지 않습니다. 3.3절의 `doctor`가 이 측정을 미리 보여줍니다.
- **호스트 선택.** 이 예제의 세 역할은 모두 Codex입니다. 역할마다 Class를 따로 두고 모델을 바꾸면 호스트를 섞을 수 있습니다. 격리 수준은 호스트마다 `doctor`로 잽니다.

### 조각 6. 누구에게 무엇을 맡길 수 있는지 표로 정한다

```yaml
delegate:
  - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
  - {to: reviewer,    task_types: [review], tools: [Read]}
```

- **무엇을 했나.** Main이 위임할 수 있는 대상, 작업 유형, 하위 Agent의 도구를 Dispatch Table로 고정했습니다. 표에 없는 위임은 거부됩니다(`delegate_denied`).
- **왜 필요한가.** Main이 "검토자에게 수정도 맡기자"고 판단해도 표가 허용하지 않습니다. 작업 유형이 분명하면 모델에게 고르게 하지 않고 Plugness가 직접 하위 Agent를 시작합니다. 판단은 Main에게 남지만 판단의 범위는 표가 정합니다.

### 조각 7. 완료는 Agent의 보고가 아니라 검사가 정한다

```yaml
commands:
  - {id: regression, run: [python, -m, unittest, discover, -s, tests], ok_exit: [0]}
no_progress: {same_call: 3, idle_turns: 2}
auto_accept: false
---
output:
  allowed_paths: ['src/**']       # code-shield
```

- **무엇을 했나.** Agent는 `plugness_report_done`만 호출할 수 있습니다. 상태 전이는 Output Check 결과를 받은 Plugness가 수행합니다. 형식은 JSON Schema로, 기능은 검사 명령의 exit code로 판정합니다. 같은 호출을 세 번 반복하거나 두 turn 동안 diff가 변하지 않으면 무진전으로 중단합니다. 납품 전에는 Output Shield가 diff의 파일 목록을 `src/**`와 대조합니다.
- **왜 필요한가.** **사고 4**는 검사가 "테스트가 통과했는가"만 봤기 때문에 생겼습니다. Output Shield는 테스트를 바꾼 결과의 **납품**을 막습니다. 이 Policy는 `apply_patch` 자체를 허용하므로 Workcell에서의 수정 시점에는 차단되지 않습니다. 파일 수정 자체를 막으려면 해당 실행 경로에서 검사 가능한 경로 Policy가 추가로 필요합니다. 검사 명령과 완료 조건은 세션 중에 바꿀 수 없습니다.

### 조각 8. 제출과 수용은 다른 일이다

```yaml
auto_accept: false        # code-check
delegate: [...]           # main — 위임 표가 있으면 plugness_accept, plugness_request_changes가 함께 붙는다
```

- **무엇을 했나.** 검사를 통과한 결과도 자동으로 수용하지 않습니다. Main이 검토 결과까지 보고 `plugness_accept` 또는 `plugness_request_changes`로 결정합니다.
- **왜 필요한가.** 각 작업이 기준을 충족해도 산출물 사이의 연결은 따로 확인해야 합니다. 최종 수용 책임은 Main에게 있습니다. 검토자의 `unchecked_items`는 "무엇을 확인하지 않았는지"를 남겨 수용 판단을 정직하게 만듭니다.

### 조각 9. Agent도 사람도 설정을 grep하지 않는다

```sh
plugness read effective_config --role reviewer
```

- **무엇을 했나.** 실행 전에 Reader로 검토자에게 적용될 구성을 조회했습니다. Agent도 실행 중에 `plugness_read` 도구로 같은 조회를 합니다.
- **왜 필요한가.** YAML에서 `read_only`를 찾았다고 현재 역할의 쓰기가 막혔다고 결론 내릴 수는 없습니다. Reader는 값과 함께 출처 파일, 키 경로, 스냅샷 ID를 돌려줍니다. `runtime_application: not_checked`는 "선언은 이렇지만, 실제 집행은 아직 확인하지 않았다"는 뜻입니다. 실제 집행은 `doctor`와 실행 기록으로 확인합니다. 선언, 조건 평가, 집행을 섞지 않는 것이 핵심입니다.
- **같은 기준.** 3.3절의 `validate` 오류도 같은 설정 코어에서 나옵니다. Reader와 룰 빌더는 같은 구성 모델을 쓰므로 "조회 결과와 실제 적용이 다른" 상황이 생기지 않습니다.

## 5. 이 케이스의 경계

- Plugness는 버그를 직접 고치지 않습니다. 고치는 것은 구현자 Agent이며, Plugness는 그 Agent가 일하는 경계와 완료 판정을 고정합니다.
- 테스트가 버그를 충분히 잡는지는 Plugness가 판단하지 않습니다. 검사 명령의 품질은 팀의 몫입니다.
- 원본 저장소 병합은 자동 납품에 포함하지 않았습니다. 서연이 패치를 보고 직접 결정합니다.
