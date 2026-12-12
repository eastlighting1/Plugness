# 1. 시작하기

이 장에서는 프로젝트를 만들고, 설정을 검증하고, 첫 Agent를 실행하기까지의 흐름을 설명한다. 이후 장에서 쓰는 공통 개념(파일 배치, 설정 병합, 스냅샷, Reader)도 여기서 다룬다.

## 1.1 준비물

| 준비물 | 용도 |
|---|---|
| `plugness` 실행 파일 | 모든 명령의 진입점 |
| `plugness-frontend-yaml`, `plugness-frontend-onto` | YAML·ontology 설정을 읽는 frontend |
| `frontends.lock` | frontend 바이너리의 SHA-256 고정 |
| host manifest | 실행할 호스트(Claude Code, Codex)의 계약 |
| 호스트 CLI | 실제 Agent를 실행할 `claude` 또는 `codex` |

네 가지 Plugness 파일은 같은 bundle에서 가져온다. bundle을 만드는 방법은 [YAML 가이드](../yaml.md#실행-준비)에 있다.

라이브러리로 쓰려면 Node 패키지 `plugness`를 쓴다. CLI와 라이브러리는 같은 코어를 쓰므로 판정 결과가 같다.

## 1.2 프로젝트의 파일 배치

```text
my-project/
├── plugness.yaml              # Project: 프로젝트 전체 설정 (필수, 하나만)
├── .plugness/
│   ├── blueprints/            # Blueprint: Agent 역할
│   ├── briefs/                # Brief: 작업 템플릿
│   ├── policies/              # Policy: 도구 호출 판정 규칙
│   ├── shields/               # Shield: 입출력 검사
│   ├── checks/                # Check: 완료 조건
│   ├── connectors/            # Connector: 내부 서비스 연결
│   ├── egress/                # Egress: 외부 네트워크 허용 목록
│   ├── knowledge/             # Knowledge: 검색 인덱스 원천
│   ├── caches/                # Cache: 결과 재사용 규칙
│   ├── budgets/               # Budget: 비용 상한과 단가표
│   ├── routes/                # Routes: 요청 분류와 Agent 간 메시지 경로
│   ├── operations/            # Operations: 배정과 확장 파라미터
│   ├── watch/                 # Watch: 알람과 지표 내보내기
│   ├── live/                  # Live Config 저장소 (Plugness가 쓴다, git 제외)
│   └── state/                 # 스냅샷, 세션, Workcell (Plugness가 쓴다)
└── plugness_ext/              # Extension 코드 (선택)
```

로더는 위의 **종류별 폴더 13개**에서 `.yaml` 파일만 읽는다. 종류별 폴더 안에 하위 폴더를 만들면 오류(PLG-1007)다. 파일 이름은 자유이며, 리소스의 이름은 파일 안의 `metadata.name`이다.

다음 경우에는 `plugness.yaml`의 `spec.include`로 읽을 파일을 명시한다.

- Extension 선언 파일(`kind: Extension`). 종류별 폴더가 없다.
- 팀별 폴더처럼 종류별 폴더 밖에 둔 설정. `include`에는 파일 경로나 폴더 경로를 쓴다. 폴더를 쓰면 그 폴더 바로 아래의 `.yaml` 파일을 읽는다.

```yaml
spec:
  include:
    - .plugness/extensions/refund-limit.yaml   # 파일 하나
    - teams/payments/agents                    # 폴더 하나 (바로 아래 .yaml 전부)
```

> **주의.** 종류별 폴더가 아닌 곳(예: `.plugness/routes.yaml`, `.plugness/misc/`)에 둔 파일은 `include`하지 않으면 **읽히지 않는다.** 다른 리소스가 그 이름을 참조하면 PLG-4001(참조 대상 없음)이 나지만, 아무도 참조하지 않는 Routes·Watch 같은 리소스는 조용히 빠진다. 위치를 바꿨다면 `plugness read list`로 실제로 읽힌 리소스를 확인한다.

모든 리소스는 같은 머리말을 가진다.

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint            # 리소스 종류
metadata: {name: reviewer} # 리소스 이름 (같은 종류 안에서 유일)
spec: {...}                # 종류별 본문
```

## 1.3 첫 프로젝트 만들기

### preset으로 시작

```powershell
plugness --root my-project init --preset readonly
```

preset은 일곱 가지다: `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`. 각각의 의미는 [Presets](../presets.md)에 있다. 생성된 파일은 출발점일 뿐이므로 열어서 읽고 고친다.

### 직접 작성

가장 작은 실행 가능한 구성은 Project 하나와 Blueprint 하나다.

```yaml
# plugness.yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata: {name: hello}
spec:
  domains:
    - id: main
  classes:
    standard: {model: claude-sonnet-5-5, max_turns: 10}
```

```yaml
# .plugness/blueprints/reader.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: reader}
spec:
  purpose: 저장소를 읽고 구조를 요약한다.
  instructions: Read the repository and summarize its structure. Do not modify files.
  domains: [main]
  tools: [Read]
  fence: {fs: read_only, net: off, shell: off}
  policy: [read-only]
  shield: [basic]
```

```yaml
# .plugness/policies/read-only.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: read-only}
spec:
  rules:
    - {id: read, tool: Read, decide: allow}
```

```yaml
# .plugness/shields/basic.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: basic}
spec: {}
```

이 구성에서 알아 둘 점은 다음과 같다.

- `Project.spec.domains`와 `classes`는 필수다. Agent는 반드시 하나 이상의 Domain에 속하고, 모델은 Class를 통해서만 고른다.
- Blueprint의 `shield`를 생략하면 기본값 `[shield-basic]`이 들어간다. 이 이름은 `shield-basic` pack을 쓸 때만 존재한다. pack을 쓰지 않으면 Shield를 직접 만들고 명시한다. 그렇지 않으면 PLG-4001이 난다.
- `tools`에는 호스트 내장 도구 이름을 쓴다. 호스트마다 목록이 다르다(Claude Code: `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, `NotebookEdit` / Codex: `Read`, `apply_patch`, `PowerShell`, `cmd`). `validate`는 모든 호스트의 합집합으로 검사하고, `plan`·`apply`는 고른 호스트의 목록으로 다시 검사한다. 두 호스트에서 모두 쓰려면 공통 도구(`Read`)나 Connector 도구만 쓴다.
- Policy 규칙에 없는 도구 호출은 거부된다(기본 거부). `tools`에 넣은 도구라도 허용 규칙이 없으면 쓸 수 없다.

## 1.4 검증에서 실행까지

```text
validate ─→ plan ─→ doctor --probe ─→ apply ─→ run
설정 검사    요구 수준   호스트 실측        호스트 설정     세션 시작
```

| 단계 | 명령 | 확인하는 것 | 확인하지 않는 것 |
|---|---|---|---|
| 검증 | `plugness validate` | 스키마, 참조, 충돌, 상한 초과. 통과하면 스냅샷 ID 출력 | 호스트가 실제로 통제를 집행하는지 |
| 계획 | `plugness plan --host codex` | Blueprint가 요구하는 집행 수준(Required)과 호스트 계약상 가능한 수준(Achievable) | 실측 결과 |
| 실측 | `plugness doctor --host codex --probe --require L3` | 이 호스트 버전과 설정에서 차단이 실제로 일어나는지 | 다른 호스트·버전 |
| 적용 | `plugness apply --host codex` | 호스트용 설정 파일을 생성하고 관리 | — |
| 실행 | `plugness run reader --brief tasks/summary.yaml --host codex` | 세션 시작 | — |

`validate`의 출력은 둘 중 하나다.

```text
Snapshot sha256:c5b8c31ef0abaf2f7207745fd456a61f6a92fc170a0dab8590201e3ca7cc46d9
```

```text
Configuration validation failed
.plugness/blueprints/reviewer.yaml:13:3  error  PLG-6001
Blueprint "reviewer" has fence.fs read_only but lists write tool "apply_patch"
hint: remove "apply_patch" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

오류는 파일·줄·열, 코드, 원인, 힌트를 함께 보여준다. `plugness explain PLG-6001`로 코드의 원인과 해결 방법을 본다. 자주 보는 코드는 [부록](09-appendix.md#자주-보는-오류-코드)에 있다.

> **경고는 스냅샷을 막지 않는다.** 경고(예: PLG-6014 쓰기 도구의 상태 조회 누락, PLG-6021 확장 코드 미고정)가 있어도 스냅샷은 만들어진다. 하지만 경고는 대부분 운영 중 사고로 이어지는 빈틈이므로 고친다.

> **진단 없는 실패.** 현재 빌드에서 Extension의 `code_sha256`이 실제 코드와 다르면 `Configuration validation failed`만 출력하고 진단을 보여주지 않는다. 오류 목록 없이 실패하면 먼저 확장 해시를 의심한다([4.6](04-connect-outside.md#46-extension)).

> **선언은 집행이 아니다.** `validate`가 통과했다고 호스트가 쓰기를 막는다는 뜻은 아니다. 실제 차단은 `doctor --probe`가 측정한다. 측정 수준이 Blueprint의 요구 수준보다 낮으면 세션이 시작되지 않는다([3장](03-boundaries.md#31-집행-수준-l0l3)).

## 1.5 설정 병합

하나의 Agent에 적용되는 설정은 여러 층에서 온다. 병합 순서는 고정이다.

```text
Plugness 기본값 → pack(use:) → plugness.yaml → Blueprint → 실행 인자(--set)
```

- 뒤의 값이 앞의 값을 덮어쓴다.
- 단, `Project.spec.limits`(회사·프로젝트 상한)를 넘는 값은 덮어쓰지 않고 **구성 오류**(PLG-5101)가 된다. 값을 몰래 잘라 내지 않는다.
- 상한이 있는 항목을 Blueprint에서 생략해도 오류(PLG-5102)다. "안 적으면 기본값"이 상한을 우회하는 길이 되지 않게 하기 위해서다.
- 사용자 전역 설정(`~/.claude`, `~/.codex`)은 읽지 않는다. 같은 저장소면 누가 실행해도 같은 설정이 나온다.
- 해석할 수 없는 충돌(예: 같은 대상에 읽기 전용과 쓰기 필수)은 파일 순서로 해결하지 않고 오류로 알린다(PLG-5003, PLG-6001).

값이 어디서 왔는지는 `provenance`로 본다.

```powershell
plugness read provenance --key "Blueprint/reader:spec.fence.fs"
```

```text
{
  "status": "ok",
  "result": {"entries": [{"kind": "Blueprint", "name": "reader", "key_path": "spec.fence.fs",
    "origin": {"layer": "blueprint", "source": ".plugness/blueprints/reader.yaml", "line": 10, "column": 11}}]},
  "runtime_application": "not_checked",
  "snapshot_id": "sha256:b363ae61…"
}
```

키는 `<Kind>/<이름>:spec.<키 경로>` 형식으로 쓴다. Live Config와 같은 형식이다. 응답의 `runtime_application: not_checked`는 "선언된 값이며 호스트 적용 여부는 확인하지 않았다"는 뜻이다.

## 1.6 스냅샷

`validate`를 통과한 설정은 **변경할 수 없는 스냅샷**이 된다. 스냅샷 ID는 원본 파일, 참조 파일, 스키마 버전, 해석기 버전의 내용으로 계산한 해시다.

- 세션은 시작할 때 스냅샷 하나에 고정된다. 실행 중에 YAML을 고쳐도 그 세션은 영향을 받지 않는다.
- 적용 후 YAML을 바꾸고 다시 `apply`하지 않으면, 새 세션은 PLG-9003(설정이 스냅샷 이후 바뀜)으로 시작을 거부한다.
- 세션 중에 바꿀 수 있는 항목은 Live Config로만 바꾼다([7장](07-intervene-live.md)).

## 1.7 Reader: 설정을 묻는 길

**Reader**는 검증된 스냅샷에서 설정을 구조적으로 조회하는 읽기 전용 기능이다. 사람은 CLI로, Agent는 자동으로 주어지는 `plugness_read` 도구로 쓴다. YAML 파일을 grep하는 대신 Reader를 쓰는 이유는 다음과 같다.

- 문자열 검색으로는 값이 어느 역할·조건에 속하는지, 병합 후 최종값이 무엇인지 알 수 없다.
- Reader는 Plugness가 실행에 쓰는 것과 **같은 해석기**로 답한다. 조회 결과와 실행 구성이 어긋나지 않는다.
- 설정을 읽는 동안 도구를 실행하거나 원격 자료를 가져오지 않는다.

| 연산 | 질문 | 예 |
|---|---|---|
| `role` | 이 역할은 무엇이고 무엇과 연결되나? | `plugness read role --role reviewer` |
| `effective_config` | 병합이 끝난 최종 설정은? | `plugness read effective_config --role reviewer` |
| `provenance` | 이 값은 어느 파일·층에서 왔나? | `plugness read provenance --key "Blueprint/reviewer:spec.tools"` |
| `run_config` | 특정 실행에 고정된 스냅샷, Fingerprint, 반영된 Live revision은? | `plugness read run_config --snapshot sha256:…` |
| `diagnostics` | 지금 설정의 오류·경고는? | `plugness read diagnostics` |
| `list` | 어떤 리소스가 읽혔나? | `plugness read list --kind Blueprint` |

모든 응답은 같은 봉투를 쓴다: `status`, `cause`, `result`, `complete`(목록이 잘렸는지), `cursor`(다음 쪽), `snapshot_id`, `runtime_application`.

Reader가 답하지 못할 때는 원인을 구분해서 돌려준다: `absent`(없음, PLG-9053), `config_error`(설정 오류, PLG-9054), `access_denied`(권한 없음, PLG-9055), `reader_failure`(내부 실패, PLG-9056). 빈 목록을 "제한 없음"으로 착각하지 않도록, 실패를 빈 결과로 바꾸지 않는다.

> **주의.** Reader는 선언된 설정을 보여준다. "YAML에 `read_only`가 있다"는 "호스트가 쓰기를 실제로 막았다"와 다르다. 실제 적용 상태는 `doctor`의 측정 결과와 실행 기록(`run_config`, Action Trail)으로 확인한다.

## 1.8 이 장의 명령 요약

```text
plugness init --preset NAME             프로젝트 초기 파일 생성
plugness validate                       설정 검증, 스냅샷 ID 출력
plugness plan --host claude|codex       요구·가능 집행 수준 확인
plugness doctor --host H --probe --require L3   호스트 실측
plugness apply --host claude|codex      호스트 설정 적용
plugness run BLUEPRINT --brief FILE --host H    세션 시작
plugness read OPERATION [--role R] [--snapshot ID]   설정 조회
plugness explain PLG-nnnn               오류 코드 설명
```
