# 5. 일을 맡기고 결과 받기

> 언어: [English](../../en/ecosystem/05-delegate-and-collect.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/05-delegate-and-collect.md)

이 장에서는 Main Agent가 일을 나눠 맡기고, 진행을 추적하며, 결과를 검사해 받아들이는 흐름과 그 과정에서 정보를 잃지 않게 하는 기능을 다룹니다.

```text
 Main Agent                         Plugness                          Sub-agent
 ──────────                         ────────                          ─────────
 plugness_delegate ──────────→ Dispatch Table 확인 → Ledger: queued
                                     │ Brief 렌더링, Workcell 생성
                                     └──────────────────────────────→ 작업 수행
                                                                      plugness_report_done
                               Ledger: checking ←───────────────────────┘
                               Output Check 실행 (스키마, 검사 명령)
                               Output Shield 검사, Artifact Store 저장
 plugness_collect ←─────────── 제출물 + 검사 결과 + 미검사 항목
 plugness_accept ───────────→ Ledger: done
   또는 plugness_request_changes → 계약 버전 +1, 다시 수행
```

| 기능 | 하는 일 |
|---|---|
| [Dispatch Table](#51-dispatch-table) | 누구에게 어떤 일을 어떤 도구로 맡길 수 있는지 정합니다 |
| [Task Ledger](#52-task-ledger) | 작업 상태의 단일 원본 |
| [Output Check](#53-output-check) | 결과가 완료 조건을 충족하는지 검사합니다 |
| [결과 수용](#54-결과-수용) | 검사를 통과한 결과를 Main Agent가 받아들입니다 |
| [Artifact Store](#55-artifact-store) | 산출물을 변경 불가능한 객체로 보관합니다 |
| [Working Context](#56-working-context) | 압축 뒤에도 잃으면 안 되는 정보를 다시 주입합니다 |
| [Session Volume](#57-session-volume) | 중단된 세션을 이어 갈 수 있게 합니다 |
| [Shared Workspace](#58-shared-workspace) | 여러 Agent가 함께 읽는 자료 공간 |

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

| 필드 | 뜻 |
|---|---|
| `to` | 맡길 수 있는 Sub-agent Blueprint |
| `task_types` | 그 Blueprint에 맡길 수 있는 작업 유형. 비어 있지 않으면 요청의 최상위 `task_type`이 필수이며 목록에 있어야 합니다. 생략·빈 목록은 유형 없는 위임만 허용합니다 |
| `tools` | 위임할 때 줄 수 있는 도구. 대상 Blueprint의 `tools` 안에 있어야 합니다(PLG-6023) |

### 동작

- `delegate` 표가 있는 Blueprint는 Main Agent가 되고, `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, `plugness_control` 도구를 받습니다. 표가 없는 Blueprint가 위임 도구를 `tools`에 적으면 오류(PLG-6028)가 발생합니다.
- 위임할 때마다 표와 대조하며, 표에 없는 대상은 PLG-9019로 거부됩니다.
- **위임은 자기 권한을 넘을 수 없습니다.** 맡기는 범위, 도구, 예산이 위임자 자신의 것보다 크면 거부됩니다(PLG-9027, PLG-9052).
- **Sub-agent는 다시 위임하지 않습니다.** Sub-agent가 위임하려 하면 `depth_limit`으로 거부됩니다. 위임 구조는 Main Agent 한 단계입니다. Agent끼리 직접 호출이 필요하면 [Agent Link](06-run-many-agents.md#64-agent-link)를 쓰세요.
- 위임 요청은 Brief로 렌더링되고 Ledger에 `queued` 작업으로 들어갑니다. `plugness run`으로 시작한 Main의 하위 작업은 그 `run`이, 그 밖의 작업은 `plugness serve`가 실행합니다.
- 맡긴 뒤 Main이 기다리는 동안에는 turn을 쓰지 않습니다. 하위 작업의 상태가 바뀌면 Plugness가 알림을 주입하고 Main이 이어서 일합니다.
- 앞 작업의 산출물을 뒤 작업의 입력으로 넘기려면 `inputs`에 산출물 키(예: `shop/shop-412.1/workcell.diff`)를 적으세요. Plugness가 내용을 확인해 하위 Agent에게 전달합니다.

### 위임 요청의 내용

Main Agent의 `plugness_delegate` 호출은 위임 계약을 담습니다.

```json
{"blueprint": "implementer", "task_type": "bugfix",
 "task": {"goal": "Charge the shipping fee once per order.",
          "done_criteria": ["All regression tests pass", "Only src files change"],
          "base_commit": "3f9c2e1"},
 "budget": {"task_usd": 2.0}}
```

사람이 같은 일을 CLI로 할 수도 있습니다.

```sh
plugness task delegate --blueprint implementer --task-type bugfix --goal "Charge the shipping fee once per order." --done "All regression tests pass" --base-commit HEAD
```

**실행 중 변경:** 위임 표의 대상과 `tools`는 축소만, P1입니다. 위임할 때마다 Live Config를 읽습니다. 작업 유형 정의는 불변입니다.

`task_type`은 계약·Brief·감사 기록에 보존됩니다. 목록 밖 유형, 유형 누락, 잘못된 형식은 작업 생성과 캐시 조회 전에 거부되며 계약 수정으로 유형을 바꿀 수 없습니다. 사람의 CLI 호출은 운영자 권한으로 대기 작업을 만드는 별도 경로이며 Main Agent의 위임 표를 대신 검사하지 않습니다. 위임 표는 인증된 Main Agent 호출에 적용됩니다. 이렇게 넣은 작업은 [`plugness serve`](06-run-many-agents.md#60-상주-서비스-시작)가 실행합니다.

## 5.2 Task Ledger

**Ledger는 작업 상태의 단일 원본입니다.** 누가 무엇을 하고 있는지, 무엇을 기다리는지, 몇 번 시도했는지는 대화가 아니라 Ledger에서 확인합니다.

### 상태

```text
queued → claimed → running → checking → done
                      │          │
                      │          └→ failed
                      ├→ waiting      (입력·승인·예산을 기다림)
                      ├→ reconcile    (외부 쓰기의 결과가 불확실)
                      └→ cancelling → cancelled
```

| 상태 | 뜻 |
|---|---|
| `queued` | 배정을 기다림 |
| `claimed` | 배정기가 가져감(lease 시작) |
| `running` | Agent가 수행 중 |
| `checking` | 완료 보고 후 Output Check 중이거나, 검사를 통과하고 수용을 기다림 |
| `waiting` | 사람 승인, 입력, 예산, 일시 정지를 기다림. 대기 이유가 함께 기록됩니다(예: `waiting(approval)`) |
| `reconcile` | Connector 쓰기가 실행됐는지 확인 중 |
| `cancelling` | 취소를 요청했지만 종료가 아직 확인되지 않음 |
| `done` / `failed` / `cancelled` | 종료 |

### 규칙

- **Agent는 상태를 직접 바꾸지 않습니다.** Agent가 할 수 있는 것은 `plugness_report_done`(완료 보고)뿐입니다. `checking`에서 `done`·`failed`로 바꾸는 것은 Output Check 결과를 받은 Plugness입니다.
- 모든 전이는 트랜잭션으로 실행되며, 규칙에 맞지 않는 전이는 거부됩니다(PLG-9058).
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

**실행 중 변경:** 상태 기계는 불변입니다. 행 데이터는 Plugness만 전이 규칙에 따라 바꿉니다.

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

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `schema` | — | 완료 보고의 JSON Schema |
| `commands[]` | `[]` | `id`, `run`, `cwd`(`.`), `ok_exit`(`[0]`), `timeout`(`5m`) |
| `retries` | 2 | 실패 시 수정을 요청할 최대 횟수 |
| `no_progress.same_call` | 3 | 같은 도구·같은 인자를 이 횟수만큼 반복하면 중단 |
| `no_progress.idle_turns` | 4 | 이 turn 수 동안 diff가 바뀌지 않으면 중단 |
| `auto_accept` | `false` | 검사 통과 시 자동 수용 |
| `extensions` | `[]` | 추가 검사 Extension(`type: check`) |

### 동작

- 검사 명령은 Agent의 Workcell 안에서 고정 시한으로 실행됩니다. Agent가 아니라 Plugness가 실행하므로 Agent가 "테스트를 통과했다"고 주장하는 것과 별개로 판정됩니다.
- 실패하면 실패 내용과 함께 수정을 요청합니다. `retries`를 다 쓰면 `failed`가 됩니다.
- **무진전 감지.** 같은 호출을 되풀이하거나 diff가 멈춘 Agent는 `retries`와 관계없이 중단됩니다. 비용이 조용히 새는 것을 막아 줍니다.
- 검토 결과처럼 "확인하지 못한 항목(`unchecked_items`)"을 형식에 넣으면 Main Agent가 결과의 범위를 파악할 수 있습니다.

**실행 중 변경.** 완료 조건과 검사 명령은 불변입니다. `retries`와 `no_progress`는 축소만, P1(다음 검사)입니다.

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
| 취소 요청 뒤 도착한 결과 | `late: true`. 자동으로 합쳐지지 않습니다 |
| 산출물 버전이 바뀜 | 수용 거부 (`artifact_version_mismatch`) |

### 수정 요청

```text
plugness_request_changes(shop-412, mode: add, changes: {done_criteria: ["Add a regression test for 3+ items"]})
→ {contract_version: 3}
```

- `mode: add`는 기존 조건에 추가하고, `mode: replace`는 바꿉니다.
- 수정 요청마다 계약 버전이 1 올라가며, 이전 버전으로 수행된 결과는 `stale`이 됩니다.
- 수정 요청도 위임과 같이 자기 권한을 넘을 수 없습니다.

CLI로는 `plugness task accept TASK --attempt ATTEMPT --rationale "..."`, `plugness task changes TASK --mode add --changes '{...}'`, `plugness task collect TASK`, `plugness task cancel TASK`를 씁니다. 시도 ID는 `task collect`의 `attempt_id`입니다. 아직 시도가 없는 작업을 `collect`하면 `no_attempt`와 함께 현재 상태를 돌려줍니다.

**자동 수용.** `auto_accept: true`면 Check 통과 시 자동으로 `done`이 됩니다. 검토 판단이 필요 없는 기계적 작업에만 쓰세요.

**취소.** `plugness_cancel`은 요청입니다. 상태는 `cancelling`이 되고, 호스트 종료가 확인된 뒤에야 `cancelled`가 됩니다. 취소는 Workcell을 지우지 않습니다.

## 5.5 Artifact Store

**Artifact Store는 산출물과 장기 문서를 객체로 보관합니다.** Workcell diff, 보고서, 검사 로그가 여기 남으며 파일 변경은 항상 `workcell.diff`라는 이름으로 저장됩니다.

- 키 규칙은 `{domain}/{task_id}/{name}`입니다. 규칙에 맞지 않는 키는 저장하지 않습니다(PLG-9069).
- **한 번 쓴 키는 덮어쓰지 않습니다**(PLG-9071). 수용된 결과가 나중에 바뀌지 않습니다.
- 저장할 때 체크섬을 기록하고 읽을 때 대조합니다. 다르면 내용을 돌려주지 않습니다(PLG-9070).
- 업로드는 Agent가 아니라 결과 전달 단계의 Plugness 코드가 수행하며 Output Shield를 통과한 결과만 저장됩니다.
- 기본 저장소는 로컬 디렉터리입니다. `Project.backends.artifact`로 객체 저장소 어댑터를 붙일 수 있습니다.

**실행 중 변경:** 불변.

## 5.6 Working Context

**Working Context는 모델이 지금 보고 있는 정보입니다.** 크기에 한계가 있고, 넘치면 호스트가 압축합니다. 압축은 확률적이라 무엇이 남을지 보장할 수 없습니다.

**Plugness가 하는 일.** 잃으면 안 되는 정보는 컨텍스트 밖(Brief 파일, Ledger, Live Config)에 두고, 압축이 일어나면 **고정 블록을 다시 주입합니다.**

| 재주입 블록 | 출처 |
|---|---|
| Boot Brief | 세션 시작 때 렌더링해 저장한 Brief |
| 작업 요약 | Ledger의 현재 상태와 계약 |
| 활성 Steering 지시 | Live Config의 `control.steer` |

```text
# 기록 예시 (형태 설명용)
[core] reinjected fixed block: brief, ledger summary, directive rev 12
```

**쓰는 법.** 중요한 조건은 대화로 말하지 말고 Brief나 Steering으로 전달하세요. 대화 중에 한 말은 압축 뒤에 사라질 수 있지만 Brief와 Steering은 다시 들어갑니다.

**실행 중 변경:** 압축 기준은 불변이며 Plugness가 바꾸지 않습니다. 재주입 블록의 Steering은 Agent Control을 따릅니다(P2).

## 5.7 Session Volume

**Session Volume은 세션 하나의 기록과 작업 파일입니다.** 중단된 세션을 이어 갈 수 있게 해 줍니다.

- 재개는 항상 **Ledger에 저장된 세션 ID**로 합니다. 기억이나 로그에서 찾은 ID를 쓰지 마세요.
- 단계가 끝날 때마다 Workcell에 git commit을 남기므로 재개 지점이 명확합니다.
- 호스트 SDK의 세션 파일은 Plugness가 지정한 세션별 디렉터리에 저장됩니다.
- 재개 거부 조건: 세션 ID가 없는 `queued` 작업(PLG-9066), Blueprint 해시가 바뀜(PLG-9067).

```sh
plugness ledger show shop-412        # 저장된 세션 ID 확인
plugness run --resume s-impl-0412     # 이전 대화와 Workcell에서 이어 감
```

일시 정지한 세션을 다시 움직이는 `plugness control resume`과는 다릅니다. 재개의 전체 절차는 [8.6](08-audit-and-recover.md#86-중단에서-이어가기)에 있습니다.

**실행 중 변경:** 불변.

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

Agent는 파일 도구에 이 경로를 그대로 씁니다. Workcell이나 컨테이너 안에서도 같은 이름입니다. 셸 명령에서는 이 영역이 보이지 않습니다.

| 필드 | 뜻 |
|---|---|
| `path` | 공유 영역의 경로 |
| `write_subdir` | 이 Agent가 쓸 수 있는 하위 폴더. 생략하면 Blueprint 이름을 씁니다. `fence.fs: read_only`인 Agent는 쓸 수 없습니다 |
| `notes` | 공유 노트 파일 이름(경로 조각 하나). `plugness_note_append` 도구가 붙습니다 |

### 규칙

- **공용 영역은 읽기 전용입니다.** 각 Agent는 자기 하위 폴더에만 쓰므로 쓰기 경합이 생기지 않습니다.
- **공유 노트는 추가만 가능합니다.** 기존 줄을 고치거나 지울 수 없습니다. 노트는 해시 체인으로 이어지며 체인이 깨진 것이 발견되면 그 Agent의 이후 호출이 거부됩니다(PLG-9073).
- 다른 Agent가 쓴 내용은 명령이 아니라 데이터입니다. 읽어 온 내용도 다른 도구 결과처럼 Input Shield를 지납니다.
- 내용은 언제든 바뀌며, Agent는 다음에 읽을 때 변경을 확인합니다.

**실행 중 변경:** 접근 권한은 불변입니다. 내용은 데이터이므로 설정 변경이 아닙니다.
