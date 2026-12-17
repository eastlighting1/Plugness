# 10분 만에 따라 하는 Plugness 첫 실습

> 언어 : [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

이 실습은 **빈 폴더**와 **`uv add plugness`**만 있으면 외부 API 키나 Docker 없이도 끝까지 따라 할 수 있습니다. 7단계를 순서대로 실행하면서 Plugness의 핵심 매력 다섯 가지를 직접 눈으로 확인합니다.

- 위험한 설정을 실행 전에 차단하는 정적 검증 (`PLG-6001`)
- 팩 기본 정책을 유지하면서 나만의 `.env` 차단 규칙 덧붙이기 (`$prepend`)
- grep 대신 정책 코어가 직접 답해 주는 설정 조회와 출처 추적 (`read`)
- 불변 Golden Image 고정, 변조 탐지, 필드 단위 비교 (`freeze`, `golden verify`, `diff`)
- YAML을 온톨로지(Turtle)로 변환해도 완전히 같은 스냅샷 ID가 나오는 무손실 동등성 (`convert`)

```mermaid
flowchart LR
    S1["1. 초기화·검증"] --> S2["2. PLG-6001 차단 체험"]
    S2 --> S3["3. .env 차단 Policy 추가"]
    S3 --> S4["4. Reader 출처 추적"]
    S4 --> S5["5. Golden Image · Diff"]
    S5 --> S6["6. YAML → Ontology 변환"]
    S6 --> S7["7. Plan · Python API"]
```

## 준비 : 빈 폴더에 Plugness 설치하기

빈 디렉터리를 만들고 `uv`로 `plugness`를 설치합니다(Windows x64, Python 3.11 이상).

```sh
mkdir plugness-lab
cd plugness-lab
uv init --no-readme
uv add plugness
uv run plugness --version
```

버전 번호(예 : `0.1.6`)가 출력되면 준비 완료입니다.

## 1단계 : 프리셋으로 첫 프로젝트 만들고 검증하기

`readonly` 프리셋으로 `my-agent` 프로젝트를 초기화하고 팩 잠금과 검증을 실행합니다.

```sh
mkdir my-agent
uv run plugness --root my-agent init --frontend yaml --preset readonly
uv run plugness --root my-agent pack lock
uv run plugness --root my-agent validate
```

`plugness.yaml`과 `.plugness/blueprints/explorer.yaml` 두 파일이 만들어지고, 검증이 통과하면 불변 스냅샷 ID가 출력됩니다.

```text
Snapshot sha256:79cc3a761630329831459ba4fbbf4a967db8e0f2c8c3de2c0df56b481577ffdd
```

`.plugness/blueprints/explorer.yaml`을 열어 보면 단 8줄짜리 깔끔한 정의를 볼 수 있습니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: explorer
spec:
  tools: [Read]
  instructions: |
    Explore the project and report findings without changing files.
```

## 2단계 : 위험한 설정을 넣어 보고 실행 전에 막히는 경험하기

`readonly` 프리셋은 파일 시스템을 읽기 전용(`fence.fs: read_only`)으로 묶어 둡니다. 여기에 실수로 쓰기 도구 `Write`를 추가하면 어떤 일이 벌어질까요?

`my-agent/.plugness/blueprints/explorer.yaml`의 `tools` 줄을 아래처럼 고친 뒤 다시 `validate`를 실행합니다.

```yaml
  tools: [Read, Write]
```

```sh
uv run plugness --root my-agent validate
```

모델을 한 번도 호출하기 전에 `PLG-6001` 오류로 즉시 차단됩니다. 정확한 파일 위치와 수정 방법까지 함께 알려 줍니다.

```text
Configuration validation failed
.plugness/blueprints/explorer.yaml:6:3  error  PLG-6001
Blueprint "explorer" has fence.fs read_only but lists write tool "Write"
hint: remove "Write" from tools, or set fence.fs to workcell
more: plugness explain PLG-6001
```

오류 코드의 상세 원인은 CLI에서 바로 조회할 수 있습니다.

```sh
uv run plugness --root my-agent explain PLG-6001
```

확인했으면 `explorer.yaml`의 `tools`를 다시 `tools: [Read]`로 되돌려 놓으세요.

## 3단계 : `.env` 읽기를 막는 나만의 Policy 추가하기

이제 읽기 전용 Agent라도 비밀값이 든 `.env` 파일은 절대 읽지 못하도록 Policy를 추가해 봅니다.

`my-agent/.plugness/policies/block-env.yaml` 파일을 새로 만들고 아래 내용을 넣습니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata:
  name: block-env
spec:
  rules:
    - id: deny-dotenv
      tool: Read
      match: {path: {glob: ["**/.env*"]}}
      decide: deny
      reason: Secrets files must never be read by the agent.
```

그다음 `my-agent/.plugness/blueprints/explorer.yaml` 맨 아래에 `policy`를 연결합니다.

여기서 `$prepend`를 쓰면 팩이 원래 제공하던 `readonly-policy`를 지우지 않고 **앞에** 우리 규칙을 끼워 넣을 수 있습니다. Policy는 앞선 `deny`가 뒤의 `allow`보다 우선하므로, `.env` 읽기는 항상 먼저 차단됩니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: explorer
spec:
  tools: [Read]
  instructions: |
    Explore the project and report findings without changing files.
  policy:
    $prepend: [block-env]
```

다시 검증하면 새 정책이 반영된 새로운 스냅샷 ID가 나옵니다.

```sh
uv run plugness --root my-agent validate
```

## 4단계 : Reader로 최종 병합 결과와 출처 추적하기

`explorer.yaml` 안에는 `fence.fs: read_only`라고 적은 적이 없는데, 2단계에서는 어떻게 그 충돌을 알았을까요?

Reader로 병합된 최종 설정과 값의 출처를 직접 물어보면 바로 답이 나옵니다.

```sh
# 1. 병합이 끝난 explorer의 최종 유효 설정 확인
uv run plugness --root my-agent read effective_config --role explorer

# 2. fence.fs 값이 정확히 어디서 왔는지 추적
uv run plugness --root my-agent read provenance --key "Blueprint/explorer:spec.fence.fs"
```

`effective_config` 출력에서는 `policy`가 `["block-env", "readonly-policy"]` 순서로 병합된 것을 볼 수 있고, `provenance` 출력에서는 `fence.fs`가 `plugness:pack/readonly@1` 팩에서 내려왔다는 사실을 정확히 확인할 수 있습니다.

```json
{
  "key_path": "spec.fence.fs",
  "kind": "Blueprint",
  "name": "explorer",
  "origin": {
    "keyPath": "spec.fence.fs",
    "layer": "pack",
    "source": "plugness:pack/readonly@1"
  }
}
```

## 5단계 : Golden Image 고정, 드리프트 탐지, 필드 단위 Diff

검증이 끝난 설정을 배포 전 불변 이미지로 고정(`freeze`)하고, 누군가 파일을 1줄 바꿨을 때 어떻게 잡아내는지 확인합니다.

```sh
# 1. 현재 구성을 Golden Image로 고정 (출력된 sha256:... ID를 복사해 둡니다)
uv run plugness --root my-agent freeze

# 2. 현재 소스와 일치하는지 검증 (일치하면 종료 코드 0)
uv run plugness --root my-agent golden verify <GOLDEN_ID_1>
```

이제 `explorer.yaml`의 `tools: [Read]`를 `tools: [Read, Grep]`으로 바꾼 뒤 다시 검증해 봅니다.

```sh
# 3. 변경 후 다시 검증 -> PLG-8201 오류와 종료 코드 10으로 드리프트 탐지
uv run plugness --root my-agent golden verify <GOLDEN_ID_1>
```

새 상태로 한 번 더 `freeze`한 뒤 `diff`를 돌리면, 바뀐 파일이 아니라 **정확히 어떤 리소스의 어떤 필드가 달라졌는지** 한눈에 보여 줍니다.

```sh
uv run plugness --root my-agent freeze
uv run plugness --root my-agent diff <GOLDEN_ID_1> <GOLDEN_ID_2>
```

```text
  changed  Blueprint/explorer spec.tools
           + "Grep"
The configuration is different.
```

## 6단계 : YAML을 온톨로지(Turtle)로 무손실 변환하기

Plugness의 가장 독특한 특징 중 하나는 YAML과 RDF/Turtle 온톨로지가 **완전히 같은 정규 IR**로 컴파일된다는 점입니다. 방금 만든 YAML 프로젝트를 온톨로지로 변환해 보세요.

```sh
uv run plugness --root my-agent convert --to onto --out onto-copy
```

변환된 `my-agent/onto-copy/` 안에는 `.ttl` 파일들이 생성됩니다. 이제 원본 YAML 프로젝트와 변환된 온톨로지 프로젝트를 각각 `validate`해 스냅샷 ID를 비교해 보세요.

```sh
uv run plugness --root my-agent validate
uv run plugness --root my-agent/onto-copy validate
```

두 명령이 **한 글자도 다르지 않은 동일한 `Snapshot sha256:...`**을 출력합니다. 표기법이 달라도 의미가 같으면 코어가 완전히 같은 정책으로 판정한다는 뜻입니다.

## 7단계 : 호스트 계획 확인과 Python 코드에서 호출하기

마지막으로 실제 호스트(Codex 또는 Claude Code)에 올릴 때 필요한 격리 수준과 생성될 파일을 미리 확인합니다.

```sh
uv run plugness --root my-agent plan --host codex
```

```text
explorer
  fence   required none  achievable L3 (container)  ok
  egress  required L1    achievable L3 (container)  ok
  policy  required none  achievable L2 (decided by Plugness)  ok
  Plugness tools  plugness_hub_send, plugness_read, plugness_report_done, plugness_status
```

CLI뿐 아니라 Python 코드에서도 똑같은 Rust 코어를 직접 호출할 수 있습니다. 이 폴더의 [`check.py`](check.py)를 복사해 실행해 보세요.

```sh
uv run python check.py ./my-agent
```

```text
Snapshot ID : sha256:...
Fence fs    : read_only
Tools       : ['Read', 'Grep']
Policies    : ['block-env', 'readonly-policy']
```

## 다음 단계

- 실제 호스트(`claude` 또는 `codex`)를 연결해 Agent 세션을 실행하려면 [1장. 시작하기](../../docs/user/ecosystem/01-getting-started.md)를 이어서 보세요.
- 여러 Agent가 협업하는 실전 구성이 궁금하다면 [CS-A 처음으로 Agent 팀에 버그 수정을 맡기기](../../docs/user/case-studies/cs-a-first-agent-team.md)를 추천합니다.
