# 1. 시작하기

> 언어 : [English](../../en/ecosystem/01-getting-started.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/01-getting-started.md)

이 장에서는 새 프로젝트를 만들고 설정을 검증한 뒤 첫 Agent를 실행하기까지의 전체 흐름을 따라갑니다. 이후 장에서 계속 쓰이는 파일 배치, 설정 병합, 스냅샷, Reader 개념도 함께 익힙니다.

## 1.1 준비물

Plugness를 실행하려면 **Plugness CLI**와 실제 Agent를 구동할 **호스트 CLI**(`claude` 또는 `codex`)가 필요합니다.

Python 3.11 이상이나 Node.js 20 이상이 설치된 Windows x64 환경이라면 아래 명령 하나로 코어와 YAML·온톨로지 프런트엔드를 한 번에 설치할 수 있습니다.

```sh
# Python (uv)
uv add plugness

# Node.js (npm)
npm i plugness
```

프로젝트 로컬로 설치했다면 아래 모든 명령에서 `plugness` 대신 `uv run plugness` 또는 `npx plugness`를 사용하세요. CLI 대신 코드에서 직접 호출해야 한다면 같은 패키지의 Node.js·Python API를 쓸 수 있으며, CLI와 동일한 Rust 코어로 판정하므로 결과는 완전히 같습니다.

Windows에서 `'["a"]'`처럼 JSON을 인자로 넘기는 명령은 PowerShell 7.3 이상에서 실행하세요. Windows PowerShell 5.1은 안쪽 따옴표를 없앱니다.

## 1.2 프로젝트의 파일 배치

Plugness 프로젝트는 루트의 `plugness.yaml`과 `.plugness/` 아래 리소스 폴더들로 구성됩니다.

```text
my-project/
├── plugness.yaml              # 프로젝트 전체 설정 (필수, 1개만 존재)
├── .plugness/
│   ├── blueprints/            # Blueprint: Agent 역할 정의
│   ├── briefs/                # Brief: 작업 입력 템플릿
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
│   ├── live/                  # Live Config 저장소 (자동 생성, Git 제외)
│   └── state/                 # 스냅샷·세션·Workcell (자동 생성, Git 제외)
└── plugness_ext/              # Extension 코드 (선택)
```

처음 이 구조를 보면 폴더가 많아 보이지만, 아래 네 가지만 기억하면 됩니다.

- **직접 다 만들 필요는 없습니다.** `plugness init`을 실행하면 프리셋에 필요한 폴더가 자동으로 생깁니다. 직접 구성할 때도 13개 폴더를 전부 만들지 말고 실제로 쓰는 리소스 폴더만 만드세요.
- **폴더 이름은 고정이고 파일 이름은 자유입니다.** 로더는 위 13개 종류별 폴더의 바로 아래에 있는 `.yaml` 파일만 읽습니다. 폴더 이름은 바꿀 수 없고, 종류별 폴더 안에 하위 폴더를 만들면 `PLG-1007` 오류가 발생합니다. 반면 파일 이름은 자유롭게 지어도 되며, 실제 리소스 이름은 파일 안의 `metadata.name`으로 결정됩니다.
- **Git으로 관리할 폴더와 제외할 폴더가 나뉩니다.** `plugness.yaml`과 `.plugness/` 아래 13개 설정 폴더는 Git으로 버전 관리합니다. 반대로 `.plugness/live/`와 `.plugness/state/`는 Plugness가 실행 중에 자동으로 생성·관리하므로 직접 수정하지 말고 `.gitignore`에 추가하세요.
- **종류별 폴더 밖의 파일은 명시적으로 포함해야 합니다.** 종류별 폴더가 없는 Extension 선언 파일이나 팀별로 따로 모은 폴더는 `plugness.yaml`의 `spec.include`에 경로를 적어야 읽힙니다.

```yaml
spec:
  include:
    - .plugness/extensions/refund-limit.yaml   # 파일 하나 지정
    - teams/payments/agents                    # 폴더 바로 아래 .yaml 전부 포함
```

> **주의.** 종류별 폴더가 아닌 곳에 둔 파일은 `spec.include`에 적지 않으면 읽히지 않습니다. 다른 리소스가 그 이름을 참조하면 `PLG-4001` 오류가 나지만, 아무도 참조하지 않는 Routes나 Watch는 경고 없이 빠집니다. 파일 위치를 옮겼다면 `plugness read list`로 실제 로드된 리소스를 확인하세요.

모든 리소스 파일은 아래 네 가지 최상위 필드를 공통으로 사용합니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint            # 리소스 종류
metadata: {name: reviewer} # 리소스 이름 (같은 종류 안에서 유일)
spec: {...}                # 종류별 본문
```

## 1.3 첫 프로젝트 만들기

### 프리셋으로 시작하기

가장 빠른 방법은 내장 프리셋으로 기본 뼈대를 만드는 것입니다.

```sh
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
```

목적에 따라 7개 프리셋 중 하나를 고를 수 있습니다.

- 읽기·검토 중심
  - `starter` : 가장 가벼운 기본 읽기 전용 구성
  - `readonly` : 쓰기 차단 Policy를 명시한 읽기 전용 구성
  - `reviewer` : 구조화된 검토 Brief와 완료 검사(Check)를 포함한 검토자 구성
- 수정·격리·협업 중심
  - `code-worker` : Workcell 안에서 코드를 수정하는 작업자 구성
  - `net-closed` : 외부 네트워크를 완전히 차단한 격리 구성
  - `shield-basic` : 입출력 민감 정보 검사(Shield)를 켠 기본 구성
  - `multi-agent` : 여러 역할과 작업 위임을 포함한 팀 구성

생성된 파일은 출발점일 뿐이므로 직접 열어 보고 프로젝트에 맞게 고쳐 쓰세요. (Codex용 셸 도구 변경 등 세부 예제는 [프리셋 안내](../../ko/presets.md)에 있습니다.)

### 최소 구성 직접 작성하기

프리셋 없이 처음부터 만들 때 필요한 최소 구성은 Project, Blueprint, Policy, Shield 네 파일입니다.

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
  purpose: 저장소를 읽고 구조를 요약합니다.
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

이 최소 구성에는 네 가지 중요한 규칙이 담겨 있습니다.

- **Domain과 Class는 필수입니다.** 모든 Agent는 하나 이상의 Domain에 속해야 하고, 사용할 모델은 반드시 `classes`에 정의한 Class를 통해서만 선택합니다.
- **팩을 쓰지 않으면 Shield를 직접 지정해야 합니다.** Blueprint에서 `shield`를 생략하면 기본값으로 `shield-basic`을 찾는데, 이 이름은 `shield-basic` 팩을 불러왔을 때만 존재합니다. 팩 없이 작성할 때는 위처럼 빈 Shield라도 직접 만들고 지정해야 `PLG-4001` 오류를 피할 수 있습니다.
- **Policy에 허용 규칙이 없으면 실행할 수 없습니다.** `tools`에 도구를 넣더라도 Policy에서 `decide: allow`로 허용하지 않은 호출은 기본적으로 거부됩니다.
- **도구 이름은 호스트 호환성을 고려해 고릅니다.** `Read`, `Write`, `Edit`, `apply_patch`, `Grep`, `Glob`, `WebFetch`와 Connector 도구는 Claude Code와 Codex 양쪽에서 모두 쓸 수 있습니다. 셸 도구는 Claude Code가 `Bash`, Codex가 `PowerShell`과 `cmd`를 사용합니다.

## 1.4 검증에서 실행까지

설정을 작성한 뒤 실제 Agent를 실행하기까지는 다섯 단계를 순서대로 거칩니다.

```mermaid
flowchart LR
    V["1. validate (설정 검증)"] --> P["2. plan (호스트 계획)"]
    P --> D["3. doctor --probe (실측)"]
    D --> A["4. apply (설정 적용)"]
    A --> R["5. run (세션 실행)"]
```

### 1. 설정 검증 (`validate`)

```sh
plugness validate
```

스키마, 리소스 참조, 정책 충돌, 조직 상한 초과 여부를 검사하고 통과하면 불변 스냅샷 ID를 출력합니다. 설정의 정합성만 확인하므로, 실제 호스트가 통제를 집행할 수 있는지는 아직 보장하지 않습니다.

성공하면 스냅샷 ID가, 실패하면 파일 위치와 오류 코드, 수정 힌트가 함께 출력됩니다.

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

오류 코드의 상세 원인은 `plugness explain PLG-6001`로 바로 조회할 수 있으며, 전체 오류 대역은 [오류 코드 안내](../../ko/errors.md)에 정리되어 있습니다. 경고(예 : `PLG-6014`, `PLG-6021`)가 있어도 스냅샷은 생성되지만 운영 중 빈틈이 될 수 있으므로 가급적 해소하세요.

### 2. 호스트 계획 확인 (`plan`)

```sh
plugness plan --host codex
```

각 Blueprint가 요구하는 집행 수준과 선택한 호스트가 제공할 수 있는 수준을 비교하고, 다음 단계인 `apply`가 기록할 파일 목록을 미리 보여 줍니다. 아직 호스트를 직접 시험해 본 실측 결과는 아닙니다.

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

요구 수준을 충족하지 못하는 Blueprint가 있으면 종료 코드 4와 `PLG-7001` 오류로 중단됩니다.

### 3. 호스트 실측 (`doctor --probe`)

```sh
plugness doctor --host codex --probe --require L3
```

현재 설치된 호스트 버전과 설정에서 실제 차단이 일어나는지 시험합니다. 측정 결과는 현재 실행 파일, 호스트 manifest, 설정 지문과 함께 묶이므로 다른 호스트나 버전에는 재사용할 수 없습니다.

측정 수준이 Blueprint가 요구하는 수준보다 낮으면 안전을 위해 세션이 시작되지 않습니다.

### 4. 호스트 설정 적용 (`apply`)

```sh
plugness apply --host codex
```

바뀔 파일 목록을 보여 주고 확인을 받은 뒤 기록합니다. 미리 보기만 하려면 `--dry-run`, 확인 없이 적용하려면 `--yes`를 붙이세요.

터미널이 아닌 자동화 환경에서는 `--yes` 없이 실행하면 아무 파일도 쓰지 않고 종료 코드 2로 끝납니다. 적용 후 수동으로 바뀐 파일이 있는지는 `plugness drift --host codex`로 찾습니다.

### 5. 세션 실행 (`run`)

```sh
plugness run reader --brief tasks/summary.yaml --host codex
```

검증된 스냅샷과 Brief 입력으로 Agent 세션을 시작합니다. 작업이 끝난 뒤 결과물을 최종 수용할지 여부는 Output Check와 수용 절차를 거쳐 결정됩니다.

### 호스트 자동 선택

`--host`를 생략하면 Blueprint의 Class에 적힌 모델 제공사에 따라 호스트를 자동으로 고릅니다. Claude 모델이면 Claude Code, GPT 모델이면 Codex가 선택되며 위임된 하위 작업과 `serve` 데몬도 같은 규칙을 따릅니다.

npm 패키지는 실행 파일을 사용자 캐시 폴더(Windows는 `%LOCALAPPDATA%\plugness\runtime`, 그 밖의 OS는 `~/.cache/plugness/runtime`)에 보관합니다. `apply`가 만든 설정이 이 경로를 가리키므로 사용 중에는 삭제하지 말고, 지웠다면 `apply`를 다시 실행하세요.

### Codex에서 실행하기

Codex를 쓰려면 먼저 `codex login`으로 ChatGPT 계정에 로그인해야 합니다. API 키 방식 로그인은 지원하지 않습니다.

Codex 세션에서 모든 도구는 Plugness가 판정하고 직접 실행합니다. 파일 도구는 프로젝트 기준 상대 경로를 받으며, `apply_patch`를 호출할 때는 직전 `Read`가 돌려준 해시를 `expected_sha256`으로 넘겨야 충돌을 막을 수 있습니다.

셸 도구는 `PowerShell`과 `cmd`를 사용하며 Codex의 OS sandbox 안에서 동작합니다.

Blueprint가 `fence`나 `egress`에 L1보다 높은 수준을 요구하면 Codex를 Linux 컨테이너에서 실행합니다. Codex CLI가 설치된 이미지를 만들어 `PLUGNESS_CODEX_IMAGE` 환경 변수로 지정하세요.

이미지 조건은 아래 [컨테이너로 L3 격리하기](#컨테이너로-l3-격리하기)와 같으며 `claude` 대신 `codex`가 `PATH`에 있으면 됩니다.

사내 로컬 게이트웨이를 거쳐야 한다면 `PLUGNESS_CODEX_UPSTREAM`에 루프백 주소(예 : `http://127.0.0.1:8080`)만 지정할 수 있습니다.

### Claude Code에서 실행하기

Claude Code는 2.1.186 이상 버전을 지원합니다. Plugness는 로컬에 저장된 Claude 로그인을 읽지 않으므로 실행 전에 아래 환경 변수 중 하나로 자격 증명을 설정해야 합니다.

- API 키 사용 : `ANTHROPIC_API_KEY`
- 구독 토큰 사용(`claude setup-token`) : `CLAUDE_CODE_OAUTH_TOKEN`
- 사내 게이트웨이 사용 : `ANTHROPIC_AUTH_TOKEN`과 `ANTHROPIC_BASE_URL` (HTTPS 또는 루프백 주소만 허용)

세션을 시작할 때마다 Plugness는 설치된 Claude를 로컬 테스트 서버에 먼저 연결해 사전 검사를 돌립니다. 이 검사는 실제 API 비용을 쓰지 않으며, Blueprint의 모든 도구로 금지된 호출을 시도해 전부 효과 없이 거부될 때만 세션을 엽니다.

사용자나 프로젝트의 기존 Claude 설정 파일은 불러오지 않습니다.

Claude Code 실행 시 알아 둘 주요 동작은 다음과 같습니다.

- **도구와 모델** : `apply_patch`와 Connector 도구는 Plugness 코어가 직접 제공하므로 Class의 모델만 바꾸면 Codex와 같은 Blueprint를 그대로 쓸 수 있습니다. Claude Code 2.1.186에는 `MultiEdit`이 없으므로 이 도구를 넣은 Blueprint는 시작되지 않습니다.
- **승인과 실행 중 변경** : `ask` 판정을 받은 호출은 도구 종류와 무관하게 `plugness approve`를 기다립니다. `change-class`로 모델이나 effort를 바꾸면 다음 턴부터 적용됩니다.
- **Bash와 WebFetch** : `Bash`는 아래 컨테이너 환경에서만 허용되며, 컨테이너가 없으면 `PLG-9017` 오류로 거부됩니다. `WebFetch`는 Plugness가 Egress 허용 목록에 따라 직접 실행합니다.
- **집행 수준과 비밀값** : 컨테이너 없이 실행하면 `fence`와 `egress`는 L1, 컨테이너에서는 L3입니다. `policy`는 양쪽 모두 L2입니다. Blueprint에 선언한 `secrets`가 환경 변수에 없으면 시작 전에 `secret_missing`으로 종료되며, npm 패키지에서 Output Check `commands`를 쓰려면 `PLUGNESS_CHECK_EXECUTABLES`에 `check-executables.lock` 절대 경로를 지정해야 합니다.

#### 컨테이너로 L3 격리하기

Blueprint가 `fence`나 `egress`에 L1보다 높은 수준을 요구하거나 외부 네트워크를 사용할 때, 또는 `Bash`를 컨테이너에서 격리 실행할 때는 Docker와 Linux 이미지가 필요합니다.

```dockerfile
FROM node:22-slim
RUN npm install --global @anthropic-ai/claude-code@2.1.186
```

```powershell
docker build -t plugness-claude .
$env:PLUGNESS_CLAUDE_IMAGE = docker image inspect --format '{{.Id}}' plugness-claude
plugness run scout-a --brief task.yaml --host claude
```

이미지 안의 Claude Code 버전은 호스트에 설치된 `claude --version`과 같아야 하며 `node`, `sh`, `claude`가 `PATH`에 있어야 합니다. `Bash`에서 쓸 `git`이나 `python`도 이미지에 함께 넣으세요.

`PLUGNESS_CLAUDE_IMAGE`에는 `sha256:<64자리>` 다이제스트 형식만 허용하며 Plugness가 원격 이미지를 임의로 내려받지는 않습니다.

컨테이너는 네트워크가 차단되고 루트 파일 시스템이 읽기 전용으로 열립니다. 컨테이너 안에는 `/work`에 연결된 Workcell과 세션 상태 폴더만 보이며, 실제 Claude 자격 증명과 Connector 비밀값은 컨테이너 안에 넣지 않습니다.

실행 전에는 컨테이너 안에서 금지된 쓰기와 외부 연결을 시험해 모두 차단되는지 확인합니다. `plugness doctor --host claude --probe`를 실행하면 Blueprint별 실측 수준을 바로 볼 수 있습니다.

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

컨테이너 운영 시 세 가지 제약을 기억하세요.

첫째, `;`, `&&`, `||`, `|`로 이어진 명령은 하나씩 판정하지만 리디렉션(`>`), 변수(`$`), 와일드카드(`*`)가 들어간 명령은 해석할 수 없어 거부됩니다. 복잡한 명령은 Workcell 안에 스크립트 파일로 만들어 실행하세요.

둘째, Windows Docker Desktop은 경로 깊이가 11단계를 넘으면 마운트를 공유하지 못하므로 프로젝트 폴더 경로를 너무 깊게 두지 마세요.

셋째, Git worktree 방식 Workcell은 저장소 메타데이터가 컨테이너 밖에 있어 컨테이너 안에서 `git` 명령이 동작하지 않습니다.

## 1.5 설정 병합

하나의 Agent에 적용되는 최종 설정은 다섯 단계를 거쳐 고정된 순서로 병합된 뒤, 조직 상한(`Project.spec.limits`) 검사를 통과해야 합니다.

```mermaid
flowchart LR
    D["Plugness 기본값"] --> PK["팩 (use:)"]
    PK --> PJ["plugness.yaml"]
    PJ --> BP["Blueprint"]
    BP --> AR["실행 인자 (--set)"]
    AR --> LM{"Project.spec.limits 검사"}
    LM -->|"상한 내"| OK["스냅샷 확정"]
    LM -->|"초과·생략"| ERR["PLG-5101 / PLG-5102"]
```

뒤의 단계가 앞의 값을 덮어쓰지만, `Project.spec.limits`에 정한 상한을 넘는 값은 조용히 자르지 않고 `PLG-5101` 오류로 거부합니다. 상한이 걸린 항목을 Blueprint에서 생략해도 `PLG-5102` 오류가 발생하므로 기본값으로 상한을 우회할 수 없습니다.

사용자 전역 설정(`~/.claude`, `~/.codex`)은 읽지 않기 때문에 같은 저장소라면 어느 팀원 PC에서 실행해도 동일한 설정이 만들어집니다. 읽기 전용과 쓰기 필수처럼 양립할 수 없는 충돌도 파일 순서로 덮지 않고 `PLG-5003`이나 `PLG-6001` 오류로 중단합니다.

특정 설정값이 어느 파일과 단계에서 왔는지 궁금할 때는 `provenance`를 조회하세요.

```sh
plugness read provenance --key "Blueprint/reader:spec.fence.fs"
```

```json
{
  "status": "ok",
  "result": {"entries": [{"kind": "Blueprint", "name": "reader", "key_path": "spec.fence.fs",
    "origin": {"layer": "blueprint", "source": ".plugness/blueprints/reader.yaml", "line": 10, "column": 11}}]},
  "runtime_application": "not_checked",
  "snapshot_id": "sha256:b363ae61…"
}
```

## 1.6 스냅샷

`validate`를 통과한 설정은 바꿀 수 없는 스냅샷으로 고정됩니다. 스냅샷 ID는 원본 파일, 참조 파일, 스키마 버전, 해석기 버전을 모두 합쳐 계산한 SHA-256 해시입니다.

세션은 시작 시점의 스냅샷 하나에 묶이므로, 실행 중에 YAML을 고쳐도 진행 중인 세션은 영향을 받지 않습니다.

반대로 `apply` 이후 YAML을 수정하고 다시 `apply`하지 않으면 새 세션은 `PLG-9003` 오류로 시작이 거부됩니다. 실행 중인 세션의 설정을 조정해야 한다면 [7장. 실행 중 개입](07-intervene-live.md)의 Live Config를 사용하세요.

## 1.7 Reader로 설정 조회하기

Reader는 검증된 스냅샷에서 최종 설정을 구조적으로 조회하는 읽기 전용 기능입니다. 사람은 `plugness read` 명령으로, Agent는 자동으로 제공되는 `plugness_read` 도구로 사용합니다.

YAML 파일을 직접 grep하면 병합 이후의 최종값이나 출처를 알기 어렵지만, Reader는 실제 실행에 쓰이는 것과 같은 해석기로 답하므로 조회 결과와 실행 설정이 어긋나지 않습니다. 자주 쓰는 여섯 가지 조회 명령은 다음과 같습니다.

```sh
# 1. 역할 정의와 연결된 리소스 보기
plugness read role --role reviewer

# 2. 병합이 끝난 최종 유효 설정 보기
plugness read effective_config --role reviewer

# 3. 특정 설정값의 출처 파일과 줄 번호 추적
plugness read provenance --key "Blueprint/reviewer:spec.tools"

# 4. 특정 스냅샷에 고정된 실행 설정과 반영된 Live revision 보기
plugness read run_config --snapshot sha256:...

# 5. 현재 설정의 오류와 경고 목록 보기
plugness read diagnostics

# 6. 실제로 로드된 리소스 목록 확인
plugness read list --kind Blueprint
```

모든 Reader 응답은 공통 JSON 형식으로 반환됩니다. 요청한 대상이 없거나 권한이 없거나 내부 오류가 발생하면 빈 목록을 돌려주지 않고 각각 `PLG-9053`부터 `PLG-9056` 사이의 명확한 오류 코드로 구분해 응답합니다.

빈 목록을 "제한 없음"으로 착각하는 사고를 막기 위해서입니다.

> **주의.** Reader는 "선언된 설정"을 보여 줄 뿐, 호스트가 실제로 그 제한을 집행하고 있다는 증거는 아닙니다. 실제 집행 여부는 `doctor --probe` 결과와 Action Trail 기록으로 확인하세요.

## 1.8 이 장의 명령 요약

```sh
plugness init --frontend yaml --preset NAME      # 프로젝트 초기 파일 생성
plugness validate                                # 설정 검증 및 스냅샷 ID 출력
plugness plan --host claude|codex                # 요구·가능 집행 수준 확인
plugness doctor --host H --probe --require L3    # 호스트 실측
plugness apply --host claude|codex               # 호스트 설정 적용 (--dry-run, --yes)
plugness drift --host claude|codex               # 적용 후 수동 변경 파일 찾기
plugness run BLUEPRINT --brief FILE [--host H]   # 세션 시작
plugness run --resume SESSION                    # 중단된 세션 이어가기
plugness approve --list                          # 승인 대기 중인 호출 보기
plugness read OPERATION [--role R]               # 스냅샷 기준 설정 조회
plugness explain PLG-nnnn                        # 오류 코드 설명 조회
```

---

**다음 장** : [2장. Agent 정의](02-define-agents.md)에서 Blueprint, Brief, Class, Workcell을 자세히 다룹니다.
