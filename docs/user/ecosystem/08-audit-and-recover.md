# 8. 기록·감사·복구

> 언어: [English](../../en/ecosystem/08-audit-and-recover.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/08-audit-and-recover.md)

이 장에서는 무슨 일이 있었는지 증명하고, 실패 원인을 찾으며, 중단된 일을 이어 가는 기능을 다룹니다.

| 기능 | 질문 |
|---|---|
| [Action Trail](#81-action-trail) | 누가 언제 무엇을 했고, 어떤 판정을 받았나요? 기록이 변조되지 않았나요? |
| [Run Fingerprint](#82-run-fingerprint) | 그 실행은 정확히 어떤 구성으로 돌았나요? |
| [실행 시점 설정 조회](#83-실행-시점-설정-조회) | 그때 적용된 설정과 Live 변경은 무엇이었나요? |
| [실패 조사 순서](#84-실패-조사-순서) | 왜 실패했나요? 설정 문제인가요, Agent 문제인가요? |
| [보관 기간](#85-보관-기간) | 기록을 얼마나, 어떤 형태로 남기나요? |
| [중단에서 이어가기](#86-중단에서-이어가기) | 프로세스가 죽었을 때 어떻게 이어 가나요? |

## 8.1 Action Trail

**Action Trail은 누가 어떤 행동을 했는지 남기는 추가 전용 기록입니다.** 감사와 복구의 근거가 됩니다.

### 기록 원칙

- **기록한 다음 실행합니다.** 판정과 행동은 먼저 Trail에 기록한 뒤 실행하며, Trail 쓰기에 실패하면 실행하지 않습니다(PLG-9005).
- **추가만 가능합니다.** 기존 레코드를 고치거나 지울 수 없습니다.
- **해시 체인으로 잇습니다.** 각 레코드는 앞 레코드의 해시를 담으므로 중간 레코드를 바꾸거나 빼면 체인이 끊어집니다.
- 모든 레코드에 Domain ID가 붙습니다.

### 기록되는 것

| 레코드 | 내용 |
|---|---|
| 판정 | Domain, 세션, 역할, 호스트, 도구, 입력 해시, 스냅샷 ID, Live revision, 일치한 규칙, 확장 응답, 판정, 사유 |
| `config_change` | Live Config 변경: revision, 범위, 키, 이전·이후 해시, 승인 ID |
| `config_applied` | 세션이 반영한 Live revision |
| `control` | Agent Control 명령과 발행자 |
| 승인 | 승인 요청, 결정, 사유, 결정한 사람 |
| 위임 | 위임 계약, 선택 근거(Intent Router) |
| `write_intent` / `write_result` | Connector 쓰기의 의도와 결과 |
| Egress 요청 | 허용·거부된 외부 요청 |

입력 원문은 기본으로 저장하지 않고 해시와 가려진 값만 남깁니다([8.5](#85-보관-기간)).

### 무결성 검증

```sh
plugness trail verify --domain payments
```

```text
trail payments: 49 records, seq 1..49, head sha256:77eb6b67c0f3f56d992324c233f99cd5b112173f893e5f32679d6686447a8bd7
chain: ok
```

- 체인이 끊어졌으면 PLG-9037(`TRAIL_CHAIN_BROKEN`)이 발생합니다.
- **외부에 보관한 head와 비교합니다.** 저장소 전체를 다시 쓴 변조는 체인만으로는 알 수 없습니다. 주기적으로 head 해시를 외부(티켓, 감사 시스템)에 남기고 `--head`로 대조하세요.

  ```sh
  plugness trail verify --domain payments --head sha256:77eb6b67…8bd7
  ```

- 손상된 기록을 고쳐서 검증을 통과시키지 마세요. 원본 증거를 보존한 뒤 복구해야 합니다.
- 변조 방지 저장소(WORM)가 필요하면 `Project.backends.trail`에 어댑터를 붙이세요.

### 조회

```sh
plugness trail query --domain payments --task sup-77120 --limit 50
plugness trail query --domain payments --session s-settle-0921 --type control
plugness trail replay s-settle-0921
```

```text
seq 14  2026-12-16T11:43:10.622Z  decision           Write   ask        live_rev 0  rule rules/edit
seq 15  2026-12-16T11:43:10.665Z  approval_request   apr-15  requested  live_rev 0  Review Write request: rule:rules/edit
seq 16  2026-12-16T11:43:10.668Z  state_transition   running → waiting  live_rev 0  approval
seq 17  2026-12-16T11:43:35.733Z  approval_decision  apr-15  timeout    live_rev 0  by plugness
```

| 필터 | 뜻 |
|---|---|
| `--domain` | 필수. 조회할 Domain |
| `--task`, `--session` | 작업·세션으로 좁히기 |
| `--type` | 레코드 종류 |
| `--from-seq`, `--limit` | 범위 |

`trail replay`는 한 세션의 판정을 저장된 스냅샷 ID, Live revision, 입력으로 다시 계산해서 기록과 비교합니다. 결과는 다시 계산한 수, 불일치 목록, 완전성(`full`·`digest_only`)입니다. 입력 원문까지 다시 계산하는 완전한 재현은 `retention.payload: full`일 때만 가능하며, 그 밖에는 규칙 ID와 입력 해시의 일관성만 확인하고 각 판정을 `skipped`와 이유로 표시합니다.

**실행 중 변경:** 불변.

## 8.2 Run Fingerprint

**Run Fingerprint는 세션 하나를 재현하는 데 필요한 입력의 지문입니다.** 모든 세션이 시작할 때 계산되어 기록됩니다.

| 항목 | 예 |
|---|---|
| Plugness 버전 | `0.1.0` |
| 호스트 SDK·CLI 버전 | `codex 0.175.2` |
| Blueprint 해시 | 이 역할 정의의 해시 |
| 병합된 설정 해시 | 기본값·Project·Blueprint·실행 인자를 병합한 결과 |
| 확장 코드 해시 | 사용한 Extension의 `code_sha256` |
| 시작 시점 Live revision | 세션이 시작할 때의 Live Config 버전 |
| 그 밖 | Brief 지문, Workcell 방식, 인덱스 버전, 단가표 버전, 외부 스캐너 버전 |

- Fingerprint를 계산할 수 없으면 세션을 시작하지 않고 작업은 `queued`에 남습니다(PLG-9060).
- 같은 Fingerprint는 "같은 경계와 같은 입력"을 뜻하며 모델 출력까지 같다는 뜻은 아닙니다.
- 세션의 시작 값(Domain, Blueprint, Brief, Workcell 경로, 기준 커밋, 인덱스 버전, 스냅샷 ID)이 실행 중에 바뀌면 거부됩니다(PLG-9023).

## 8.3 실행 시점 설정 조회

감사에서 "그때 이 Agent에게 무엇이 허용되어 있었나?"를 물을 때는 **현재 설정이 아니라 실행 시점의 스냅샷**을 확인해야 합니다.

```sh
plugness trail query --domain payments --type session_start     # 세션의 스냅샷 ID 확인
plugness read run_config --snapshot sha256:aa19…3e07
plugness read effective_config --role settlement --snapshot sha256:aa19…3e07
plugness live history --scope domain --id payments
```

- `run_config`는 그 스냅샷으로 실행한 세션의 목록(`runs`)과 가장 최근 세션의 Fingerprint, 시작할 때의 Live revision, Workcell, 호스트를 돌려줍니다.
- `effective_config --snapshot`은 그 스냅샷 기준의 병합 결과입니다. 이후 YAML을 고쳐도 결과가 바뀌지 않습니다.
- Live 변경은 `live history`에서 revision, 수행자, 이전·이후 값, 승인 ID로 확인합니다.
- 판정 하나의 근거는 `explain`으로 확인합니다.

  ```sh
  plugness explain --rule refund-needs-human --session s-support-0412
  ```

## 8.4 실패 조사 순서

실행되지 않은 규칙의 원인은 세 가지 중 하나입니다: **대상이 달랐다**, **조건이 맞지 않았다**, **기능을 쓸 수 없었다.** 이 셋을 구분해야 YAML 문제인지 Agent 문제인지 판단할 수 있습니다.

| 순서 | 명령 | 확인할 것 |
|---|---|---|
| 1 | `plugness ledger show TASK` | 상태와 대기 이유, 시도 이력 |
| 2 | `plugness trail query --domain D --task TASK` | 판정과 행동의 순서, 일치한 규칙 |
| 3 | `plugness trail verify --domain D` | 기록이 온전한지 |
| 4 | `plugness explain --rule RULE --session S` | 규칙이 왜 일치했는지·안 했는지 |
| 5 | `plugness explain PLG-nnnn` | 오류 코드의 원인과 해결 |
| 6 | `plugness read run_config --snapshot ID` | 그때의 구성과 적용 상태 |
| 7 | `plugness doctor --json` | 빌드, 도구, 호스트 상태, 최근 Trail 쓰기 상태 |

### 자주 만나는 상황

| 상황 | 처리 |
|---|---|
| `waiting(budget_exhausted)` | 예산 상한을 올리고 승인하면 이어서 실행됩니다 |
| `queued`에 `host_lost` 또는 `lease_lost` | 프로세스가 죽었거나 컴퓨터가 오래 잠들었습니다. `serve`가 다시 실행하거나 `plugness run --resume SESSION`으로 잇습니다 |
| `waiting(approval)` | 요청 ID와 사유를 확인하고 `approve`·`deny` |
| `reconcile` | 기존 idempotency key와 상태 조회로 확인합니다. **새 키로 다시 보내지 마세요** |
| Output Check 실패 | 미검사 항목과 함께 결과를 보고 재시도 한도 안에서 수정을 요청합니다 |
| `on_unavailable` 할당 거절 | 정상 결과입니다. 요구 수준을 낮추지 말고 측정 실패한 통제를 고치세요 |
| `measured`가 `failed`·`unknown` | 요구 수준을 낮춰 우회하지 말고 실패한 통제를 고치세요 |
| 같은 보안 실패 반복 | 반복 실행은 고장 난 의존성의 수리를 대신하지 않습니다 |

## 8.5 보관 기간

```yaml
# plugness.yaml (일부)
spec:
  retention: {trail: 1825d, ledger: 1825d, sessions: 90d, payload: redacted}
```

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `trail` | `365d` | Action Trail 보관 기간 |
| `ledger` | `365d` | Task Ledger 보관 기간 |
| `sessions` | `30d` | 세션 기록·작업 파일 보관 기간 |
| `payload` | `redacted` | 입력·결과 원문의 저장 형태: `full`(원문), `redacted`(가림), `hash_only`(해시만) |

- 규제 요건으로 기간이 정해져 있으면 그 값에 맞추세요.
- `payload: full`은 원문이 남으므로 개인정보·비밀값이 포함될 수 있습니다. 꼭 필요할 때만 쓰세요.

## 8.6 중단에서 이어가기

### 재개

```sh
plugness ledger show orm-mig.11      # 세션 ID와 상태 확인
plugness run --resume s-mig-11       # 이전 대화와 Workcell에서 이어 감
```

`plugness serve`는 중단된 작업을 스스로 다시 실행하므로 이 명령이 필요 없습니다. `plugness run`으로 시작한 작업이 중단됐을 때 쓰며 시한은 `--timeout`으로 줄 수 있습니다.

- `run`은 시작할 때 끊긴 세션을 찾아 작업을 대기열로 돌려놓고 이어 갑니다. 이전 프로세스가 아직 살아 있으면 `resume_not_queued`로 거부합니다.
- 새 시도는 같은 Workcell에서 이전 대화를 이어 받습니다. 호스트가 대화를 이어 줄 수 없으면 Brief와 Ledger의 요약으로 새 대화를 시작합니다.
- 재개는 **Ledger에 저장된 세션 ID**로만 합니다.
- Blueprint 해시를 다시 계산해서 다르면 재개를 거부합니다(PLG-9067). 역할 정의가 바뀌었다면 새 시도를 시작하세요.
- 세션 ID가 없는 `queued` 작업은 재개할 수 없으므로(PLG-9066) 새 시도로 시작하세요.
- 재개되면 Handle 대응이 compare-and-set으로 새 세션을 가리킵니다. 다른 프로세스가 먼저 바꿨으면 실패합니다.
- 진행 중이던 외부 쓰기의 결과가 불확실하면 작업은 `reconcile`로 가고 선언된 상태 조회로 확인됩니다.

### Main Agent가 죽었을 때

- 하위 작업의 상태는 Ledger에 있으므로 사라지지 않습니다. 재개한 Main은 `plugness_status`로 자기 하위 작업을 다시 확인합니다.
- 사람의 승인이나 다른 Agent의 답을 기다리던 중에 프로세스가 죽은 작업은 `failed(host_lost)`가 됩니다. 기다리던 호출을 되살릴 수 없기 때문입니다.
- 이전 Main의 요청이 늦게 도착하면 epoch가 달라 거부됩니다(PLG-9059). 두 Main이 같은 작업을 동시에 조정하지 않습니다.

### 데몬과 저장소

- 데몬이 시작할 때 복구 절차를 먼저 실행합니다. 실패하면 데몬이 시작하지 않습니다(PLG-9065).
- 강제 종료 뒤 남은 Knowledge 버전 고정은 보수적으로 유지됩니다.
- 사용 중인 스냅샷, Workcell, SQLite DB, 잠금 파일을 수동으로 지우지 마세요. 프로세스 종료와 소유권을 확인한 뒤 보관 정책으로 정리합니다.
- Workcell은 diff를 Artifact Store에 저장한 다음에만 지워집니다. 저장에 실패하면 남습니다(PLG-9063).
