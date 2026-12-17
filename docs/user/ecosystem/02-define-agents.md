# 2. Agent 정의하기

> 언어: [English](../../en/ecosystem/02-define-agents.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/02-define-agents.md)

이 장에서는 "어떤 Agent를, 어디서, 무엇으로 일하게 할 것인가"를 정하는 기능을 다룹니다.

| 기능 | 한 줄 설명 | 설정 위치 |
|---|---|---|
| [Project](#21-project) | 프로젝트 전체의 공통 설정과 상한 | `plugness.yaml` |
| [Agent Domain](#22-agent-domain) | Agent·데이터·기록이 속하는 최상위 경계 | `Project.spec.domains` |
| [Agent Blueprint](#23-agent-blueprint) | Agent 역할의 템플릿 | `.plugness/blueprints/` |
| [Boot Brief](#24-boot-brief) | 이번 작업의 목표·입력·완료 조건 | `.plugness/briefs/`, 작업 파일 |
| [Agent Class](#25-agent-class) | 모델·추론 강도·최대 turn의 묶음 | `Project.spec.classes` |
| [Agent Instance](#26-agent-instance) | Blueprint와 Brief로 시작한 실행 1회 | `plugness run`, 라이브러리 |
| [Workcell](#27-workcell) | Agent마다 분리된 작업 디렉터리 | `Project.spec.workcell`, `Blueprint.spec.fence.fs` |
| [Tool Port](#28-tool-port) | Agent가 쓸 수 있는 도구의 전체 목록 | `Blueprint.spec.tools` |
| [Agent Handle](#29-agent-handle) | 다른 Agent와 사람이 이 Agent를 부르는 고정 이름 | `Blueprint.spec.handle` |

이 장의 예시는 한 프로젝트를 이룹니다. 백엔드 저장소에서 **리드(Main Agent)** 가 이슈를 받아 **구현자**와 **검토자**에게 나눠 맡기는 구성입니다.

## 2.1 Project

`plugness.yaml`에 하나만 둡니다. 모든 Agent에 공통으로 적용되는 값과 어떤 Blueprint도 넘을 수 없는 상한을 정합니다.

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
      codex: {min: 0.175.0}
  approvals: {timeout: 15m}
```

| 필드 | 필수 | 기본값 | 뜻 | 설명 위치 |
|---|---|---|---|---|
| `domains` | ✔ | — | Domain 목록 | [2.2](#22-agent-domain) |
| `default_domain` | | Domain이 하나면 그것 | Domain을 지정하지 않은 호출의 기본값 | [2.2](#22-agent-domain) |
| `classes` | ✔ | — | 이름 붙은 모델 프리셋 | [2.5](#25-agent-class) |
| `workcell` | | `{root: .plugness/state/workcells, mode: auto}` | 작업 디렉터리 위치와 방식 | [2.7](#27-workcell) |
| `requires` | | `{egress: L1}` | 프로젝트 전체의 최소 집행 수준, 호스트 버전 범위 | [3.1](03-boundaries.md#31-집행-수준-l0l3) |
| `limits` | | 없음 | Blueprint가 넘을 수 없는 상한 | [3.7](03-boundaries.md#37-projectlimits-조직의-바닥선) |
| `approvals` | | `{timeout: 15m, grant_ttl: 10m, notify: stdout}` | 승인 요청의 시한과 알림 | [7.5](07-intervene-live.md#75-human-attach) |
| `control` | | 다섯 명령 모두, 발행자 `operator` | 실행 중 개입 명령의 허용 범위 | [7.4](07-intervene-live.md#74-agent-control) |
| `backends` | | 로컬 구현 | 외부 인프라 어댑터 | [6.8](06-run-many-agents.md#68-backend) |
| `retention` | | Trail·Ledger 365일, 세션 30일, payload `redacted` | 기록 보관 기간 | [8.5](08-audit-and-recover.md#85-보관-기간) |
| `hooks` | | `{timeout: 2s, observe_fail_open: false}` | 호스트 hook의 시한 | — |
| `include` | | — | 종류별 폴더 밖의 설정 파일 | [1.2](01-getting-started.md#12-프로젝트의-파일-배치) |

**실행 중 변경:** Project의 대부분은 불변(P4)입니다. 예외는 Class의 모델·effort(승인, P2), Class의 `max_turns`(축소만, P2), 승인 시한(자유, P1)입니다.

## 2.2 Agent Domain

**Domain은 Agent, 도구, 데이터, 기록이 속하는 최상위 경계입니다.** Domain이 다르면 서로의 데이터와 Agent에 접근할 수 없습니다.

**언제 나누나요.** 팀, 고객사, 제품처럼 데이터가 섞이면 안 되는 단위마다 나눕니다. 한 팀이 쓰는 작은 프로젝트라면 Domain 하나로 충분합니다.

```yaml
# plugness.yaml (일부)
spec:
  domains:
    - {id: payments, paths: [teams/payments]}
    - {id: support,  paths: [teams/support]}
```

```yaml
# Blueprint (일부)
spec:
  domains: [payments]
  handle: settlement@payments
```

**동작.**

- 세션은 Domain ID 없이 시작하지 않습니다. CLI는 `--domain ID`로 지정하며 생략 시 프로젝트 기본 Domain을 해석합니다. Node는 `Plugness.open(root, {domain, executable})` 또는 `{domain, endpoint, tokenPath}`로 연결합니다. Node의 자체 실행 경로는 `domain` 생략 시 `default` 문자열을 넘기므로 프로젝트 Domain을 명시하세요.
- Workcell, Trail 레코드, Ledger 행, 산출물 키, Live Config 파일에 모두 Domain ID가 붙습니다. Domain 없이 쓰려는 저장은 저장 계층이 거부합니다(PLG-9022).
- 판정 엔진은 모든 판정에서 **"요청 Domain = 대상 Domain"을 가장 먼저** 검사합니다. 다르면 다른 규칙을 보기 전에 거부합니다(PLG-9009).
- Connector도 Domain에 속합니다. 선언 파일이 한 Domain의 `paths` 안에 있으면 그 Domain의 Agent만 쓸 수 있습니다. 어느 Domain의 `paths`에도 속하지 않는 Connector는 공용입니다.
- Domain 사이의 교류는 Agent Hub의 라우팅 표에 `cross_domain: true`로 명시한 경로만 허용됩니다([6.5](06-run-many-agents.md#65-agent-hub)).

**규칙.**

- `paths`는 Domain에 속한 저장소 경로입니다. 기본값은 `["."]`입니다. 두 Domain의 경로가 겹치면 오류(PLG-6011)가 발생합니다.

**실행 중 변경:** 불변.

## 2.3 Agent Blueprint

**Blueprint는 Agent 역할의 템플릿입니다.** 목적, 지시문, 모델 등급, 도구, 경계, 규칙, 완료 조건을 담습니다. Blueprint는 "어떤 Agent인가"를 정하고, "이번에 무엇을 하는가"는 [Boot Brief](#24-boot-brief)가 정합니다.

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

### 필드 지도

| 묶음 | 필드 | 기본값 | 다루는 장 |
|---|---|---|---|
| 정체성 | `purpose`, `instructions`, `handle`, `domains` | — | 이 장 |
| 능력 | `class` | `standard` | [2.5](#25-agent-class) |
| 도구 | `tools`, `secrets` | — | [2.8](#28-tool-port), [3.6](03-boundaries.md#36-credential-broker) |
| 경계 | `fence`, `web`, `egress`, `requires`, `on_unavailable` | `fence: {fs: workcell, net: off, shell: off}`, `web: off`, `on_unavailable: reject_assignment` | [3장](03-boundaries.md), [4장](04-connect-outside.md) |
| 판정 | `policy`, `shield` | `shield: [shield-basic]` | [3장](03-boundaries.md) |
| 정보 | `knowledge`, `cache`, `shared` | — | [4장](04-connect-outside.md), [5.8](05-delegate-and-collect.md#58-shared-workspace) |
| 협업 | `delegate`, `links` | `delegate: []`, `links: {allow: [], max_depth: 2}` | [5.1](05-delegate-and-collect.md#51-dispatch-table), [6.4](06-run-many-agents.md#64-agent-link) |
| 결과 | `check`, `budget` | — | [5.3](05-delegate-and-collect.md#53-output-check), [6.6](06-run-many-agents.md#66-budget-guard) |

### 지시문 작성

- `instructions`에는 역할의 행동 원칙을 적습니다. 이번 작업의 세부 사항(이슈 번호, 기준 커밋)은 Brief에 적습니다.
- 긴 지시문은 `instructions: file://prompts/implementer.md`로 분리할 수 있습니다. 프로젝트 루트 안의 파일만 읽습니다.
- 시간, 난수, 세션 ID처럼 실행마다 바뀌는 값을 지시문에 넣지 마세요. 고정 부분이 바뀌면 prompt cache가 깨집니다(PLG-6030).
- **금지 문장은 통제가 아닙니다.** "테스트를 고치지 마라"는 모델에게 주는 안내일 뿐입니다. 실제로 막으려면 Output Shield의 `allowed_paths`나 Policy를 사용하세요.

### 동작

- 세션이 시작되면 Blueprint와 병합 결과의 해시가 Run Fingerprint에 기록됩니다. 이 해시가 세션의 정체성입니다.
- Claude Code에서는 설정 로드 범위를 명시해 사용자 로컬 설정을 막습니다. Codex에서는 세션 전용 `config.toml`과 `AGENTS.md`를 생성합니다. 사용자 전역 설정은 쓰지 않습니다.
- 재개(resume) 시 Blueprint 해시를 다시 계산해서 다르면 재개를 거부합니다(PLG-9067).

**실행 중 변경:** Blueprint 자체는 불변입니다. 실행 중 바꿀 수 있는 것은 `class`(승인), `web: on → off`·`delegate`·`links`(축소만)뿐입니다.

## 2.4 Boot Brief

**Brief는 세션을 시작할 때 한 번 주입되는 작업 정보입니다.** 목표, 입력, 수용 기준을 고정된 형태로 담습니다. Main Agent가 Sub-agent에게 일을 맡길 때 쓰는 "위임 계약"이 Brief로 렌더링됩니다.

**왜 따로 두나요.** 대화로 준 작업 조건은 컨텍스트 압축 때 사라질 수 있습니다. Brief는 파일과 세션 기록에 남고, 압축 뒤에도 다시 주입됩니다([5.6](05-delegate-and-collect.md#56-working-context)).

### 템플릿과 값

Brief는 두 종류로 씁니다. **템플릿**은 형식을, **작업 파일**은 이번 값을 담습니다.

```yaml
# .plugness/briefs/bugfix.yaml — 템플릿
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
# tasks/shipping-fee.yaml — 이번 작업의 값
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: shipping-fee}
spec:
  from: bugfix
  values:
    task_id: shop-412
    issue: "상품 세 개 주문 시 배송비가 세 번 청구됨"
    goal: Charge the shipping fee once per order.
    base_commit: 3f9c2e1
    done_criteria: [All regression tests pass, Only src files change]
```

```sh
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

| 필드 | 뜻 |
|---|---|
| `template` | 변수 자리(`{{이름}}`)가 있는 본문. `{{#each}}`로 목록을 펼칩니다 |
| `required` / `optional` | 필수·선택 변수. 필수 변수가 없으면 세션을 시작하지 않습니다 |
| `types` | 변수의 형(`list` 등) |
| `from` | 작업 파일이 쓰는 템플릿 이름 |
| `values` | 이번 작업의 변수 값 |
| `references` | 함께 넘길 참조 자료 |

**규칙.**

- `task_id`, `goal`, `done_criteria`, `base_commit`은 위임 계약의 핵심 필드입니다. 템플릿의 `required`에 넣으세요.
- 템플릿에 쓴 변수를 `required`·`optional`에 선언하지 않으면 오류(PLG-6017)가 발생합니다.
- 렌더링 결과는 세션 기록과 `.plugness/state/`의 세션 파일에 저장됩니다. 나중에 "이 Agent가 받은 정확한 지시"를 확인할 수 있습니다.

**실행 중 변경:** 불변. 목표를 바꾸려면 새 세션을 시작하세요. 실행 중 추가 지시는 Brief를 고치지 않고 Steering으로 붙입니다([7.4](07-intervene-live.md#74-agent-control)).

## 2.5 Agent Class

**Class는 모델, 추론 강도, 최대 turn 수를 묶은 이름 있는 프리셋입니다.** Blueprint는 모델 이름을 직접 쓰지 않고 Class 이름을 씁니다.

```yaml
# plugness.yaml (일부)
spec:
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    strong:   {model: gpt-6.2-sol, effort: high, max_turns: 30}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
```

**왜 Class로 묶나요.**

- 모델을 바꿀 때 Blueprint를 하나하나 고치지 않아도 됩니다.
- 비용과 능력의 등급이 이름으로 드러나므로 "이 작업은 `strong`이 필요하다"고 명확히 말할 수 있습니다.
- 실행 중 등급 상향에 승인 절차를 걸 수 있습니다.

**동작.**

- `max_turns`는 호스트 SDK의 옵션과 별도로 Plugness가 직접 셉니다. 상한에 닿으면 다음 turn을 시작하지 않습니다.
- Budget을 쓰는 Blueprint의 Class 모델이 Budget 단가표에 없으면 오류(PLG-6016)가 발생합니다. 단가를 모르는 모델은 비용을 계산할 수 없기 때문입니다.

**실행 중 변경.**

| 항목 | 등급 | 시점 | 방법 |
|---|---|---|---|
| 모델, `effort` | 승인 | P2 | `plugness control change-class SESSION strong` → 승인 |
| `max_turns` | 축소만 | P2 | Live Config |

## 2.6 Agent Instance

**Instance는 Blueprint와 Brief로 시작한 실제 실행 1회입니다.** Main Agent와 Sub-agent는 모두 Instance이며, 역할의 차이는 Plugness가 제공하는 도구에서 생깁니다([2.8](#28-tool-port)).

**시작 방법.**

```sh
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

```ts
import { Plugness } from "plugness";

const plugness = await Plugness.open(".", {
  domain: "shop", executable: process.env.PLUGNESS_EXECUTABLE,
}); // 사용할 bundle 실행 파일의 절대 경로를 설정합니다.
const session = await plugness.run({
  blueprint: "implementer",
  brief: { from: "bugfix", values: { task_id: "shop-412", /* ... */ } },
  host: "codex",
});
```

`run()`은 세션이 시작되면 바로 돌아옵니다. 결과가 나올 때까지 기다리지 않습니다. `executable`을 생략하면 패키지에 든 실행 파일을 씁니다. 기존 데몬에 연결할 때는 `executable` 대신 `endpoint`와 `tokenPath`를 명시하세요. 라이브러리 사용이 끝나면 `await plugness.close()`로 연결을 정리합니다. 중단된 세션은 `plugness run --resume`이나 `plugness.resume()`으로 이어 갑니다([8.6](08-audit-and-recover.md#86-중단에서-이어가기)).

**시작할 때 Plugness가 하는 일.**

1. Domain, Blueprint, Brief, 스냅샷을 확인합니다.
2. 호스트의 집행 수준을 측정하고 Blueprint의 `requires`와 비교합니다. 낮으면 시작하지 않습니다.
3. Run Fingerprint를 계산해 기록합니다([8.2](08-audit-and-recover.md#82-run-fingerprint)).
4. Ledger에서 작업을 claim하고 Workcell을 만듭니다.
5. 실제로 로드된 도구 목록을 Blueprint와 비교합니다. 다르면 중단합니다.
6. Brief를 주입하고 turn 루프를 시작합니다.

**Instance는 결정론적이지 않습니다.** 같은 입력에도 모델의 출력은 다릅니다. Plugness가 고정하는 것은 입력(Fingerprint), 경계(Fence, Policy), 검사(Output Check)입니다. 보장하는 것은 "항상 같은 결과"가 아니라 "항상 같은 경계 안의 결과"입니다.

**실행 중 변경:** 실행 상태는 Agent Control로만 바꿉니다([7.4](07-intervene-live.md#74-agent-control)).

## 2.7 Workcell

**Workcell은 Agent 하나가 파일을 읽고 쓰는 전용 작업 디렉터리입니다.** 여러 Agent가 같은 저장소에서 동시에 일해도 파일 변경이 섞이지 않습니다.

```yaml
# plugness.yaml (일부)
spec:
  workcell: {root: .workcells, mode: auto}
```

```yaml
# Blueprint (일부)
spec:
  fence: {fs: workcell}
```

**동작.**

- 경로는 `{root}/{domain}/{task_id}`로 고정됩니다. 프로젝트 안의 `root`는 `.gitignore`에 넣으세요.
- `mode: auto`는 대상이 git 저장소면 git worktree를, 아니면 디렉터리 복사를 씁니다. 사용한 방식은 Run Fingerprint에 기록됩니다. `mode: worktree`와 `mode: copy`로 직접 고를 수도 있습니다. git worktree에는 git 2.45.1 이상이 필요합니다.
- `copy`는 프로젝트 폴더의 현재 파일을 복사합니다. `.git`, `.plugness/state`, `.plugness/generated/bin`은 복사하지 않고 `.gitignore`에 걸린 파일은 복사합니다. 전체가 64 MiB를 넘거나 240자보다 긴 경로가 있으면 세션을 시작하지 않고 이유를 알려 줍니다. 복사본에는 체크포인트용 저장소만 있으므로 `git log`에 이전 이력이 보이지 않습니다. 세션이 시작할 때의 파일이 첫 커밋이고 단계가 끝날 때마다 커밋이 늘어나므로, `git status`와 `git diff`는 마지막 커밋 뒤에 바뀐 것만 보여 줍니다.
- 기준 커밋은 Brief의 `base_commit`에서 받습니다.
- 세션이 끝나면 **diff를 Artifact Store에 저장한 다음** Workcell을 지웁니다. 순서가 고정이므로 결과물이 정리 과정에서 사라지지 않습니다. 저장에 실패하면 지우지 않습니다(PLG-9063).

**`fence.fs`와의 관계.**

| `fence.fs` | 뜻 |
|---|---|
| `workcell` (기본) | 자기 Workcell 안에서만 읽고 씁니다 |
| `read_only` | 쓰기 도구를 쓸 수 없습니다. 쓰기 도구를 `tools`에 넣으면 오류(PLG-6001)가 발생합니다 |
| `paths` | `fence.paths`에 적은 경로만 허용합니다. 프로젝트 루트나 공유 경로 밖은 오류(PLG-6026)입니다 |

**실행 중 변경:** 불변. 경로와 기준 커밋 모두 해당합니다.

> **주의.** 실행 중인 Workcell, SQLite DB, 잠금 파일을 수동으로 지우지 마세요. 강제 종료 뒤 복구는 [8.6](08-audit-and-recover.md#86-중단에서-이어가기)을 따르세요.

## 2.8 Tool Port

**Tool Port는 Agent가 외부와 상호작용하는 유일한 접점입니다.** 여기 없는 기능은 쓸 수 없습니다.

```yaml
spec:
  tools: [Read, apply_patch, orders.get_order]
```

### 쓸 수 있는 이름

| 종류 | 형식 | 예 |
|---|---|---|
| 호스트 내장 도구 | 호스트의 도구 이름 | Claude Code: `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, `NotebookEdit` / Codex: `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `PowerShell`, `cmd`, `WebFetch` |
| Connector 도구 | `<connector>.<tool>` | `orders.get_order`, `devtools.run_tests` |

- 와일드카드는 쓸 수 없습니다(PLG-6002). 도구를 하나씩 적으세요.
- `validate`는 모든 호스트 도구의 합집합으로 이름을 검사합니다. `plan`과 `apply`는 선택한 호스트의 목록으로 다시 검사합니다. 예를 들어 `Bash`는 Claude Code에는 있지만 Codex에는 없습니다.
- 셸 도구(`Bash`, `PowerShell`, `cmd`)를 넣으려면 `fence.shell`을 켜야 합니다(PLG-6012). 인자 단위 통제가 필요하면 셸 대신 Command Connector로 필요한 명령만 노출하세요([4.3](04-connect-outside.md#43-private-connector)).

### Plugness가 자동으로 주는 도구

`plugness_`로 시작하는 도구는 `tools`에 적지 않습니다. 역할과 설정에 따라 Plugness가 자동으로 붙이며, 직접 적으면 오류가 발생합니다.

| 도구 | 받는 Agent | 조건 | 하는 일 |
|---|---|---|---|
| `plugness_read` | 모두 | 항상 | Reader로 설정 조회 |
| `plugness_status` | 모두 | 항상 | 자기 작업 상태 조회 |
| `plugness_hub_send` | 모두 | 항상 | Hub로 메시지 전송 |
| `plugness_report_done` | Sub-agent | 작업에 묶인 세션 | 완료 보고 → Output Check 시작 |
| `plugness_knowledge_search` | 모두 | `knowledge` 설정 | 사내 지식 검색 |
| `plugness_note_append` | 모두 | `shared` 설정 | 공유 노트에 추가 |
| `plugness_delegate` | Main Agent | `delegate` 표가 있음 | 하위 작업 위임 |
| `plugness_collect` | Main Agent | 〃 | 결과 수집 |
| `plugness_accept` | Main Agent | 〃 | 결과 수용 |
| `plugness_request_changes` | Main Agent | 〃 | 수정 요청 |
| `plugness_cancel` | Main Agent | 〃 | 하위 작업 취소 |
| `plugness_control` | Main Agent | 〃 | 하위 세션 정지·재개·지시([7.4](07-intervene-live.md#74-agent-control)) |
| `plugness_link` | 모두 | `links.allow`가 있음 | 다른 Agent를 불러 답을 받음([6.4](06-run-many-agents.md#64-agent-link)) |

**동작.**

- 세션 시작 직후 호스트에 실제로 로드된 도구 목록을 계산된 목록과 비교합니다. 다르면 세션을 중단합니다.
- `Project.spec.limits.tools`가 있으면 Blueprint와 위임 표의 도구는 그 안에 있어야 합니다(PLG-5101).
- Tool Port에 없는 도구 호출은 PLG-9016으로 거부됩니다.

**실행 중 변경:** 도구 목록은 불변입니다. 특정 도구를 실행 중에 끄려면 Action Policy를 좁히세요([3.3](03-boundaries.md#33-action-policy)).

## 2.9 Agent Handle

**Handle은 다른 Agent, 사람, 외부 시스템이 이 Agent를 부르는 고정 이름입니다.** 형식은 `이름@domain`입니다.

```yaml
spec:
  handle: reviewer@shop
```

**왜 필요한가요.** 세션 ID는 재시작할 때마다 바뀝니다. 다른 Agent가 세션 ID로 연락하면 재시작 뒤 연락이 끊깁니다. Handle은 바뀌지 않고, Handle이 가리키는 세션만 바뀝니다.

**동작.**

- Handle과 현재 세션의 대응은 Ledger에 저장됩니다. 갱신은 compare-and-set 방식이며, 두 프로세스가 동시에 바꾸려 하면 하나만 성공합니다(재시도 상한 초과 시 PLG-9024).
- 같은 Handle을 두 Blueprint가 쓰거나, Handle의 Domain이 Blueprint의 `domains`에 없으면 오류(PLG-6015)가 발생합니다.
- 활성 세션이 이미 있는 Handle에 다른 세션을 붙이려 하면 거부됩니다(PLG-9025). 없는 Handle로 보낸 메시지는 PLG-9026입니다.

**실행 중 변경:** 불변. 세션 교체 때 바뀌는 대응 관계는 설정이 아니라 Ledger 데이터입니다.
