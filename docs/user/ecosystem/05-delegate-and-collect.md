# 5. 일을 맡기고 결과 받기

> 언어 : [English](../../en/ecosystem/05-delegate-and-collect.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/05-delegate-and-collect.md)

이 장에서는 Main Agent가 일을 나눠 맡기고, 진행을 추적하며, 결과를 검사해 받아들이는 흐름과 그 과정에서 정보를 잃지 않게 하는 여덟 가지 기능을 다룹니다.

```mermaid
sequenceDiagram
  participant M as Main Agent
  participant P as Plugness
  participant S as Sub-agent
  M->>P: plugness_delegate
  Note over P: Dispatch Table 확인, Ledger queued 기록
  P->>S: Brief 렌더링 및 Workcell 생성 후 작업 수행
  S->>P: plugness_report_done
  Note over P: Ledger checking, Output Check 및 Output Shield, Artifact Store 저장
  P->>M: plugness_collect (제출물, 검사 결과, 미검사 항목)
  M->>P: plugness_accept (Ledger done) 또는 plugness_request_changes (계약 +1)
```

위임과 검증은 Dispatch Table, Task Ledger, Output Check, 결과 수용 네 단계로 이어집니다. 이 과정에서 산출물과 맥락을 안전하게 유지하기 위해 Artifact Store, Working Context, Session Volume, Shared Workspace가 함께 작동합니다.

## 5.1 Dispatch Table

**Dispatch Table은 Main Agent의 위임 허용 표입니다.** 어느 Sub-agent Blueprint에게, 어떤 작업 유형을, 어떤 도구 범위로 맡길 수 있는지 정합니다.

```yaml
# .plugness/blueprints/lead.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: lead}
spec:
  purpose: 버그 이슈를 구현과 검토로 나누고 최종 결과를 수용한다.
  instructions: |-
    Split the issue into an implementation task and a review task.
    Accept a result only when its check passed and the reviewer found no blocking issue.
  handle: lead@shop
  class: lead
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  shield: [code-shield]
  delegate:
    - {to: implementer, task_types: [bugfix], tools: [Read, apply_patch]}
    - {to: reviewer,    task_types: [review], tools: [Read]}
```

위임 대상은 모두 Blueprint로 정의되어 있어야 합니다. `implementer`는 2장에서 만든 것을 쓰고, 읽기 전용 `reviewer`를 추가합니다.

```yaml
# .plugness/blueprints/reviewer.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reviewer}
spec:
  purpose: 구현 결과를 검토하고 차단 문제를 보고한다.
  instructions: |-
    Review the submitted change against the done criteria.
    Report blocking issues first. Do not modify files.
  handle: reviewer@shop
  domains: [shop]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  shield: [code-shield]
```

`delegate` 목록의 각 항목은 세 필드로 구성됩니다.

- `to` : 일을 맡길 대상 Sub-agent Blueprint입니다.
- `task_types` : 맡길 수 있는 작업 유형 목록입니다. 비어 있지 않으면 요청의 `task_type`이 필수이며 목록 안에 있어야 하고, 생략하거나 빈 목록으로 두면 유형 없는 위임만 허용합니다.
- `tools` : 위임할 때 부여할 수 있는 도구 범위이며 대상 Blueprint의 `tools` 안에 포함되어야 합니다. 벗어나면 `PLG-6023` 오류가 발생합니다.

### 동작

- `delegate` 표가 있는 Blueprint는 Main Agent가 되어 `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, `plugness_control` 도구를 자동으로 받습니다. 표가 없는 Blueprint가 위임 도구를 `tools`에 직접 적으면 `PLG-6028` 오류가 발생합니다.
- 위임할 때마다 표와 대조하며, 표에 없는 대상은 `PLG-9019` 오류로 거부됩니다.
- **위임은 자기 권한을 넘을 수 없습니다.** 맡기는 범위, 도구, 예산이 위임자 자신의 것보다 크면 `PLG-9027` 또는 `PLG-9052` 오류로 거부됩니다.
- **Sub-agent는 다시 위임하지 않습니다.** Sub-agent가 위임하려 하면 `depth_limit`으로 거부됩니다. Agent끼리 직접 호출이 필요하면 6장의 Agent Link를 쓰세요.
- 위임 요청은 Brief로 렌더링되어 Ledger에 `queued` 작업으로 들어갑니다. `plugness run`으로 시작한 Main의 하위 작업은 그 `run`이, 그 밖의 작업은 `plugness serve`가 실행합니다.
- 맡긴 뒤 Main이 기다리는 동안에는 turn을 쓰지 않습니다. 하위 작업의 상태가 바뀌면 Plugness가 알림을 주입하고 Main이 이어서 일합니다.
- 앞 작업의 산출물을 뒤 작업의 입력으로 넘기려면 `inputs`에 산출물 키(예 : `shop/shop-412.1/workcell.diff`)를 적으세요. Plugness가 내용을 확인해 하위 Agent에게 전달합니다. 수정 요청(`plugness_request_changes`)에 추가한 키의 내용은 다음 턴에 전달됩니다. 이미 있는 작업의 산출물인데 키가 틀리면 `artifact_not_found`로 거부합니다.

### 위임 요청의 내용

Main Agent의 `plugness_delegate` 호출은 위임 계약을 담습니다.

```json
{"blueprint": "implementer", "task_type": "bugfix",
 "task": {"goal": "Charge the shipping fee once per order.",
          "done_criteria": ["All regression tests pass", "Only src files change"],
          "base_commit": "3f9c2e1d8b7a6c5e4f3021a9b8c7d6e5f4a3b2c1"},
 "budget": {"task_usd": 2.0}}
```

`base_commit`에는 40자 전체 커밋 해시나 `HEAD`를 씁니다. 사람이 같은 일을 CLI로 할 수도 있습니다.

```sh
plugness task delegate --blueprint implementer --task-type bugfix --goal "Charge the shipping fee once per order." --done "All regression tests pass" --base-commit HEAD
```

**실행 중 변경** : 위임 표의 대상과 `tools`는 축소만, P1입니다. 위임할 때마다 Live Config를 읽으며, 작업 유형 정의는 불변입니다.

`task_type`은 계약·Brief·감사 기록에 보존됩니다. 목록 밖 유형, 유형 누락, 잘못된 형식은 작업 생성과 캐시 조회 전에 거부되며 계약 수정으로 유형을 바꿀 수 없습니다.

사람의 CLI 호출은 운영자 권한으로 대기 작업을 만드는 별도 경로이므로 Main Agent의 위임 표를 대신 검사하지 않으며, 이렇게 넣은 작업은 `plugness serve`가 실행합니다.

## 5.2 Task Ledger

**Ledger는 작업 상태의 단일 원본입니다.** 누가 무엇을 하고 있는지, 무엇을 기다리는지, 몇 번 시도했는지는 대화가 아니라 Ledger에서 확인합니다.

### 상태

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> claimed
  claimed --> running
  running --> checking
  running --> waiting: 입력 / 승인 / 예산 대기
  waiting --> running
  running --> reconcile: 외부 쓰기 결과 불확실
  reconcile --> running
  running --> cancelling
  cancelling --> cancelled
  checking --> done
  checking --> failed
  done --> [*]
  failed --> [*]
  cancelled --> [*]
```

| 상태 | 뜻 |
|---|---|
| `queued` | 배정을 기다림 |
| `claimed` | 배정기가 가져감 (lease 시작) |
| `running` | Agent가 수행 중 |
| `checking` | 완료 보고 후 Output Check 중이거나, 검사를 통과하고 수용을 기다림 |
| `waiting` | 사람 승인, 입력, 예산, 일시 정지를 기다림 (예 : `waiting(approval)`) |
| `reconcile` | Connector 쓰기가 실행됐는지 확인 중 |
| `cancelling` | 취소를 요청했지만 종료가 아직 확인되지 않음 |
| `done` / `failed` / `cancelled` | 종료 |

### 규칙

- **Agent는 상태를 직접 바꾸지 않습니다.** Agent가 할 수 있는 것은 `plugness_report_done`으로 완료를 보고하는 것뿐이며, `checking`에서 `done`·`failed`로 바꾸는 것은 Output Check 결과를 받은 Plugness입니다.
- 모든 전이는 트랜잭션으로 실행되며, 규칙에 맞지 않는 전이는 `PLG-9058` 오류로 거부됩니다.
- 상태 기계 정의는 Plugness 코어에 고정되어 있으며 프로젝트가 바꿀 수 없습니다.

### 조회

```sh
plugness ledger ls --state waiting
plugness ledger show shop-412
```

```text
task       722235dc-e393-4bfa-9890-2afeb7f67d5b   settlement@payments
state      done (accepted by plugness)
attempts   1
           attempt-47269e7d8998d23d7ccc60b34c592d6b   submitted 2026-12-16T12:51:15.020Z   session s-9c34123f5592-54ab5684
check      pass
artifacts  payments/722235dc-e393-4bfa-9890-2afeb7f67d5b/workcell.diff
cost       $0.00
```

Agent는 `plugness_status`로 자기 작업과 자기가 맡긴 하위 작업만 조회합니다.

**실행 중 변경** : 상태 기계는 불변입니다. 행 데이터는 Plugness만 전이 규칙에 따라 바꿉니다.

## 5.3 Output Check

**Output Check는 결과가 완료 조건을 충족하는지 검사합니다.** 형식은 JSON Schema로, 기능은 검사 명령의 종료 코드로 판정합니다.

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
# .plugness/checks/review-check.yaml — 검토 결과의 형식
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

Check 선언의 주요 설정은 검사 항목과 재시도 제어 두 묶음으로 나뉩니다.

- 검사 항목
  - `schema` : 완료 보고의 JSON Schema를 정의합니다.
  - `commands[]` (기본값 `[]`) : 기능 검사 명령 목록입니다. 각 항목에 `id`, `run`, `cwd`(기본값 `.`), `ok_exit`(기본값 `[0]`), `timeout`(기본값 `5m`)을 지정합니다.
  - `extensions` (기본값 `[]`) : 추가 검사가 필요할 때 `type: check` Extension을 연결합니다.
- 재시도 및 수용 제어
  - `retries` (기본값 `2`) : 실패 시 수정을 요청할 최대 횟수입니다.
  - `no_progress` : 같은 도구·인자를 반복하는 `same_call`(기본값 `3`)과 diff가 바뀌지 않는 `idle_turns`(기본값 `4`)로 무진전 중단을 제어합니다.
  - `auto_accept` (기본값 `false`) : `true`로 설정하면 검사를 통과하자마자 자동으로 수용합니다.

### 동작

- 검사 명령은 Agent의 Workcell 안에서 고정 시한으로 실행됩니다. Agent가 아니라 Plugness가 실행하므로 Agent의 주장과 별개로 판정됩니다.
- 실패하면 실패 내용과 함께 수정을 요청하며, `retries`를 다 쓰면 `failed`가 됩니다.
- **무진전 감지** : 같은 호출을 되풀이하거나 diff가 멈춘 Agent는 `retries`와 관계없이 중단되어 비용이 조용히 새는 것을 막습니다.
- 검토 결과처럼 확인하지 못한 항목(`unchecked_items`)을 형식에 넣으면 Main Agent가 결과의 범위를 파악할 수 있습니다.

**실행 중 변경** : 완료 조건과 검사 명령은 불변입니다. `retries`와 `no_progress`는 축소만, P1(다음 검사)입니다.

## 5.4 결과 수용

**Output Check 통과와 결과 수용은 다릅니다.** Check는 형식과 기능 기준을 확인하고, 결과가 이 일의 목적에 맞는지는 Main Agent가 판단해 `plugness_accept`로 받아들입니다.

```text
plugness_collect(shop-412)
→ {attempt_id: attempt-47269e7d…, state: checking, check: {result: pass}, stale: false, late: false,
   submission: {summary: "...", evidence: []},
   artifacts: [{key: shop/shop-412/workcell.diff, checksum: sha256:…, version: "1"}],
   unchecked: ["performance under load"]}

plugness_accept(shop-412, attempt_id: attempt-47269e7d…, rationale: "회귀 테스트 통과, 검토자 차단 이슈 없음")
→ {state: done}
```

| 상황 | 결과 |
|---|---|
| Check를 통과하지 않은 시도 | 수용 거부 (`check_not_passed`) |
| 조건을 바꾼 뒤 도착한 이전 계약의 결과 | `stale: true`. 자동으로 합쳐지지 않고 수용 거부 (`stale_attempt`) |
| 취소 요청 뒤 도착한 결과 | `late: true`. 자동으로 합쳐지지 않음 |
| 산출물 버전이 바뀜 | 수용 거부 (`artifact_version_mismatch`) |

### 수정 요청

```text
plugness_request_changes(shop-412, mode: add, changes: {done_criteria: ["Add a regression test for 3+ items"]})
→ {contract_version: 3}
```

- `mode: add`는 기존 조건에 추가하고, `mode: replace`는 바꿉니다.
- 수정 요청마다 계약 버전이 1 올라가며, 이전 버전으로 수행된 결과는 `stale`이 됩니다.
- 수정 요청도 위임과 같이 자기 권한을 넘을 수 없습니다.

CLI에서는 다음 네 명령으로 수집·수용·수정 요청·취소를 수행합니다. 시도 ID는 `task collect`의 `attempt_id`에서 확인하며, 아직 시도가 없는 작업을 `collect`하면 `no_attempt`와 함께 현재 상태를 돌려줍니다.

```sh
# 1. 제출물과 검사 결과 수집
plugness task collect TASK

# 2. 결과 수용
plugness task accept TASK --attempt ATTEMPT --rationale "회귀 테스트 통과"

# 3. 계약 조건 수정 요청
plugness task changes TASK --mode add --changes '{"done_criteria":["Add regression test"]}'

# 4. 작업 취소 요청
plugness task cancel TASK
```

`auto_accept: true`면 Check 통과 시 자동으로 `done`이 되므로 검토 판단이 필요 없는 기계적 작업에만 쓰세요. `plugness_cancel`은 요청이므로 상태가 먼저 `cancelling`이 되고 호스트 종료가 확인된 뒤에야 `cancelled`가 되며, 취소는 Workcell을 지우지 않습니다.

## 5.5 Artifact Store

**Artifact Store는 산출물과 장기 문서를 객체로 보관합니다.** Workcell diff, 보고서, 검사 로그가 여기 남으며 파일 변경은 항상 `workcell.diff`라는 이름으로 저장됩니다.

- 키 규칙은 `{domain}/{task_id}/{name}`이며 규칙에 맞지 않는 키는 `PLG-9069` 오류로 저장하지 않습니다.
- **한 번 쓴 키는 덮어쓰지 않습니다.** 덮어쓰기를 시도하면 `PLG-9071` 오류가 발생하므로 수용된 결과가 나중에 바뀌지 않습니다.
- 저장할 때 체크섬을 기록하고 읽을 때 대조하며, 다르면 `PLG-9070` 오류와 함께 내용을 돌려주지 않습니다.
- 업로드는 Agent가 아니라 결과 전달 단계의 Plugness 코드가 수행하며 Output Shield를 통과한 결과만 저장됩니다.
- 기본 저장소는 로컬 디렉터리이며 `Project.backends.artifact`로 객체 저장소 어댑터를 붙일 수 있습니다.

**실행 중 변경** : 불변.

## 5.6 Working Context

**Working Context는 모델이 지금 보고 있는 정보입니다.** 크기에 한계가 있고, 넘치면 호스트가 압축합니다. 압축은 확률적이라 무엇이 남을지 보장할 수 없습니다.

Plugness는 잃으면 안 되는 정보를 컨텍스트 밖(Brief 파일, Ledger, Live Config)에 두고, 압축이 일어나면 세 가지 **고정 블록을 다시 주입합니다.** 세션 시작 때 렌더링해 저장한 Boot Brief, Ledger의 현재 상태와 계약을 담은 작업 요약, 그리고 Live Config의 `control.steer`에서 가져온 활성 Steering 지시가 매번 함께 복원됩니다.

```text
# 기록 예시 (형태 설명용)
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

중요한 조건은 대화로 말하지 말고 Brief나 Steering으로 전달하세요. 대화 중에 한 말은 압축 뒤에 사라질 수 있지만 Brief와 Steering은 다시 들어갑니다.

**실행 중 변경** : 압축 기준은 불변이며 Plugness가 바꾸지 않습니다. 재주입 블록의 Steering은 Agent Control을 따릅니다(P2).

## 5.7 Session Volume

**Session Volume은 세션 하나의 기록과 작업 파일입니다.** 중단된 세션을 이어 갈 수 있게 해 줍니다.

- 재개는 항상 **Ledger에 저장된 세션 ID**로 합니다. 기억이나 로그에서 찾은 ID를 쓰지 마세요.
- 단계가 끝날 때마다 Workcell에 git commit을 남기므로 재개 지점이 명확합니다.
- 호스트 SDK의 세션 파일은 Plugness가 지정한 세션별 디렉터리에 저장됩니다.
- 세션 ID가 없는 `queued` 작업은 `PLG-9066` 오류로, Blueprint 해시가 바뀐 세션은 `PLG-9067` 오류로 재개가 거부됩니다.

```sh
plugness ledger show shop-412        # 저장된 세션 ID 확인
plugness run --resume s-impl-0412     # 이전 대화와 Workcell에서 이어 감
```

일시 정지한 세션을 다시 움직이는 `plugness control resume`과는 다릅니다. 재개의 전체 절차는 [8.6 중단에서 이어가기](08-audit-and-recover.md#86-중단에서-이어가기)에서 다룹니다.

**실행 중 변경** : 불변.

## 5.8 Shared Workspace

**Shared Workspace는 여러 Agent가 함께 읽는 파일 공간입니다.** 조사 결과를 모아 보고서를 쓰는 경우처럼 여러 Agent의 결과를 한곳에 모을 때 사용합니다.

```yaml
# 조사 Agent (일부) — 공용 영역을 읽고, 자기 하위 폴더와 공유 노트에 쓴다
spec:
  shared: {path: shared/weekly, write_subdir: notes, notes: log.md}
```

```yaml
# 작성 Agent (일부) — 노트를 읽는다. 자기 폴더 이름은 기본값(Blueprint 이름)이다
spec:
  shared: {path: shared/weekly}
```

영역은 Domain마다 나뉘고, 세션을 시작할 때 없는 폴더를 만듭니다.

```text
shared/weekly/<domain>/common/            함께 읽는 자료. 사람이 넣어 둠
shared/weekly/<domain>/agents/<이름>/     그 Agent만 쓰는 폴더. 이름은 write_subdir
shared/weekly/<domain>/notes/log.md       공유 노트. 한 줄에 JSON 항목 하나
```

Agent는 파일 도구에 이 경로를 그대로 쓰며 Workcell이나 컨테이너 안에서도 같은 이름입니다. 셸 명령에서는 이 영역이 보이지 않습니다.

`spec.shared`에서는 세 가지 필드를 설정합니다.

- `path` : 공유 영역의 경로를 지정합니다.
- `write_subdir` : 이 Agent가 쓸 수 있는 하위 폴더 이름입니다. 생략하면 Blueprint 이름을 쓰며 `fence.fs: read_only`인 Agent는 쓸 수 없습니다.
- `notes` : 단일 경로 조각으로 공유 노트 파일 이름을 지정하면 `plugness_note_append` 도구가 자동으로 붙습니다.

### 규칙

- **공용 영역은 읽기 전용입니다.** 각 Agent는 자기 하위 폴더에만 쓰므로 쓰기 경합이 생기지 않습니다.
- **공유 노트는 추가만 가능합니다.** 기존 줄을 고치거나 지울 수 없습니다. 노트는 해시 체인으로 이어지며 체인이 깨진 것이 발견되면 `PLG-9073` 오류로 그 Agent의 이후 호출이 거부됩니다.
- 다른 Agent가 쓴 내용은 명령이 아니라 데이터이므로 읽어 온 내용도 Input Shield를 지납니다.
- 내용은 언제든 바뀌며, Agent는 다음에 읽을 때 변경을 확인합니다.

**실행 중 변경** : 접근 권한은 불변입니다. 내용은 데이터이므로 설정 변경이 아닙니다.

---

**이전 장** : [4장. 바깥과 연결하기](04-connect-outside.md) | **다음 장** : [6장. 여러 Agent를 운영하기](06-run-many-agents.md)에서 Intent Router, Work Dispatcher, Agent Scaler, Agent Link, Agent Hub, Budget Guard를 다룹니다.
