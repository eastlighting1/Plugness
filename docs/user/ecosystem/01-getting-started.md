# 1. 시작하기

> 언어: [English](../../en/ecosystem/01-getting-started.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/01-getting-started.md)

이 장에서는 프로젝트를 만들고, 설정을 검증한 뒤 첫 Agent를 실행하기까지의 흐름을 설명합니다. 이후 장에서 쓰는 공통 개념(파일 배치, 설정 병합, 스냅샷, Reader)도 여기서 다룹니다.

## 1.1 준비물

Plugness를 실행하려면 같은 bundle에서 제공하는 네 가지 파일과 실제 Agent를 구동할 호스트 CLI가 필요합니다. 모든 명령의 진입점인 `plugness` 실행 파일, YAML과 ontology 설정을 읽어 들이는 `plugness-frontend-yaml`·`plugness-frontend-onto`, frontend 바이너리의 SHA-256 해시를 고정하는 `frontends.lock`, 그리고 실행할 호스트(Claude Code, Codex)의 계약을 담은 host manifest가 한 묶음으로 동작합니다. 여기에 실제 세션을 띄울 호스트 CLI(`claude` 또는 `codex`)를 준비하면 됩니다. bundle을 만드는 방법은 [YAML 가이드](../yaml.md#실행-준비)에 있습니다.

CLI 대신 라이브러리로 직접 통합하려면 Node 패키지 `plugness`나 Python 패키지 `plugness`(`bindings/python`)를 사용합니다. CLI와 라이브러리는 같은 정책 코어를 공유하므로 동일한 입력에 대해 항상 같은 판정 결과를 돌려줍니다.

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
│   ├── live/                  # Live Config 저장소 (Plugness가 기록, git 제외)
│   └── state/                 # 스냅샷, 세션, Workcell (Plugness가 기록)
└── plugness_ext/              # Extension 코드 (선택)
```

로더는 위의 **종류별 폴더 13개**에서 `.yaml` 파일만 읽습니다. 종류별 폴더 안에 하위 폴더를 만들면 오류(`PLG-1007`)가 발생합니다. 파일 이름은 자유이며, 리소스의 이름은 파일 안의 `metadata.name`으로 결정합니다.

종류별 폴더가 없는 Extension 선언 파일(`kind: Extension`)이나 팀별 디렉터리처럼 종류별 폴더 밖에 둔 설정은 `plugness.yaml`의 `spec.include`에 명시해야 합니다. `include`에는 개별 파일 경로나 폴더 경로를 적을 수 있으며, 폴더를 지정하면 그 폴더 바로 아래의 `.yaml` 파일을 모두 읽습니다.

```yaml
spec:
  include:
    - .plugness/extensions/refund-limit.yaml   # 파일 하나
    - teams/payments/agents                    # 폴더 하나 (바로 아래 .yaml 전부)
```

> **주의.** 종류별 폴더가 아닌 곳(예: `.plugness/routes.yaml`, `.plugness/misc/`)에 둔 파일은 `include`하지 않으면 **읽히지 않습니다.** 다른 리소스가 그 이름을 참조하면 `PLG-4001`(참조 대상 없음)이 발생하지만, 아무도 참조하지 않는 Routes·Watch 같은 리소스는 조용히 빠집니다. 위치를 바꿨다면 `plugness read list`로 실제로 읽힌 리소스를 확인하세요.

모든 리소스는 같은 머리말을 가집니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint            # 리소스 종류
metadata: {name: reviewer} # 리소스 이름 (같은 종류 안에서 유일)
spec: {...}                # 종류별 본문
```

## 1.3 첫 프로젝트 만들기

### preset으로 시작

```sh
plugness --root my-project init --preset readonly
```

preset은 `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`의 일곱 가지가 있습니다. 각각의 구성은 [Presets](../presets.md)에 정리되어 있습니다. 생성된 파일은 출발점일 뿐이므로 직접 열어 내용을 읽고 프로젝트에 맞게 수정하세요.

### 직접 작성

가장 작은 실행 가능한 구성은 Project 하나와 Blueprint 하나에 최소 Policy와 Shield를 붙인 형태입니다.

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

이 최소 구성에는 네 가지 기본 규칙이 담겨 있습니다. 먼저 `Project.spec.domains`와 `classes`는 필수 항목입니다. 모든 Agent는 하나 이상의 Domain에 속해야 하며, 사용할 모델은 반드시 Class를 통해서만 선택합니다. 둘째로 Blueprint에서 `shield`를 생략하면 기본값 `[shield-basic]`이 들어가는데, 이 이름은 `shield-basic` pack을 불러왔을 때만 존재하므로 pack을 쓰지 않는다면 Shield를 직접 만들고 명시해야 `PLG-4001` 오류를 피할 수 있습니다.

셋째로 `tools`에는 호스트 내장 도구 이름을 적습니다. Claude Code는 `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob`, `Bash`, `WebFetch`, `NotebookEdit`을, Codex는 `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `PowerShell`, `cmd`, `WebFetch`를 제공합니다. `validate`는 모든 호스트의 합집합으로 검사하고, `plan`과 `apply`는 선택한 호스트의 목록으로 다시 검사합니다. 두 호스트에서 모두 쓰려면 공통 도구(`Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `WebFetch`)와 Connector 도구를 사용합니다. 같은 이름의 도구라도 입력 필드는 다릅니다. 파일 경로는 Claude에서 `file_path`, Codex에서 `path`이며 `apply_patch`는 양쪽 모두 `path`입니다. 마지막으로 Policy 규칙에 없는 도구 호출은 기본 거부되므로, `tools`에 넣은 도구라도 허용 규칙이 없으면 실행할 수 없습니다.

## 1.4 검증에서 실행까지

프로젝트 설정을 마친 뒤 세션을 시작하기까지는 검증, 계획, 실측, 적용, 실행의 다섯 단계를 거칩니다.

```mermaid
flowchart LR
    V["validate (설정 검사)"] --> P["plan (요구·가능 수준)"]
    P --> D["doctor --probe (호스트 실측)"]
    D --> A["apply (호스트 설정 적용)"]
    A --> R["run (세션 시작)"]
```

| 단계 | 명령 | 확인하는 것 | 확인하지 않는 것 |
|---|---|---|---|
| 검증 | `plugness validate` | 스키마, 참조, 충돌, 상한 초과. 통과하면 스냅샷 ID 출력 | 호스트가 실제로 통제를 집행하는지 |
| 계획 | `plugness plan --host codex` | Blueprint가 요구하는 집행 수준(Required)과 호스트 계약상 가능한 수준(Achievable) | 실측 결과 |
| 실측 | `plugness doctor --host codex --probe --require L3` | 이 호스트 버전과 설정에서 차단이 실제로 일어나는지 | 다른 호스트·버전 |
| 적용 | `plugness apply --host codex` | 바뀔 파일을 보여 주고 확인을 받은 뒤 기록(`--dry-run` 미리보기, `--yes` 무확인) | 실행 시점 호스트 변경 |
| 실행 | `plugness run reader --brief tasks/summary.yaml --host codex` | 검증·적용된 스냅샷으로 세션 시작 | 사후 결과 수용 판단 |

`plan`은 Blueprint마다 요구 수준과 가능한 수준을 비교하고, `apply`가 기록할 파일 목록을 미리 보여 줍니다.

```text
reviewer
  fence   required L3    achievable L3 (container)  ok
  egress  required L1    achievable L3 (container)  ok
  policy  required none  achievable L2 (decided by Plugness)  ok

Files that apply writes:
  create     .plugness/generated/bin/codex.exe
  create     .plugness/generated/bin/codex.launcher.json
  create     .plugness/generated/codex/config.toml
  create     AGENTS.md
Result: OK. Measure this host with: plugness doctor --host codex --probe
```

요구 수준에 닿지 못하는 Blueprint가 있으면 종료 코드 4와 `PLG-7001`로 끝납니다. `apply`를 다시 실행하면 바뀐 파일만 기록하며, 적용 후 수동으로 수정한 파일은 `plugness drift --host codex`로 찾을 수 있습니다. 터미널이 아닌 환경에서 `--yes` 없이 `apply`를 실행하면 아무것도 기록하지 않고 종료 코드 2로 끝납니다.

`validate`는 성공 시 스냅샷 ID를, 실패 시 상세 진단 결과를 출력합니다.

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

오류 출력에는 파일·줄·열, 오류 코드, 원인, 수정 힌트가 함께 표시됩니다. `plugness explain PLG-6001`로 코드의 원인과 해결 방법을 확인할 수 있으며, 자주 보는 코드는 [부록](09-appendix.md#자주-보는-오류-코드)에 정리되어 있습니다.

> **경고는 스냅샷을 막지 않습니다.** 경고(예: `PLG-6014` 쓰기 도구의 상태 조회 누락, `PLG-6021` 확장 코드 미고정)가 있어도 스냅샷은 만들어집니다. 하지만 경고는 대부분 운영 중 사고로 이어지는 빈틈이므로 수정하는 것이 좋습니다.

> **읽지 않는 파일.** YAML 파일은 종류별 폴더(`.plugness/blueprints/` 등)에 있거나 `spec.include`에 적혀야 읽힙니다. 다른 곳에 둔 파일은 경고 없이 무시됩니다.

> **선언은 집행이 아닙니다.** `validate`가 통과했다고 호스트가 쓰기를 막는다는 뜻은 아닙니다. 실제 차단은 `doctor --probe`로 측정합니다. 측정 수준이 Blueprint의 요구 수준보다 낮으면 세션이 시작되지 않습니다([3장](03-boundaries.md#31-집행-수준-l0l3)).

### 호스트 고르기

`--host`를 생략하면 Blueprint의 Class가 가리키는 모델의 제공사에 따라 호스트를 자동으로 정합니다. Claude 모델이면 Claude Code, GPT 모델이면 Codex가 선택되며, 위임된 작업과 `serve`가 시작하는 세션도 같은 규칙을 따릅니다. `--host`를 명시하면 같은 제공사의 모델을 쓰는 하위 Agent까지 해당 호스트에서 실행됩니다.

npm 패키지는 실행 파일을 사용자별 캐시 폴더(Windows `%LOCALAPPDATA%\plugness\runtime`, 그 밖에는 `~/.cache/plugness/runtime`)에 둡니다. `apply`가 기록한 설정이 이 파일을 가리키므로 사용 중에는 지우지 마세요. 지웠다면 `apply`를 다시 실행하세요.

### Codex에서 실행하기

`plugness run BLUEPRINT --brief FILE --host codex`는 설치된 Codex CLI를 시작합니다. 먼저 `codex login`으로 ChatGPT 계정에 로그인해야 하며 API 키 로그인은 지원하지 않습니다. 모든 도구는 Codex 밖에서 Plugness가 판정하고 직접 실행합니다.

파일 도구는 프로젝트 기준 상대 경로를 받습니다. `apply_patch`를 호출할 때는 직전 `Read`가 돌려준 `sha256` 값을 `expected_sha256`으로 넣어야 하며, 그사이 파일이 바뀌었으면 호출이 거부됩니다. 셸 도구는 `PowerShell`과 `cmd`이며 Codex의 OS sandbox 안에서 실행됩니다(Windows PowerShell 5.1에는 `&&`가 없습니다).

Blueprint가 `fence`나 `egress`에 L1보다 높은 수준을 요구하면 Codex를 Linux 컨테이너에서 실행합니다. Codex CLI가 든 이미지를 만들어 `PLUGNESS_CODEX_IMAGE`로 지정하세요. 이미지 조건은 [Claude용 이미지](#컨테이너로-l3-격리하기)와 같고, `claude` 대신 `codex`가 `PATH`에 있어야 합니다. 같은 컴퓨터의 게이트웨이를 거치려면 `PLUGNESS_CODEX_UPSTREAM`에 루프백 주소(예: `http://127.0.0.1:8080`)를 지정합니다. 계정 토큰이 밖으로 나가지 않도록 루프백 외의 주소는 받지 않습니다.

### Claude Code에서 실행하기

`plugness run BLUEPRINT --brief FILE --host claude`는 Claude Code 2.1.186 이상을 시작합니다. Plugness는 저장된 Claude 로그인을 읽지 않으므로 실행 전에 환경 변수로 자격 증명을 지정해야 합니다. API 키를 쓸 때는 `ANTHROPIC_API_KEY`, `claude setup-token`으로 발급받은 구독 토큰을 쓸 때는 `CLAUDE_CODE_OAUTH_TOKEN`, 사내 게이트웨이를 거칠 때는 `ANTHROPIC_AUTH_TOKEN`과 `ANTHROPIC_BASE_URL`(HTTPS 또는 루프백 주소만 허용)을 설정합니다.

실행할 때마다 Plugness는 먼저 설치된 Claude를 로컬의 정해진 응답 서버에 연결해 사전 검사를 수행합니다. 이 검사는 모델과 계정을 쓰지 않으며, Blueprint의 모든 도구로 금지된 호출을 시도해 전부 효과 없이 거부될 때만 세션을 시작합니다. 사용자·프로젝트·로컬 Claude 설정은 불러오지 않습니다.

실행 세부 동작은 다음과 같습니다.

- Class의 `model`에는 `haiku`, `sonnet`, `opus` 또는 전체 모델 ID를 적으며, 별칭은 설치된 Claude가 보고한 ID로 고정됩니다. Claude가 effort 설정이 없다고 보고한 모델(예: Haiku 4.5)에는 Class의 `effort`를 보내지 않으며 `doctor --probe`에 `effort_supported: false`로 표시됩니다.
- 모든 도구 호출은 Policy와 Fence를 거칩니다. `apply_patch`와 Connector 도구(`<connector>.<tool>`)는 Core가 Claude에 제공하고 직접 실행하므로, Class의 `model`만 Claude 모델로 지정하면 같은 Blueprint를 Codex와 Claude 양쪽에서 쓸 수 있습니다. Claude Code 2.1.186에는 `MultiEdit`이 없으므로 이 도구를 적은 Blueprint는 시작되지 않습니다.
- `ask` 판정을 받은 호출은 도구 종류와 관계없이 `plugness approve`를 기다립니다. 기다리는 동안 작업 상태는 `waiting(approval)`이며 시한이 지나면 거부됩니다. `change-class`로 모델과 effort를 바꾸면 다음 턴부터 적용되며, Plugness는 Claude가 보고한 값을 확인한 뒤에만 다음 입력을 보냅니다.
- `Bash`는 컨테이너에서만 쓸 수 있으며([아래](#컨테이너로-l3-격리하기)), 컨테이너가 없으면 모든 `Bash` 호출이 `PLG-9017`로 거부됩니다. `WebFetch`는 Claude가 아니라 Plugness가 직접 실행하며 Egress가 허용한 호스트에만 연결됩니다.
- Blueprint의 `secrets`에 적은 값이 환경 변수에 없으면 `secret_missing`으로 시작 전에 종료됩니다. npm 패키지에서 Output Check의 `commands`를 쓰려면 실행 파일을 고정한 `check-executables.lock`의 절대 경로를 `PLUGNESS_CHECK_EXECUTABLES`로 지정합니다(Windows용 Python은 저장소의 `tools/dev/prepare-check-python.py`로 준비합니다).
- 컨테이너가 없으면 `fence`와 `egress`는 L1이고 컨테이너에서는 L3입니다. `policy`는 판정을 Plugness가 하므로 양쪽 모두 L2이며, 더 높은 수준을 요구하는 Blueprint는 시작되지 않습니다.

#### 컨테이너로 L3 격리하기

Blueprint가 `fence`나 `egress`에 L1보다 높은 수준을 요구하거나 `fence.net`이 `off`가 아니면 Plugness는 Claude를 Linux 컨테이너에서 실행합니다. `Bash`가 있는 Blueprint도 이미지를 지정했으면 컨테이너를 씁니다. 이를 위해 Docker(Windows에서는 Docker Desktop)와 Claude Code가 든 Linux 이미지가 필요합니다.

```dockerfile
FROM node:22-slim
RUN npm install --global @anthropic-ai/claude-code@2.1.186
```

```powershell
docker build -t plugness-claude .
$env:PLUGNESS_CLAUDE_IMAGE = docker image inspect --format '{{.Id}}' plugness-claude
plugness run scout-a --brief task.yaml --host claude
```

이미지의 Claude Code 버전은 호스트 컴퓨터에서 `claude --version`이 출력하는 버전과 같아야 하며, 호스트 컴퓨터에도 Claude Code가 설치되어 있어야 합니다. 이미지는 Linux용이어야 하고 `node`, `sh`, `claude`가 `PATH`에 있어야 하며 `VOLUME` 지시가 없어야 합니다(`git`이나 `python`처럼 `Bash`에서 쓸 도구도 함께 넣습니다). `PLUGNESS_CLAUDE_IMAGE`에는 `sha256:<16진수 64자리>`나 `이름@sha256:<16진수 64자리>`만 지정할 수 있으며 Plugness는 이미지를 내려받지 않습니다. `docker` 실행 파일이 기본 위치에 없으면 `PLUGNESS_DOCKER_EXECUTABLE`로 지정하되, Docker 엔진은 같은 컴퓨터에 있어야 합니다.

컨테이너에는 네트워크가 없고 루트 파일 시스템은 읽기 전용입니다. 보이는 것은 `/work`에 연결된 Workcell과 이 세션의 상태 폴더뿐입니다. `fs: paths`에서는 Workcell의 나머지가 읽기 전용이며, 적은 폴더가 미리 존재해야 합니다. 모델 요청은 Plugness를 거쳐 나가며, 컨테이너에는 Claude 자격 증명 대신 대체 값이 들어가고 Connector의 비밀값은 들어가지 않습니다.

실행할 때마다 컨테이너 안에서 금지된 쓰기와 연결을 시도하고, 모두 실패할 때만 세션을 시작합니다. `doctor --host claude --probe`는 측정한 수준을 Blueprint마다 보여 줍니다.

```text
host claude 2.1.186 (supported version)
  main
    egress  measured L3 (container)   required L1     ok
    fence   measured L3 (container)   required none   ok
    policy  measured L2 (decided by Plugness)   required none   ok
  config  sha256:69df0fac3f3dbaae7601e83a641253f565c8bc44b5faf7827365714ea80cc4a7
frontends ok
trail last_write_succeeded
```

요구한 수준에 닿지 못하면 종료 코드가 0이 아니며, `--json`에는 같은 값이 `native_inventory.blueprints[].measured_levels`로 들어갑니다. 컨테이너는 세션이 끝나면 삭제되고, Plugness가 강제로 종료되어도 컨테이너는 스스로 멈춥니다.

운영 시 알아 둘 제약도 있습니다. `;`, `&&`, `||`, `|`로 이은 명령은 하나씩 판정하지만([3.3](03-boundaries.md#셸-명령)), 리디렉션(`>`), 변수(`$`), 와일드카드(`*`)가 든 명령은 해석할 수 없으므로 `Bash`를 허용해도 거부됩니다. 그런 작업은 Workcell의 스크립트 파일에 적어 실행하세요. Windows에서는 Docker Desktop이 11단계를 넘는 경로를 공유하지 못하므로 프로젝트 폴더가 드라이브 아래 11단계(`C:\1\2\…\11`)를 넘지 않아야 합니다(`fence.paths`에 적은 폴더는 그 깊이만큼 더해지며, 넘으면 `container_mount_unreadable`로 종료됩니다). 또한 Workcell이 Git worktree이면 저장소 데이터가 컨테이너 밖에 있어서 컨테이너 안의 `git` 명령은 동작하지 않으며, 현재 컨테이너 격리는 Windows의 Docker Desktop에서만 시험했습니다.

## 1.5 설정 병합

하나의 Agent에 적용되는 설정은 다섯 층을 거쳐 고정된 순서로 병합되며, 최종 결과는 `Project.spec.limits` 상한 검사를 통과해야 합니다.

```mermaid
flowchart LR
    D["Plugness 기본값"] --> PK["pack (use:)"]
    PK --> PJ["plugness.yaml"]
    PJ --> BP["Blueprint"]
    BP --> AR["실행 인자 (--set)"]
    AR --> LM{"Project.spec.limits 검사"}
    LM -->|"상한 내"| OK["스냅샷 확정"]
    LM -->|"초과·생략"| ERR["PLG-5101 / PLG-5102"]
```

뒤의 층이 앞의 값을 덮어쓰지만, `Project.spec.limits`(회사·프로젝트 상한)를 넘는 값은 몰래 잘라 내지 않고 **구성 오류**(`PLG-5101`)로 거부합니다. 상한이 있는 항목을 Blueprint에서 생략해도 오류(`PLG-5102`)가 발생해, "안 적으면 기본값"이 상한을 우회하는 경로가 되지 않도록 막습니다. 사용자 전역 설정(`~/.claude`, `~/.codex`)은 읽지 않으므로 같은 저장소라면 누가 실행해도 같은 설정이 나옵니다. 해석할 수 없는 충돌(예: 같은 대상에 읽기 전용과 쓰기 필수)은 파일 순서로 해결하지 않고 오류(`PLG-5003`, `PLG-6001`)로 알립니다.

값이 어느 층과 파일에서 왔는지는 `provenance`로 확인합니다.

```sh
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

키는 `<Kind>/<이름>:spec.<키 경로>` 형식으로 적으며 Live Config와 같습니다. 응답의 `runtime_application: not_checked`는 "선언된 값이며 호스트 적용 여부는 확인하지 않았다"는 뜻입니다.

## 1.6 스냅샷

`validate`를 통과한 설정은 **변경할 수 없는 스냅샷**이 됩니다. 스냅샷 ID는 원본 파일, 참조 파일, 스키마 버전, 해석기 버전의 내용으로 계산한 해시입니다.

세션은 시작할 때 스냅샷 하나에 고정되므로, 실행 중에 YAML을 고쳐도 이미 진행 중인 세션은 영향을 받지 않습니다. 적용 후 YAML을 바꾸고 다시 `apply`하지 않으면 새 세션은 `PLG-9003`(설정이 스냅샷 이후 바뀜)으로 시작이 거부됩니다. 세션 중에 바꿀 수 있는 항목은 Live Config로만 변경합니다([7장](07-intervene-live.md)).

## 1.7 Reader: 설정을 묻는 길

**Reader**는 검증된 스냅샷에서 설정을 구조적으로 조회하는 읽기 전용 기능입니다. 사람은 CLI로, Agent는 자동으로 주어지는 `plugness_read` 도구로 사용합니다. YAML 파일을 직접 grep하면 값이 어느 역할·조건에 속하는지나 병합 후 최종값이 무엇인지 알기 어렵지만, Reader는 Plugness가 실행에 쓰는 것과 **같은 해석기**로 답하므로 조회 결과와 실행 구성이 어긋나지 않습니다. 또한 설정을 읽는 동안 도구를 실행하거나 원격 자료를 가져오지 않습니다.

Reader는 여섯 가지 연산을 제공합니다. 역할 정의와 연결된 리소스를 보려면 `role`(`plugness read role --role reviewer`)을, 병합이 끝난 최종 설정을 보려면 `effective_config`(`plugness read effective_config --role reviewer`)를, 특정 값이 어느 파일과 층에서 왔는지 추적하려면 `provenance`(`plugness read provenance --key "Blueprint/reviewer:spec.tools"`)를 사용합니다. 특정 실행에 고정된 스냅샷·Fingerprint·반영된 Live revision은 `run_config`(`plugness read run_config --snapshot sha256:…`)로, 현재 설정의 오류와 경고는 `diagnostics`(`plugness read diagnostics`)로, 실제로 읽힌 리소스 목록은 `list`(`plugness read list --kind Blueprint`)로 조회합니다.

모든 응답은 `status`, `cause`, `result`, `complete`(목록이 잘렸는지), `cursor`(다음 쪽), `snapshot_id`, `runtime_application`으로 이루어진 같은 봉투를 씁니다. Reader가 답하지 못할 때는 `absent`(없음, `PLG-9053`), `config_error`(설정 오류, `PLG-9054`), `access_denied`(권한 없음, `PLG-9055`), `reader_failure`(내부 실패, `PLG-9056`)로 원인을 구분해 돌려주며, 빈 목록을 "제한 없음"으로 착각하지 않도록 실패를 빈 결과로 바꾸지 않습니다.

> **주의.** Reader는 선언된 설정을 보여 줍니다. "YAML에 `read_only`가 있다"는 "호스트가 쓰기를 실제로 막았다"와 다릅니다. 실제 적용 상태는 `doctor`의 측정 결과와 실행 기록(`run_config`, Action Trail)으로 확인하세요.

## 1.8 이 장의 명령 요약

```text
plugness init --preset NAME             프로젝트 초기 파일 생성
plugness validate                       설정 검증, 스냅샷 ID 출력
plugness plan --host claude|codex       요구·가능 집행 수준 확인
plugness doctor --host H --probe --require L3   호스트 실측
plugness apply --host claude|codex      호스트 설정 적용 (--dry-run, --yes)
plugness drift --host claude|codex      적용한 뒤 바뀐 파일 찾기
plugness run BLUEPRINT --brief FILE [--host H]  세션 시작
plugness run --resume SESSION           중단된 세션 이어가기
plugness approve --list                 사람의 승인을 기다리는 호출 보기
plugness read OPERATION [--role R] [--snapshot ID]   설정 조회
plugness explain PLG-nnnn               오류 코드 설명
```
