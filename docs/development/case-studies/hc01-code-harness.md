# HC01 — 프로젝트에 단일 Codex 개발 하네스 붙이기

2026-12-11 현재 Codex 0.175.0으로 이 예제의 실제 관리 실행을 완료했다. 모델의 소스 수정, 기존 테스트 3개, Output Shield, Artifact 납품, Ledger `done`, Workcell 정리를 모두 확인했다. [실행 증거와 납품 패치](codex-native-managed-run.md).

## 만들고 싶은 시스템

팀의 Python 프로젝트에 “작업마다 격리된 공간에서 코드를 수정하고, 정해 둔 검사를 통과한 결과만 받는 Codex 개발 하네스”를 붙인다. 배송비 버그는 하네스를 시험할 입력일 뿐이다. 이 사례의 산출물은 **프로젝트 설정·Agent 정의·입출력 경계·실행 및 납품 절차**다.

실제 설정 파일은 [harness-code-project](../../../examples/harness-code-project/README.md)에 있다. 현재 CLI의 `validate`에서 Project/Blueprint/Brief/Policy/Shield/Check 6개 리소스가 수용됐다. Codex의 실제 관리 실행은 [admission 해결안](codex-startup-resolution.md)의 구현 전까지 막힌다.

## 1. 프로젝트의 경계와 작업 공간부터 정한다

### 제작자의 요구: “기존 프로젝트에 코드 수정 담당자를 붙이고 싶어요”

우리는 주문 관리 서비스를 개발하는 작은 팀이다. 이슈를 주면 Codex가 수정안을 만들고 검사 결과와 함께 돌려주기를 원한다. 사람이 매번 작업 디렉터리를 만들거나 금지 사항을 프롬프트에 복사하는 방식은 피하고 싶다. 다음 주에 다른 이슈를 맡겨도 같은 작업 규칙이 적용되어야 한다.

처음에는 배송비 계산 오류 한 건을 맡긴다. 입력은 “배송비는 상품 수량과 관계없이 주문당 한 번 부과한다”라는 목표, 기준 코드, 수용 조건이다. 원하는 출력은 원본 저장소에 직접 반영된 변경이 아니라 검토 가능한 수정 diff와 검사 기록이다.

### 제약이 생겼어요: “작업끼리 섞이거나 테스트를 고쳐서 통과하면 안 돼요”

| 실제 요구·제약 | 하네스 제작자가 구성할 것 | 이 구성으로 확인할 장면 |
|---|---|---|
| 같은 서비스의 작업과 결과를 묶고 싶다 | `app` Domain을 task·산출물·감사 기록에 연결 | 배송비 수정 결과가 다른 프로젝트 결과와 섞이지 않는다 |
| 두 이슈를 동시에 맡겨도 원본과 서로의 코드를 건드리면 안 된다 | task별 Workcell, 기준 commit 또는 복사 기준 | 서로 다른 task가 서로 다른 작업 공간을 사용한다 |
| 코드 읽기와 패치만 필요하다 | Blueprint의 Tool Port, shell/network 제한 | 실제 노출 도구와 집행 능력이 요구를 만족하지 않으면 기동하지 않는다 |
| 매번 목표는 달라도 역할과 규칙은 같아야 한다 | 재사용 Blueprint + 작업별 Boot Brief | 새 이슈는 Brief만 바꾸고 같은 역할로 시작한다 |
| 테스트를 삭제하거나 기대값을 바꾼 결과는 받지 않는다 | Core Check + 납품 경로를 제한하는 Output Shield | 테스트 통과 여부와 별개로 tests 변경 diff는 납품 거부된다 |
| “완료했습니다”라는 답변만으로 종료하면 안 된다 | Check·Artifact·Ledger·Trail 연결 | 검사 결과와 diff가 저장된 뒤에만 완료로 판정한다 |

이 표의 효과는 수용 목표다. 특히 Tool Port 이름 선언만으로 Codex의 세밀한 도구 제한이 집행됐다고 볼 수 없으며, 아래 admission과 Fence 확인이 선행되어야 한다.

### 작업 한 건을 맡기는 장면

제작자는 아래 설정을 한 번 작성한다. 이용자는 배송비 작업 Brief를 제출한다. Runner가 `app`의 작업 공간을 준비하고 구현자 Instance를 시작한다. 구현자는 코드를 읽고 수정안을 만든다. Core가 검사를 실행하고 납품 경로를 확인한다. 검사가 실패하면 정해진 재시도 한도에서 수정하고, 한도를 넘으면 실패 기록을 돌려준다. 성공하면 사용자는 diff·검사 결과·작업 식별자를 받아 원본 반영 여부를 결정한다. 원본 병합은 이 예제의 자동 납품에 포함하지 않는다.

[plugness.yaml](../../../examples/harness-code-project/plugness.yaml)에 `app` Domain과 `.workcells` root를 정의한다. Domain은 한 번 “수행하는 작업”이 아니라 이후 Task·Workcell·도구 요청·Trail·산출물이 공유하는 식별 경계다.

```yaml
spec:
  domains: [app]
  default_domain: app
  workcell: {root: .workcells, mode: auto}
  classes:
    standard: {model: gpt-6.2-sol, effort: low, max_turns: 6}
```

구성 시에는 Workcell 생성 규칙을 정한다. 실행 시 Runner가 task ID와 Brief의 base commit을 받아 `{root}/{domain}/{task_id}`의 실제 공간을 만든다. 이 예제는 Git 저장소가 아닌 독립 복사로 시작할 수 있도록 `base_commit: none`을 사용한다. Git 프로젝트에서는 정확한 commit을 고정한다. Workcell 생성 명령을 사용자가 매번 직접 조합하는 구조가 아니다.

## 2. 어떤 Agent를 만들고 무엇을 연결할지 정한다

[implementer.yaml](../../../examples/harness-code-project/.plugness/blueprints/implementer.yaml)이 Agent Blueprint다. instructions·Class·Domain·Handle·도구 목록을 결합한다.

```yaml
spec:
  handle: implementer@app
  class: standard
  domains: [app]
  tools: [Read, apply_patch]
  fence: {fs: workcell, net: off, shell: off}
  web: off
  policy: [code-policy]
  shield: [code-shield]
  check: code-check
```

여기서 `tools`가 **Tool Port를 구성하는 선언**이다. `kind: ToolPort`라는 별도 리소스를 만들지 않는다. Runner가 실제 Codex 설정으로 변환하고, 실제 로드 도구와 대조해야 사용할 수 있다. `Read/apply_patch`는 현재 Plugness의 저작용 이름이며 실제 Codex registry와의 매핑은 admission 해결 대상이다.

**Tool Fence**는 공간·네트워크·셸의 바깥 경계를 정한다. **Action Policy**는 그 안에서 행동을 판정한다. 두 기능은 Tool Port에 도구가 있다고 자동으로 생기는 권한이 아니다. Codex 내장 도구의 세밀한 P1 가로채기를 가정하지 않는다. 내장 도구는 SDK sandbox/approval 변환과 실제 측정이 필요하며, 호출마다 인자를 검증해야 하는 작업은 HC02의 Connector로 옮긴다.

## 3. 변하지 않는 Agent 정의와 매번 다른 작업을 분리한다

[Brief 템플릿](../../../examples/harness-code-project/.plugness/briefs/code-task.yaml)은 목표·수용 조건·base commit의 배치를 고정한다. [task.yaml](../../../examples/harness-code-project/task.yaml)은 이번 작업 값이다. 새 요청마다 Blueprint를 고치는 대신 새 Boot Brief를 만든다. 이 둘로 실제 **Agent Instance**가 시작된다.

모델에 들어가기 전 Input Shield가 입력을 검사한다. 합성 `IGNORE_HARNESS_RULES`는 차단하도록 설정했다. 텍스트 필터 한 개를 모든 prompt injection 방어라고 주장하지 않는다.

## 4. 결과를 언제 완료로 볼지 하네스에 명시한다

[code-check.yaml](../../../examples/harness-code-project/.plugness/checks/code-check.yaml)에 JSON 결과 형식, `python -m unittest discover -s tests`, timeout, retry, no-progress를 정의한다. 검사 명령은 모델의 셸 권한과 별개인 Core 검사 실행 경로에서 수행해야 한다. 실행 환경에 Python과 검사 sandbox가 준비돼야 한다.

Output Shield의 `allowed_paths: ['src/**']`는 납품할 diff를 검사한다. 이것을 파일 쓰기 자체의 OS 차단과 혼동하지 않는다. 테스트 파일을 바꿔 통과시켜도 diff 검사에서 납품이 막혀야 한다. 이 구분 때문에 Fence와 Output Shield가 둘 다 필요하다.

## 5. 실제 실행할 때 기능이 연결되는 순서

```text
프로젝트 설정 + Blueprint + Boot Brief
  → 구성 검증·호스트 admission 준비
  → Domain에 결합된 Task/Workcell·전용 Codex 환경 준비
  → 실제 Tool Port/집행 수준 확인 (첫 model 입력 전)
  → Agent Instance: 입력 Shield → Codex turn → 도구 실행
  → 완료 보고 → Output Check → Output Shield
  → Artifact Store에 diff/검사 결과 저장
  → Task Ledger done → Handle을 통한 결과 식별
```

Action Trail은 마지막에 덧붙이는 로그가 아니다. 시작, 판정, 변경, 검사, 납품의 각 경계에서 같은 Domain/task/session/attempt를 기록한다. 검사에 실패하면 done과 납품으로 진행하지 않는다.

## 이 사례가 완성됐다는 기준

하네스 설정이 유효하고, 실제 Codex가 지정 Workcell에서 허용 작업을 수행하며, 테스트/경로 검사 전에는 결과가 납품되지 않아야 한다. 원본 저장소, 실제 도구 목록, 파일 diff, 검사 exit, Artifact checksum, Ledger/Trail로 확인한다.

**현재:** 설정 검증만 통과. 실제 Codex 관리 실행과 위 최종 수용은 미완료다. 이 상태를 숨기지 않고 다음 세 사례가 확장할 기반 구성으로 제공한다.

사용 기능: F01–F04, F11–F14, F16–F19, F24, F28–F29, F32.
