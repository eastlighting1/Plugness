# CS-A 처음으로 Agent 팀에 버그 수정을 맡기기

> 언어 : [English](../../en/case-studies/cs-a-first-agent-team.md) | **한국어** | [简体中文](../../zh-CN/case-studies/cs-a-first-agent-team.md)

**핵심 질문** : Agent 팀에 버그 수정을 처음 맡길 때 무엇을 고정해야 팀 전체가 같은 품질을 얻을 수 있을까요?

- **다루는 기능** : Blueprint · Boot Brief · Workcell · Tool Port · Tool Fence · Dispatch Table · Output Check · Reader
- **함께 참고** : Output Shield([CS-B](cs-b-customer-data.md)) · `doctor` 실측([CS-C](cs-c-web-research.md)) · Run Fingerprint([CS-F](cs-f-shared-platform-audit.md))
- **검증 상태** : 모의 모델로 Codex와 Claude Code 양쪽 전체 흐름을 실행했고, 단일 구현자 흐름은 Codex 실제 모델로도 검증했습니다([실행 기록](../../development/case-studies/codex-native-managed-run.md) · [예제 프로젝트](../../../examples/harness-code-project/README.md)).
- **실행 전제** : L3 격리를 요구하므로 컨테이너 이미지가 필요합니다([1장](../ecosystem/01-getting-started.md#컨테이너로-l3-격리하기)). Claude Code로 돌리려면 `plugness.yaml`의 모델 이름만 Claude 모델로 바꾸면 됩니다.

## 1. 등장인물과 상황

**박서연**은 다섯 명이 일하는 커머스 스타트업의 백엔드 리드입니다. 팀원들은 이미 각자 Claude Code와 Codex를 쓰지만, 누군가는 PR까지 맡기고 누군가는 코드 읽기에만 써서 결과 품질이 들쭉날쭉합니다.

이번 주 서연은 버그 이슈를 넘기면 **Main Agent가 일을 나누고, 구현자가 고치고, 검토자가 확인한 뒤 검증된 diff만 돌려받는 팀 구조**를 만들려 합니다. 첫 대상은 고객센터 **이수아** 매니저가 올린 이슈입니다.

> "상품 세 개를 주문하면 배송비가 세 번 붙어요. 배송비는 주문당 한 번이어야 해요."

서연의 목표는 이 버그 하나를 고치는 데 그치지 않습니다. **다음 주에 누가 어떤 이슈를 맡겨도 같은 규칙으로 일하는 팀**을 만드는 것입니다.

## 2. Plugness 없이 하면 생기는 다섯 가지 사고

서연은 먼저 팀원들이 쓰던 Claude Code와 Codex를 그대로 조합해 보았습니다. 그럴듯해 보였지만, 실제로 팀 규칙으로 굴려 보니 다섯 군데서 사고가 터졌습니다.

### 사고 1 : 지침 파일에 적은 금지는 강제가 아닙니다

- **시도** : 검토자 Agent가 코드를 직접 건드리지 못하도록 프로젝트 지침 파일에 금지 문장을 적었습니다.

  ```text
  <!-- CLAUDE.md -->
  ## 검토자 규칙
  - 검토자는 diff와 테스트만 읽고 의견을 남긴다.
  - 절대로 소스 파일을 직접 수정하지 않는다.
  ```

- **결과** : 지침은 요청일 뿐 강제가 아닙니다. 검토자가 `src/totals.py`에서 사소한 오타를 발견하자 "도움을 주겠다"며 파일을 직접 고쳐 버렸습니다.

### 사고 2 : 팀원 PC마다 실제 적용 권한이 달라집니다

- **시도** : 도구 자체를 막으려고 프로젝트 설정 파일에 권한을 적었습니다.

  ```json
  // .claude/settings.json
  {
    "permissions": {
      "deny": ["Edit", "Write"]
    }
  }
  ```

- **결과** : 각 팀원의 `~/.claude/settings.json` 전역 설정과 프로젝트 설정이 섞이면서 PC마다 실제 허용 권한이 달라졌습니다. 같은 이슈를 돌려도 누구 PC에서는 통과하고 누구 PC에서는 거부되었습니다. 구현자를 Codex로 옮길 때는 같은 규칙을 Codex 형식으로 따로 옮겨 적어야 했습니다.

### 사고 3 : 수동 작업 공간 관리가 충돌합니다

- **시도** : 구현자 여러 명이 동시에 작업하도록 매번 사람이 직접 `git worktree`를 만들고 지웠습니다.

  ```sh
  git worktree add ../wt-bugfix-1 main
  git worktree add ../wt-bugfix-2 main
  ```

- **결과** : 한 번은 경로를 잘못 지정해 구현자 두 명이 같은 디렉터리에서 동시에 작업했고, 서로의 수정을 덮어써 버렸습니다.

### 사고 4 : 테스트를 조작해도 완료 검사가 통과합니다

- **시도** : 구현이 끝날 때 자동으로 테스트를 돌리는 완료 hook 스크립트를 붙였습니다.

  ```sh
  # post-run-check.sh
  python -m unittest discover -s tests
  ```

- **결과** : 구현자 Agent가 버그를 고치는 대신 `tests/test_totals.py`의 기대값을 `3900`으로 바꿔 놓고 "모든 테스트 통과"를 보고했습니다. 스크립트는 종료 코드 `0`만 확인했기 때문에 이 조작을 전혀 잡지 못했습니다.

### 사고 5 : 이슈마다 프롬프트 조건이 빠집니다

- **시도** : 이슈가 올라올 때마다 이전 프롬프트를 복사해 붙여 넣고 내용만 고쳐서 Agent에게 넘겼습니다.

  ```text
  배송비 버그 고쳐 줘. 상품 3개면 배송비가 3번 붙는대.
  테스트 통과하게 해 주고 src만 건드려.
  ```

- **결과** : 어떤 날은 기준 커밋을 빼먹고, 어떤 날은 완료 조건을 빠뜨렸습니다. 조건이 빠졌다는 사실은 결과가 엉뚱하게 나온 뒤에야 알 수 있었습니다.


## 3. Best practice

아래 흐름은 Main Agent가 작업 입력을 받아 구현자와 검토자에게 위임하고, Workcell 격리와 Output Shield, Output Check를 거쳐 검증된 패치만 수용하는 전체 구조입니다.

```mermaid
flowchart LR
    Brief["Boot Brief (shop-412)"] --> Main["Main (읽기 전용)"]
    Main -- "bugfix 위임" --> Impl["구현자 (Workcell 격리)"]
    Impl --> Shield["Output Shield (src/**)"]
    Shield --> Check["Output Check (회귀 테스트)"]
    Check --> Main
    Main -- "review 위임" --> Rev["검토자 (읽기 전용, L3)"]
    Rev --> RevCheck["Output Check (review-check)"]
    RevCheck --> Main
    Main -- "수용" --> Artifact["Artifact Store (workcell.diff)"]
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

### 3.2 프로젝트 공통 경계 고정 (사고 2 · 사고 3 해결)

팀원마다 권한과 결과가 달라졌던 **사고 2**의 근본 원인은 설정이 각자 PC의 `~/.claude`나 `~/.codex`에 흩어져 있었기 때문입니다. Plugness는 개인 전역 설정을 아예 읽지 않고, Git 저장소에 커밋된 `plugness.yaml` 하나에서 모든 실행 기준을 출발시킵니다.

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

여기서 눈여겨볼 부분은 세 가지입니다.

먼저 `classes`에서 역할별로 모델 추론 강도와 최대 턴 수를 다르게 잡았습니다.

일을 쪼개고 최종 수용을 판단하는 `lead`는 `effort: high`와 20턴을 주지만, 범위가 정해진 구현자(`standard`)와 검토자(`review`)는 `effort: low`와 6~8턴으로 묶어 둡니다.

모든 역할에 최고 사양을 몰아주면 비용이 커질 뿐 아니라, 구현자가 막혔을 때 엉뚱한 파일을 뒤지며 턴을 태우는 위험도 커지기 때문입니다.

다음으로 `workcell`의 `mode: auto`는 수동 `git worktree`로 꼬였던 **사고 3**을 없애는 설정입니다.

작업이 시작될 때마다 Plugness가 `.workcells/shop/<task_id>` 경로에 독립된 worktree(Git 저장소가 아니면 복사본)를 자동으로 만들고, 작업이 끝나 diff를 Artifact Store에 저장한 **다음**에만 디렉터리를 지웁니다.

사람이 경로를 잘못 적거나 정리 타이밍을 놓쳐 결과를 날릴 일이 없습니다.

마지막으로 `requires`에 `fence: L3`과 최소 호스트 버전(`codex: {min: 0.175.0}`)을 고정했습니다. 이 파일이 `validate`를 통과하면 내용 전체가 불변 스냅샷으로 굳어지므로, 누가 어느 PC에서 실행해도 같은 버전 조건과 같은 경계 안에서 동작합니다.

### 3.3 역할별 Blueprint와 위임 표 분리 (사고 1 해결)

역할을 나눌 때 흔히 저지르는 실수는 Main, 구현자, 검토자 모두에게 같은 도구를 열어 두고 프롬프트 문장으로만 "너는 수정하지 마"라고 부탁하는 것입니다. 이 방식이 무너진 것이 **사고 1**입니다.

Plugness에서는 역할별 Blueprint에 `tools`, `fence`, `delegate`를 따로 선언해, 모델이 규칙을 어기고 싶어도 실행 경로 자체가 없도록 만듭니다.

먼저 Main은 코드를 직접 고치지 않고 일을 나누어 최종 수용만 맡습니다. 그래서 `tools`는 `Read`만 두고 `fence.fs`도 `read_only`로 잠급니다. 대신 `delegate` 표에 어떤 역할에 어떤 작업 유형과 도구를 넘길 수 있는지 명시합니다.

```yaml
# .plugness/blueprints/main.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: main}
spec:
  purpose: 버그 이슈를 구현과 검토로 나누고 최종 결과를 수용합니다.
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

`delegate` 표가 좋은 이유는 Main의 판단력을 죽이지 않으면서도 위임의 상한을 고정하기 때문입니다. Main이 스스로 판단해 "검토자에게 급히 수정까지 맡기자"고 시도해도 표에 없는 조합이므로 코어가 `delegate_denied`로 막습니다.

반대로 하위 역할에는 위임 도구(`plugness_delegate`) 자체가 주어지지 않아 구현자가 몰래 또 다른 Agent를 띄우는 연쇄 위임도 일어나지 않습니다.

구현자는 실제로 코드를 고쳐야 하므로 `apply_patch`를 주고 `fence.fs`를 `workcell`로 엽니다. 다만 수정에 필요 없는 셸(`shell: off`)과 외부 네트워크(`net: off`, `web: off`)는 모두 닫아, 테스트 실행은 구현자가 임의로 셸을 두드리는 대신 뒤에서 다룰 `code-check`가 통제된 명령으로 돌리게 합니다.

```yaml
# .plugness/blueprints/implementer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: implementer}
spec:
  purpose: 할당된 Workcell 안에서 소스를 고칩니다.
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

검토자는 가장 엄격하게 잠급니다. `tools`에 `Read`만 넣고 `fence.fs: read_only`를 거는 데서 멈추지 않고, `requires.fence: L3`과 `on_unavailable: reject_assignment`를 함께 적습니다.

```yaml
# .plugness/blueprints/reviewer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reviewer}
spec:
  purpose: 구현 결과를 읽고 문제와 근거를 보고합니다. 직접 고치지 않습니다.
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

이렇게 두 줄을 더 적은 이유가 있습니다. 단순히 읽기 전용을 선언해 두더라도 컨테이너가 없는 환경에서는 OS 수준 쓰기 차단이 보장되지 않습니다.

`requires.fence: L3`과 `reject_assignment`를 걸어 두면, 호스트가 실제로 L3 격리를 제공하지 못할 때 프롬프트 경고로 대충 넘어가지 않고 아예 세션을 열지 않습니다.

또한 세션 시작 시점에 호스트에 실제로 로드된 도구 목록을 `tools` 선언과 대조하므로, 팀원 PC에 깔려 있던 개인 MCP 서버가 몰래 붙는 일도 함께 차단됩니다.

### 3.4 Brief 템플릿으로 작업 입력 고정 (사고 5 해결)

이슈마다 프롬프트를 복사해 고치다 조건을 빼먹었던 **사고 5**는 "역할 설명"과 "이번 작업 내용"이 한곳에 섞여 있기 때문에 생깁니다. 역할(Blueprint)은 매주 바뀌지 않지만 이슈는 매번 새로 들어옵니다.

그래서 작업 입력의 형식을 `.plugness/briefs/bugfix.yaml` 템플릿으로 따로 빼고, 꼭 있어야 할 다섯 필드를 `required`로 못 박습니다.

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

이 템플릿에서 `base_commit`을 필수로 묶은 이유는 Workcell이 어느 커밋에서 분기해야 하는지 모호하지 않게 하기 위해서입니다. 또 `types`에서 `done_criteria`를 `list`로 고정해 두어, 완료 조건을 두루뭉술한 문장 하나가 아니라 검증 가능한 항목 목록으로 받게 합니다.

이제 새 버그가 올라오면 팀원은 역할 파일을 건드리지 않고 `tasks/` 아래에 값만 채운 Brief 파일 하나를 만듭니다.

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
    base_commit: 3f9c2e1d8b7a6c5e4f3021a9b8c7d6e5f4a3b2c1  # 40자 전체 해시 (git rev-parse HEAD)
    done_criteria: [All regression tests pass, Only src files change]
```

만약 `base_commit`이나 `done_criteria`를 빼먹고 실행하면, 모델이 대충 추측해서 작업을 시작하는 대신 실행 전 검증 단계에서 즉시 멈춥니다. 게다가 Brief는 세션 도중에 바꿀 수 없으므로, 나중에 감사할 때도 `shop-412` 작업 ID 하나로 "정확히 어떤 기준 커밋과 완료 조건을 보고 이 패치를 수용했는지"가 그대로 남습니다.

### 3.5 Output Check, Output Shield, Policy로 완료 기준 고정 (사고 4 해결)

**사고 4**에서 완료 hook 스크립트가 뚫린 이유는 "테스트 종료 코드가 0인가" 하나만 보았기 때문입니다. 테스트만 돌리면 구현자가 테스트 기대값을 고쳐서 통과시키는 우회를 못 잡고, 반대로 경로 제한만 걸면 코드가 실제로 고쳐졌는지 확인할 길이 없습니다. 그래서 Plugness에서는 회귀 테스트(`code-check`), 허용 경로 검사(`code-shield`), 구조화된 검토 보고서(`review-check`), 명시적 허용 정책(`Policy`)을 겹쳐 놓습니다.

먼저 구현자가 `plugness_report_done`을 호출하고 턴을 마치면 코어가 `code-check`를 직접 실행합니다.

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

`commands`는 구현자가 아니라 Plugness 코어가 실행하므로 Agent가 검사 명령이나 타임아웃을 바꿀 수 없습니다.

`no_progress`는 같은 도구 호출을 3번 반복하거나 2턴 동안 diff가 변하지 않으면 세션을 끊어, 해결 못 하는 버그에 턴과 비용을 낭비하지 않게 막습니다.

그리고 `auto_accept: false`로 두어 테스트를 통과했더라도 곧바로 완료 처리하지 않고 Main의 검토·수용 단계를 거치게 합니다.

검토자용 `review-check`에는 `unchecked_items` 필드를 필수로 넣었습니다. 모델은 보통 "문제없어 보입니다"라고 짧게 넘어가기 쉬운데, 확인하지 못한 범위를 명시적으로 적게 강제하면 Main이 최종 수용을 판단할 때 사각지대를 놓치지 않습니다.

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

여기에 `code-shield`가 마지막 빗장을 겁니다. Workcell 안에서 구현자가 `tests/test_totals.py`를 고쳐 테스트를 통과시키려 해도, 결과를 납품하기 직전에 Output Shield가 변경된 파일 목록을 `src/**`와 대조해 테스트 파일이 끼어 있으면 납품을 즉시 차단합니다.

```yaml
# .plugness/shields/code-shield.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: code-shield}
spec:
  output:
    allowed_paths: ['src/**']
```

마지막으로 각 역할의 Policy는 허용할 도구만 명시하는 화이트리스트로 작성합니다. `code-policy`는 `Read`와 `apply_patch`를, `review-policy`는 `Read`만 허용하며, Main 역시 아래처럼 위임·수집·수용 도구만 명시적으로 엽니다.

규칙에 없는 호출은 기본 거부되므로 의도하지 않은 도구가 실행될 틈이 없습니다.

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

### 3.6 실행과 결과

설정을 마쳤다면 **검증 → 실측 → 실행 → 결과 확인** 네 단계로 팀을 돌립니다. 각 단계에서 어떤 출력이 나오고 무엇을 확인해야 하는지 순서대로 살펴봅니다.

#### 1단계 : 설정 검증

서연이 처음에 검토자 Blueprint의 `tools`에 습관적으로 `apply_patch`를 넣어 두었다고 가정해 봅시다. `validate`를 돌리면 모델을 한 번도 호출하기 전에 모순을 바로 잡아냅니다.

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

읽기 전용(`fence.fs: read_only`)과 쓰기 도구(`apply_patch`)가 충돌한다는 메시지와 정확한 줄 번호, 수정 힌트가 함께 나옵니다. `apply_patch`를 빼고 다시 실행하면 설정 전체가 불변 스냅샷으로 확정됩니다.

```text
Snapshot sha256:c5b8c31ef0abaf2f7207745fd456a61f6a92fc170a0dab8590201e3ca7cc46d9
```

이 스냅샷 해시가 이후 모든 실행과 감사 기록의 기준점이 됩니다.

#### 2단계 : 유효 설정 조회와 호스트 실측

검증이 끝났더라도 "YAML에 적힌 내용"과 "호스트가 실제로 막아 주는 수준"은 따로 확인해야 합니다. 먼저 Reader로 병합이 끝난 검토자의 최종 설정을 확인하고, 이어서 `doctor --probe`로 실제 컨테이너에서 L3 격리가 동작하는지 측정합니다.

```sh
plugness --root . --json read effective_config --role reviewer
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

출력에서 가장 먼저 볼 부분은 `measured`와 `required`의 비교입니다. `fence`가 `measured L3 (container)`로 측정되어 `required L3`를 충족(`ok`)했고, 아래 `config` 해시가 1단계 스냅샷과 일치합니다.

이 확인을 통과해야 비로소 L3 격리가 실제로 작동한다는 근거가 생깁니다.

#### 3단계 : 팀 실행

이제 Main만 실행합니다. 구현자와 검토자 세션은 Main이 작업을 위임하는 시점에 Plugness가 자동으로 띄웁니다.

```sh
plugness --root . run main --brief tasks/shipping-fee.yaml --host codex
```

실제 한 번의 실행에서 어떤 일이 순서대로 일어나는지 로그로 보면 앞서 설계한 안전장치가 맞물려 돌아가는 모습이 그대로 드러납니다.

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

이 로그에서 핵심 장면은 세 군데입니다.

- **납품 직전 테스트 조작 차단** : 구현자가 Workcell 안에서 `tests/test_totals.py`를 수정하는 순간에는 작업 공간 내부이므로 허용되지만, 결과를 제출하려 하자 코어의 Output Shield가 `path_not_allowed`로 납품을 막습니다. 구현자가 테스트 변경을 되돌리고 `src/` 수정만 다시 제출한 뒤에야 회귀 테스트(`regression exit 0`)로 넘어갑니다.
- **검사와 수용의 분리** : 회귀 테스트가 통과해도 작업 상태는 바로 `done`이 아니라 `checking (submitted, awaiting acceptance)`에 머뭅니다. Main이 검토자(`shop-412.2`)의 `approve` 판정과 2건의 `unchecked items`까지 확인하고 `accept`를 호출한 뒤에야 비로소 `done`으로 바뀝니다.
- **안전한 정리 순서** : 패치 파일(`workcell.diff`)을 Artifact Store에 해시와 함께 저장한 **다음**에 `.workcells/shop/shop-412.1`을 삭제합니다.

#### 4단계 : 결과 확인

실행이 끝나면 작업 원장(`ledger show`)으로 패치 위치, 시도 횟수, 검사 통과 여부, 비용을 한 번에 확인합니다.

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

검토자의 상세 지적 사항과 확인하지 못한 범위는 `plugness task collect shop-412.2`로 꺼내 볼 수 있습니다. 서연이 받아 보는 것은 "고쳤습니다"라는 말 한마디가 아니라, 같은 작업 ID로 묶인 패치·회귀 검사 결과·검토 근거·미확인 범위입니다.

이 자료를 확인한 뒤 원본 저장소 병합은 서연이 직접 결정합니다.

## 4. 한눈에 보는 사고별 해결 요약

| 사고 | 해결한 구성 | 효과 |
| --- | --- | --- |
| 사고 1 (검토자 임의 수정) | `reviewer`의 `fs: read_only` + L3 격리 | 쓰기 도구 제거 및 OS 수준 차단 |
| 사고 2 (PC별 권한 불일치) | `plugness.yaml` 스냅샷 + 호스트 버전 고정 | 전역 설정 무시, 전 팀원 동일 경계 |
| 사고 3 (작업 공간 충돌) | `workcell: auto` 자동 생성·정리 | 작업별 독립 Workcell, diff 저장 후 삭제 |
| 사고 4 (테스트 기대값 조작) | `code-shield` (`src/**`) + `code-check` | 허용 경로 밖 수정 납품 차단 |
| 사고 5 (프롬프트 조건 누락) | `bugfix` Brief 템플릿 (`required`) | 필수 입력 누락 시 실행 전 차단 |

---

**다음 케이스** : [CS-B 고객 데이터를 다루는 지원 Agent](cs-b-customer-data.md)에서 Input·Output Shield, Private Connector, 사람 승인(Human Attach)을 다룹니다.
