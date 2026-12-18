# 2. Agent 정의하기

> 언어 : [English](../../en/ecosystem/02-define-agents.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/02-define-agents.md)

이 장에서는 어떤 Agent를, 어디서, 어떤 도구로 일하게 할지 정하는 아홉 가지 핵심 요소를 다룹니다. `plugness.yaml`의 Project가 전체 경계와 모델 프리셋, 작업 디렉터리 정책을 선언하면, 역할 템플릿인 Blueprint와 작업 조건인 Boot Brief가 만나 실제 세션인 Agent Instance를 시작합니다.

```mermaid
flowchart TD
    PJ["Project (plugness.yaml)"] --> DM["Agent Domain (최상위 경계)"]
    PJ --> CL["Agent Class (모델·effort·max_turns)"]
    PJ --> WC_CFG["Workcell 설정 (root·mode)"]
    BP["Agent Blueprint (역할 템플릿)"] --> INST["Agent Instance (실행 1회)"]
    BR["Boot Brief (작업 목표·입력)"] --> INST
    CL --> BP
    DM --> BP
    INST --> WC["Workcell (전용 작업 디렉터리)"]
    INST --> TP["Tool Port (허용 도구 목록)"]
    INST --> HD["Agent Handle (이름@domain)"]
```

이 장의 예시는 백엔드 저장소에서 Main Agent인 **리드**가 이슈를 받아 **구현자**와 **검토자**에게 나눠 맡기는 하나의 프로젝트 구성입니다.

## 2.1 Project

`plugness.yaml`에 하나만 둡니다. 모든 Agent에 공통으로 적용되는 기본값과 어떤 Blueprint도 넘을 수 없는 조직 상한을 정합니다.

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

Project 스펙의 주요 설정은 기본 구조와 운영 제어 두 묶음으로 나뉩니다.

- 기본 구조 및 경계
  - `domains` (필수) : 최상위 격리 경계 목록입니다. `default_domain`을 생략하면 Domain이 하나일 때 자동으로 그 Domain이 됩니다.
  - `classes` (필수) : 이름 붙은 모델 프리셋 목록입니다.
  - `workcell` : 작업 디렉터리 위치와 생성 방식입니다. 기본값은 `{root: .plugness/state/workcells, mode: auto}`입니다.
  - `requires`와 `limits` : 프로젝트 전체의 최소 집행 수준과 호스트 버전 범위(`requires`, 기본값 `{egress: L1}`), 그리고 Blueprint가 넘을 수 없는 조직 상한(`limits`, 기본값 비어 있음)을 정합니다.
  - `include` : 종류별 폴더 밖에 둔 설정 파일을 추가로 불러옵니다.
- 운영 및 생명주기 제어
  - `approvals` : 승인 요청의 시한과 알림을 정합니다. 기본값은 `{timeout: 15m, grant_ttl: 10m, notify: stdout}`입니다.
  - `control` : 실행 중 개입 명령의 허용 범위를 정합니다. 기본값은 다섯 명령 모두 허용, 발행자 `operator`입니다.
  - `backends` : 외부 인프라 어댑터를 연결합니다. 기본값은 로컬 구현입니다.
  - `retention` : 기록 보관 기간입니다. 기본값은 Trail·Ledger 365일, 세션 30일, payload `redacted`입니다.
  - `hooks` : 호스트 hook의 시한을 정합니다. 기본값은 `{timeout: 2s, observe_fail_open: false}`입니다.

**실행 중 변경** : Project의 대부분은 불변(P4)입니다. 예외는 Class의 모델·`effort`(승인, P2), Class의 `max_turns`(축소만, P2), 승인 시한(자유, P1)입니다.

## 2.2 Agent Domain

**Domain은 Agent, 도구, 데이터, 기록이 속하는 최상위 경계입니다.** Domain이 다르면 서로의 데이터와 Agent에 접근할 수 없습니다. 팀, 고객사, 제품처럼 데이터가 섞이면 안 되는 단위마다 Domain을 나누며, 한 팀이 쓰는 작은 프로젝트라면 Domain 하나로 충분합니다.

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

세션은 Domain ID 없이 시작하지 않습니다. CLI는 `--domain ID`로 지정하며 생략 시 프로젝트 기본 Domain을 해석합니다.

Node SDK는 `Plugness.open(root, {domain, executable})` 또는 `{domain, endpoint, tokenPath}`로 연결하되, 자체 실행 경로에서 `domain`을 생략하면 `default` 문자열을 넘기므로 프로젝트 Domain을 명시해야 합니다.

Workcell, Trail 레코드, Ledger 행, 산출물 키, Live Config 파일에는 모두 Domain ID가 붙으며 Domain 없이 쓰려는 저장은 저장 계층이 `PLG-9022` 오류로 거부합니다.

판정 엔진은 모든 판정에서 **"요청 Domain = 대상 Domain"을 가장 먼저** 검사하고, 다르면 다른 규칙을 보기 전에 `PLG-9009` 오류로 즉시 거부합니다.

Connector도 선언 파일이 한 Domain의 `paths` 안에 있으면 그 Domain의 Agent만 쓸 수 있고, 어느 Domain의 `paths`에도 속하지 않는 Connector는 공용이 됩니다.

Domain 사이의 교류는 Agent Hub의 라우팅 표에 `cross_domain: true`로 명시한 경로만 허용되며, 두 Domain의 `paths`(기본값 `["."]`)가 겹치면 `PLG-6011` 오류가 발생합니다.

**실행 중 변경** : 불변.

## 2.3 Agent Blueprint

**Blueprint는 Agent 역할의 템플릿입니다.** 목적, 지시문, 모델 등급, 도구, 경계, 규칙, 완료 조건을 담습니다. Blueprint는 "어떤 Agent인가"를 정하고, "이번에 무엇을 하는가"는 Boot Brief가 정합니다.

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

이 Blueprint는 뒤에서 만드는 리소스 세 개를 참조합니다. `code-policy`와 `code-shield`는 [3장](03-boundaries.md), `code-check`는 [5장](05-delegate-and-collect.md)에 있습니다. 세 파일을 만들기 전에는 `validate`와 `run`이 `PLG-4001` 오류로 멈춥니다.

### 필드 지도

| 묶음 | 필드 | 기본값 |
|---|---|---|
| 정체성·능력 | `purpose`, `instructions`, `handle`, `domains`, `class` | `class: standard` |
| 도구·비밀 | `tools`, `secrets` | 없음 |
| 경계 | `fence`, `web`, `egress`, `requires`, `on_unavailable` | `fence: {fs: workcell, net: off, shell: off}`, `web: off`, `on_unavailable: reject_assignment` |
| 판정 | `policy`, `shield` | `shield: [shield-basic]` |
| 정보·결과 | `knowledge`, `cache`, `shared`, `check`, `budget` | 없음 |
| 협업 | `delegate`, `links` | `delegate: []`, `links: {allow: [], max_depth: 2}` |

### 지시문 작성과 동작

`instructions`에는 역할의 행동 원칙만 적고, 이슈 번호나 기준 커밋 같은 이번 작업의 세부 사항은 Brief에 적습니다. 긴 지시문은 `instructions: file://prompts/implementer.md`처럼 프로젝트 루트 안의 별도 파일로 분리할 수 있습니다.

시간, 난수, 세션 ID처럼 실행마다 바뀌는 값을 지시문에 넣으면 고정 접두부가 바뀌어 prompt cache가 깨집니다. 시각이 붙은 날짜, UUID, Plugness 세션 ID가 들어 있으면 `validate`가 `PLG-6030` 오류로 멈춥니다. 또한 "테스트를 고치지 마라" 같은 금지 문장은 모델에게 주는 안내일 뿐 통제가 아니므로, 실제로 막으려면 Output Shield의 `allowed_paths`나 Policy를 사용해야 합니다.

세션이 시작되면 Blueprint와 병합 결과의 해시가 Run Fingerprint에 기록되어 세션의 정체성이 됩니다.

Claude Code에서는 설정 로드 범위를 제한해 사용자 로컬 설정을 막고, Codex에서는 세션 전용 `config.toml`과 `AGENTS.md`를 생성하므로 사용자 전역 설정은 쓰지 않습니다.

중단된 세션을 재개할 때는 Blueprint 해시를 다시 계산해 다르면 `PLG-9067` 오류로 재개를 거부합니다.

**실행 중 변경** : Blueprint 자체는 불변입니다. 실행 중 바꿀 수 있는 것은 `class`(승인), `web: on → off`·`delegate`·`links`(축소만)뿐입니다.

## 2.4 Boot Brief

**Brief는 세션을 시작할 때 한 번 주입되는 작업 정보입니다.** 목표, 입력, 수용 기준을 고정된 형태로 담으며, Main Agent가 Sub-agent에게 일을 맡길 때 쓰는 위임 계약이 Brief로 렌더링됩니다. 대화로 준 작업 조건은 컨텍스트 압축 때 사라질 수 있지만, Brief는 파일과 세션 기록에 남고 압축 뒤에도 다시 주입됩니다.

### 템플릿과 값

Brief는 형식을 정하는 **템플릿**과 이번 작업의 값을 채우는 **작업 파일** 두 종류로 씁니다.

```yaml
# .plugness/briefs/bugfix.yaml (템플릿)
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
# tasks/shipping-fee.yaml (이번 작업의 값)
apiVersion: plugness/v1alpha1
kind: Brief
metadata: {name: shipping-fee}
spec:
  from: bugfix
  values:
    task_id: shop-412
    issue: "상품 세 개 주문 시 배송비가 세 번 청구됨"
    goal: Charge the shipping fee once per order.
    base_commit: 3f9c2e1d8b7a6c5e4f3021a9b8c7d6e5f4a3b2c1  # 40자 전체 해시 (git rev-parse HEAD)
    done_criteria: [All regression tests pass, Only src files change]
```

```sh
plugness run implementer --brief tasks/shipping-fee.yaml --host codex
```

템플릿에서는 `template`에 `{{이름}}` 자리표시자와 `{{#each}}` 목록 전개를 사용해 본문을 작성하고, `required`·`optional`로 필수·선택 변수를, `types`로 `list` 같은 변수 형을 선언합니다.

작업 파일에서는 `from`으로 템플릿 이름을 가리키고 `values`에 값을 채우며, 함께 넘길 참조 자료가 있으면 `references`에 적습니다. 필수 변수가 하나라도 빠지면 세션을 시작하지 않습니다.

`task_id`, `goal`, `done_criteria`, `base_commit`은 위임 계약의 핵심 필드이므로 템플릿의 `required`에 넣는 것이 좋습니다.

템플릿 본문에 쓴 변수를 `required`나 `optional`에 선언하지 않으면 `PLG-6017` 오류가 발생합니다.

렌더링이 끝난 결과는 세션 기록과 `.plugness/state/`의 세션 파일에 저장되므로 나중에 Agent가 받은 정확한 지시를 그대로 확인할 수 있습니다.

**실행 중 변경** : 불변. 목표를 바꾸려면 새 세션을 시작하세요. 실행 중 추가 지시는 Brief를 고치지 않고 7장의 Agent Control Steering으로 붙입니다.

## 2.5 Agent Class

**Class는 모델, 추론 강도, 최대 turn 수를 묶은 이름 있는 프리셋입니다.** Blueprint는 모델 이름을 직접 쓰지 않고 Class 이름을 참조합니다.

```yaml
# plugness.yaml (일부)
spec:
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 8}
    strong:   {model: gpt-6.2-sol, effort: high, max_turns: 30}
    lead:     {model: gpt-6.2-sol, effort: high, max_turns: 20}
```

Class로 묶어 두면 모델을 교체할 때 Blueprint를 하나하나 고치지 않아도 되고, 비용과 능력의 등급이 이름으로 명확히 드러납니다. 또한 실행 중 상위 등급으로 올릴 때 승인 절차를 걸 수 있습니다.

`max_turns`는 호스트 SDK의 옵션과 별도로 Plugness가 직접 세며, 상한에 닿으면 다음 turn을 시작하지 않습니다. Budget을 쓰는 Blueprint의 Class 모델이 Budget 단가표에 없으면 비용을 계산할 수 없으므로 `PLG-6016` 오류가 발생합니다.

**실행 중 변경** : 모델과 `effort`는 승인 등급(P2)으로 `plugness control change-class SESSION strong` 요청 후 승인을 거쳐 바꿉니다. `max_turns`는 축소만 등급(P2)으로 Live Config를 통해 줄일 수 있습니다.

## 2.6 Agent Instance

**Instance는 Blueprint와 Brief로 시작한 실제 실행 1회입니다.** Main Agent와 Sub-agent는 모두 Instance이며, 역할의 차이는 Plugness가 제공하는 도구에서 생깁니다.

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

`run()`은 세션이 시작되면 결과를 기다리지 않고 즉시 돌아옵니다. `executable`을 생략하면 패키지에 든 실행 파일을 쓰며, 기존 데몬에 연결할 때는 `executable` 대신 `endpoint`와 `tokenPath`를 명시합니다.

라이브러리 사용이 끝나면 `await plugness.close()`로 연결을 정리하고, 중단된 세션은 `plugness run --resume`이나 `plugness.resume()`으로 이어 갑니다.

세션을 시작할 때 Plugness는 여섯 단계를 순서대로 거쳐 안전성을 검증한 뒤에야 turn 루프에 들어갑니다.

```mermaid
flowchart LR
    S1["1. 스냅샷·Brief 확인"] --> S2["2. 호스트 실측 vs requires"]
    S2 --> S3["3. Run Fingerprint 기록"]
    S3 --> S4["4. Ledger claim·Workcell 생성"]
    S4 --> S5["5. 실제 로드된 도구 대조"]
    S5 --> S6["6. Brief 주입·turn 시작"]
```

실측한 호스트 집행 수준이 Blueprint의 `requires`보다 낮으면 세션을 시작하지 않으며, 호스트에 실제로 로드된 도구 목록이 Blueprint 계산 결과와 다르면 즉시 중단합니다.

**Instance는 결정론적이지 않으므로** 같은 입력에도 모델의 출력은 달라집니다. Plugness가 보장하는 것은 "항상 같은 결과"가 아니라 "항상 같은 경계 안의 결과"입니다.

**실행 중 변경** : 실행 상태는 Agent Control로만 바꿉니다.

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

Workcell 경로는 `{root}/{domain}/{task_id}`로 고정되므로, 프로젝트 안에 `root`를 둔다면 `.gitignore`에 추가하세요.

`mode: auto`는 대상이 Git 저장소면 `git worktree`(Git 2.45.1 이상 필요)를, 아니면 디렉터리 복사를 선택하고 실제 사용한 방식을 Run Fingerprint에 기록합니다.

`mode: worktree`나 `mode: copy`로 직접 지정할 수도 있습니다.

`copy` 모드는 프로젝트 폴더의 현재 파일을 복사하되 `.git`, `.plugness/state`, `.plugness/generated/bin`은 제외하고 `.gitignore`에 걸린 파일은 포함합니다. 전체 크기가 64 MiB를 넘거나 240자보다 긴 경로가 있으면 세션을 시작하지 않고 이유를 알려 줍니다.

복사본에는 체크포인트용 저장소만 있으므로 `git log`에 이전 이력이 보이지 않습니다. 세션 시작 시점의 파일이 첫 커밋이 되고 단계마다 커밋이 늘어 `git status`와 `git diff`는 마지막 커밋 뒤에 바뀐 것만 보여 줍니다.

기준 커밋은 Brief의 `base_commit`에서 받습니다. 세션이 끝나면 **diff를 Artifact Store에 먼저 저장한 다음** Workcell을 지우며, 저장에 실패하면 `PLG-9063` 오류를 남기고 Workcell을 지우지 않습니다.

파일 시스템 접근 범위는 `fence.fs`로 결정합니다.

- `workcell` (기본값) : 자기 Workcell 안에서만 읽고 씁니다.
- `read_only` : 쓰기 도구를 금지하며, `tools`에 쓰기 도구가 들어 있으면 `PLG-6001` 오류가 발생합니다.
- `paths` : `fence.paths`에 적은 경로만 허용하며, 프로젝트 루트나 공유 경로 밖을 적으면 `PLG-6026` 오류가 발생합니다.

**실행 중 변경** : 불변. 경로와 기준 커밋 모두 해당합니다.

> **주의.** 실행 중인 Workcell, SQLite DB, 잠금 파일을 수동으로 지우지 마세요. 강제 종료 뒤 복구 절차는 [8.6 중단에서 이어가기](08-audit-and-recover.md#86-중단에서-이어가기)를 따르세요.

## 2.8 Tool Port

**Tool Port는 Agent가 외부와 상호작용하는 유일한 접점입니다.** 여기 없는 기능은 쓸 수 없습니다.

```yaml
spec:
  tools: [Read, apply_patch, orders.get_order]
```

`tools`에는 호스트 내장 도구 이름과 `<connector>.<tool>` 형식의 Connector 도구(`orders.get_order`, `devtools.run_tests` 등)만 적을 수 있습니다.

- 호스트별 내장 도구 목록
  - **Claude Code** : `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, `NotebookEdit`
  - **Codex** : `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `PowerShell`, `cmd`, `WebFetch`
- 검증과 안전 규칙
  - 와일드카드는 허용되지 않으며 사용하면 `PLG-6002` 오류가 발생합니다. 도구는 하나씩 명시하세요.
  - `validate`는 모든 호스트의 합집합으로 검사하고, `plan`과 `apply`는 선택한 호스트 목록으로 다시 검사합니다.
  - 셸 도구(`Bash`, `PowerShell`, `cmd`)를 넣으려면 `fence.shell`을 켜야 하며 어기면 `PLG-6012` 오류가 발생합니다. 인자 단위 통제가 필요하면 셸 대신 Command Connector로 필요한 명령만 노출하는 편이 안전합니다.

### Plugness가 자동으로 주는 도구

`plugness_`로 시작하는 도구는 `tools`에 적지 않습니다. 역할과 설정에 따라 Plugness가 자동으로 붙이며, 직접 적으면 오류가 발생합니다.

| 도구 | 제공 조건 | 역할 |
|---|---|---|
| `plugness_read` | 모든 Agent (항상) | Reader로 설정 조회 |
| `plugness_status` | 모든 Agent (항상) | 자기 작업 상태 조회 |
| `plugness_hub_send` | 모든 Agent (항상) | Hub로 메시지 전송 |
| `plugness_report_done` | Sub-agent (작업에 묶인 세션) | 완료 보고 후 Output Check 시작 |
| `plugness_knowledge_search` | `knowledge` 설정 시 | 사내 지식 검색 |
| `plugness_note_append` | `shared` 설정 시 | 공유 노트에 추가 |
| `plugness_delegate` | Main Agent (`delegate` 표 있음) | 하위 작업 위임 |
| `plugness_collect` | Main Agent (`delegate` 표 있음) | 결과 수집 |
| `plugness_accept` | Main Agent (`delegate` 표 있음) | 결과 수용 |
| `plugness_request_changes` | Main Agent (`delegate` 표 있음) | 수정 요청 |
| `plugness_cancel` | Main Agent (`delegate` 표 있음) | 하위 작업 취소 |
| `plugness_control` | Main Agent (`delegate` 표 있음) | 하위 세션 정지·재개·지시 |
| `plugness_link` | `links.allow` 설정 시 | 다른 Agent를 불러 답을 받음 |

세션 시작 직후 Plugness는 호스트에 실제로 로드된 도구 목록을 계산된 목록과 비교해 다르면 세션을 중단합니다.

`Project.spec.limits.tools`가 있으면 Blueprint와 위임 표의 도구는 그 안에 있어야 하며 벗어나면 `PLG-5101` 오류가 발생합니다. Tool Port에 없는 도구 호출은 `PLG-9016` 오류로 거부됩니다.

**실행 중 변경** : 도구 목록은 불변입니다. 특정 도구를 실행 중에 끄려면 Action Policy를 좁히세요.

## 2.9 Agent Handle

**Handle은 다른 Agent, 사람, 외부 시스템이 이 Agent를 부르는 고정 이름입니다.** 형식은 `이름@domain`입니다.

```yaml
spec:
  handle: reviewer@shop
```

세션 ID는 재시작할 때마다 바뀌므로 다른 Agent가 세션 ID로 연락하면 재시작 뒤 연락이 끊깁니다. Handle은 고정해 두고 Handle이 가리키는 활성 세션만 교체함으로써 이 문제를 해결합니다.

Handle과 현재 세션의 대응은 Ledger에 저장되며, compare-and-set 방식으로 갱신해 두 프로세스가 동시에 바꾸려 할 때 하나만 성공합니다. 재시도 상한을 넘기면 `PLG-9024` 오류가 발생합니다.

같은 Handle을 두 Blueprint가 쓰거나 Handle의 Domain이 Blueprint의 `domains`에 없으면 `PLG-6015` 오류가 발생합니다.

활성 세션이 이미 있는 Handle에 다른 세션을 붙이려 하면 `PLG-9025` 오류로 거부되고, 없는 Handle로 보낸 메시지는 `PLG-9026` 오류로 실패합니다.

**실행 중 변경** : 불변. 세션 교체 때 바뀌는 대응 관계는 설정이 아니라 Ledger 데이터입니다.

---

**이전 장** : [1장. 시작하기](01-getting-started.md) | **다음 장** : [3장. 경계 정하기](03-boundaries.md)에서 집행 수준 L0–L3, Tool Fence, Action Policy, Shield, Credential Broker를 다룹니다.
