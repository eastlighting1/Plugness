<h1 align="center">Plugness</h1>

<p align="center">
  <strong>AI 코딩 에이전트를 위한 선언형 실행 하네스, 정책 런타임, 해시 체인 감사 기록.</strong>
</p>

<p align="center">
  <a href="https://pypi.org/project/plugness/"><img src="https://img.shields.io/pypi/v/plugness" alt="PyPI version"></a>
  <a href="https://www.npmjs.com/package/plugness"><img src="https://img.shields.io/npm/v/plugness" alt="npm version"></a>
  <img src="https://img.shields.io/badge/status-alpha-D97706" alt="alpha">
  <img src="https://img.shields.io/badge/engine-Rust-CE412B" alt="rust-engine">
  <img src="https://img.shields.io/badge/focus-local--first-0F766E" alt="local-first">
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563" alt="MIT OR Apache-2.0"></a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/plugness/actions/workflows/ci.yml"><img src="https://github.com/eastlighting1/plugness/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/eastlighting1/plugness/actions/workflows/release.yml"><img src="https://github.com/eastlighting1/plugness/actions/workflows/release.yml/badge.svg" alt="Release"></a>
</p>

<p align="center">
  <a href="#왜-plugness인가">왜 Plugness인가</a> |
  <a href="#빠른-시작">빠른 시작</a> |
  <a href="#api-개요">API 개요</a> |
  <a href="#아키텍처">아키텍처</a> |
  <a href="#문서-지도">문서 지도</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>한국어</strong>
</p>

`Plugness`는 Claude Code, Codex 같은 AI 코딩 에이전트를 위한 로컬 우선(local-first) 실행 하네스이자 정책 런타임입니다. 프롬프트 문장에 기대어 모델의 행동을 부탁하는 대신, **Plugness는 선언형 YAML 또는 RDF/Turtle 설정을 공통 정규 IR로 컴파일하고, Rust 정책 코어에서 모든 도구 호출을 판정하며, 규칙 없는 요청은 기본 거부하고, 실행 전에 모든 결정을 해시 체인 감사 기록(Action Trail)에 남깁니다**.

## 빠른 시작

### 설치

사전 빌드 패키지는 현재 **Windows x64**를 지원하며 `plugness`, `plugness-frontend-yaml`, `plugness-frontend-onto`, `plugness-onto`, `frontends.lock`, 호스트 매니페스트를 함께 묶어 제공합니다. 호스트 CLI(`claude`, `codex`)와 모델 인증 정보는 별도로 설치·설정합니다.

```bash
pip install plugness
```

또는 `uv`:

```bash
uv add plugness
```

Windows x64와 Python 3.11 이상에서 `plugness`는 `plugness-core[all]`을 설치합니다. Core가 CLI와 Python 모듈을 제공하고 각 프런트엔드가 자체 바이너리와 해시 파일을 관리합니다. 기존 0.1.4 통합판 사용자는 새 환경을 사용하거나 `python -m pip uninstall plugness`를 먼저 실행하세요.

| 설치 | 입력 형식 |
| --- | --- |
| `uv add plugness-core` | JSON IR |
| `uv add "plugness-core[iac]"` | JSON IR, YAML |
| `uv add "plugness-core[onto]"` | JSON IR, Turtle |
| `uv add "plugness-core[all]"` | 세 가지 모두 |

pip에서는 `uv add` 대신 `pip install`을 사용하세요. 검증, 계획 확인, 적용 및 실행 조건은 [직접 IR 입력 예제](examples/direct-ir/README.md)를 참고하세요.

또는 npm (Node.js 20+):

```bash
npm install -g plugness
```

프로젝트에 필요한 구성만 로컬로 설치하려면 아래 명령 중 하나를 선택하세요. 로컬 CLI는 `npx plugness`로 실행합니다.

```bash
npm i plugness                         # JSON IR + YAML + Turtle
npm i plugness-core                    # JSON IR
npm i plugness-core plugness-iac       # JSON IR + YAML
npm i plugness-core plugness-onto      # JSON IR + Turtle
```

단독 Windows x64 압축 번들(`plugness-<version>-windows-x64.zip`, `SHA256SUMS.txt`)은 [GitHub Releases](https://github.com/eastlighting1/plugness/releases)에서 받을 수 있습니다. Linux 및 저장소 소스 빌드는 [소스에서 빌드](#소스에서-빌드)와 [BUILD-PACKAGES.md](BUILD-PACKAGES.md)를 참고하세요.

## 30초 퀵스타트

### CLI

```bash
# 내장 preset으로 읽기 전용 에이전트 프로젝트 생성
plugness --root my-project init --preset readonly
cd my-project

# 번들 pack 해시를 고정하고 정규 IR 기준으로 검증
plugness pack lock
plugness validate

# 호스트 강제 수준 점검 및 실행 계획 미리보기
plugness doctor
plugness plan --host codex
```

또는 두 개의 YAML 파일로 최소 프로젝트를 직접 작성할 수 있습니다.

`plugness.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

`.plugness/blueprints/worker.yaml`

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

### Python 클라이언트

```python
import plugness

with plugness.open_sync("examples/harness-code-project") as pg:
    result = pg.validate()
    print(result["snapshot_id"])
```

비동기 API(`async with await plugness.open(root) as pg:`)와 동일한 IPC 계약을 따르는 Node.js ESM 클라이언트(`Plugness.open(root, options)`)도 함께 제공합니다. 모든 검증과 정책 판정은 Rust 코어 내부에서 수행됩니다.

## 시작 문서

- 전체 문서 안내: [`docs/README.md`](docs/README.md)
- Agent Ecosystem 기능 설명서: [`docs/user/ecosystem/README.md`](docs/user/ecosystem/README.md)
- 케이스 스터디 (6편): [`docs/user/case-studies/README.md`](docs/user/case-studies/README.md)
- 설정 작성 가이드: [`docs/user/yaml.md`](docs/user/yaml.md) · [`docs/user/ontology.md`](docs/user/ontology.md) · [`docs/user/presets.md`](docs/user/presets.md)
- CLI·스키마 레퍼런스: [`docs/reference/cli-and-schema.md`](docs/reference/cli-and-schema.md)
- 예제 프로젝트: [`examples/harness-code-project/README.md`](examples/harness-code-project/README.md)
- 패키징 및 릴리스 안내: [`BUILD-PACKAGES.md`](BUILD-PACKAGES.md)

## 왜 Plugness인가

Plugness는 선언, 집행, 감사의 경계를 명확히 분리해 설계했습니다.

```mermaid
flowchart LR
    A["YAML (plugness-iac)<br/>또는 Turtle (plugness-onto)"] --> B["해시 고정 FEP<br/>frontend 프로세스"]
    B --> C["정규 IR<br/>& 불변 스냅샷"]
    C --> D["정책 코어<br/>Fence · Policy · Shield · Broker"]
    D --> E["해시 체인<br/>Action Trail"]
    E --> F["호스트 실행<br/>Claude Code · Codex"]
    G["CLI · Python · Node<br/>IPC 클라이언트"] --> D
    D --> H["Task Ledger · Live Config<br/>Control · Watch"]
```

- **모델은 제안하고 Plugness가 결정합니다.** 도구 호출 하나하나를 정책 코어가 허용(`allow`), 거부(`deny`), 승인 요청 중 하나로 판정합니다. 프롬프트에 쓴 금지 문장은 통제가 아닙니다.
- **규칙이 없으면 거부합니다.** 규칙에 맞지 않는 요청, 검사기 실패, 확장 코드 타임아웃은 모두 fail-closed로 거부합니다.
- **기록한 다음 실행합니다.** 모든 판정과 행동은 먼저 추가 전용 해시 체인 감사 기록(Action Trail)에 남깁니다. 기록에 실패하면 실행하지 않습니다.
- **선언과 집행을 구분합니다.** 설정에 제한을 적었다고 실제로 막히는 것은 아닙니다. `plugness doctor`로 호스트의 실제 집행 수준(L0–L3)을 측정하며, 요구 수준이 충족되지 않으면 강제를 약화하는 대신 실패합니다.
- **형식 중립적인 공통 IR.** YAML([`plugness-iac`](https://github.com/eastlighting1/plugness-iac))과 RDF/Turtle([`plugness-onto`](https://github.com/eastlighting1/plugness-onto))이 정확히 같은 IR로 컴파일되며, 우회 경로 없이 양방향 변환(`plugness convert`)을 지원합니다.

## CLI

모든 명령은 `--root DIR`, `--domain ID`, `--json`을 공통으로 지원하며, `--json`은 일관된 `{schema, status, data, diagnostics}` 응답 구조를 출력합니다.

```bash
# 작성, 포맷 검사, 스키마 내보내기, 형식 변환
plugness init --preset code-worker
plugness fmt --check
plugness schema export
plugness convert --to onto --out converted-onto

# 검증, 스냅샷 고정, 호스트 능력 점검
plugness validate
plugness freeze --out snapshot-bundle
plugness golden verify <golden-id>
plugness doctor --host codex --probe

# 계획 검토, 드리프트 확인, 감사 체인 검증 및 오류 해설
plugness plan --host codex
plugness drift --host codex
plugness trail verify
plugness explain PLG-3104
```

## API 개요

### CLI 명령 그룹

| 분류 | 명령 | 역할 |
| --- | --- | --- |
| 작성·변환 | `init`, `fmt`, `migrate`, `schema export`, `pack lock\|list\|show\|eject`, `convert` | 프로젝트 초기화, 포맷, pack 해시 고정, IR 기반 형식 변환 |
| 검증·진단 | `validate`, `freeze`, `golden verify`, `diff`, `explain`, `doctor` | IR 검증, 재현 스냅샷 고정, 진단 해설, 호스트 집행 수준 점검 |
| 적용·실행 | `plan`, `apply`, `drift`, `shell-env`, `run` | 선언형 계획 검토, 호스트 반영, 드리프트 탐지, 관리 실행 |
| 런타임·제어 | `serve`, `mcp`, `live`, `control`, `approve`, `deny`, `ledger`, `task`, `hub` | IPC 데몬, 실행 중 설정 변경, 세션 제어, 승인, 작업 위임 |
| 감사·데이터 | `trail verify\|query`, `read`, `knowledge`, `cache`, `watch`, `backend`, `ext` | 해시 체인 검증·조회, 실행 시점 설정 조회, 검색 인덱스, 캐시, 지표 |

### Python & Node 클라이언트 (`Plugness`)

| 인터페이스 | 설명 |
| --- | --- |
| `Plugness.open(root, ...)` / `open_sync(root, ...)` | 로컬 `plugness serve` IPC 데몬에 연결하거나 자동 실행 |
| `.validate()` / `.plan()` / `.apply()` / `.drift()` | 설정 컴파일, 계획 검토, 반영, 드리프트 비교 |
| `.run(blueprint, ...)` / `.session(id)` | 승인 콜백과 `.control`을 갖춘 관리 세션 시작 또는 연결 |
| `.freeze()` / `.golden_verify()` / `.convert()` / `.doctor()` | 스냅샷 고정, frontend 변환, 호스트 점검 |
| `.reader` / `.ir` / `.live` / `.control` / `.approvals` | 실행 시점 설정, Live Config, 세션 제어, 승인 네임스페이스 |
| `.ledger` / `.tasks` / `.hub` / `.trail` / `.knowledge` / `.cache` / `.watch` | 작업 원장, Agent Hub, Action Trail, Knowledge, Cache, Watch |
| `.extensions.rule\|scanner\|classifier(...)` / `.backends.use(...)` | 인프로세스 확장 콜백 및 커스텀 백엔드 어댑터 등록 |

## 아키텍처

Core만 빌드하려면 이 저장소에서 `cargo build -p plugness-core --bin plugness`를 실행하세요. 호스트 관련 명령에는 `hosts/claude.yaml`과 `hosts/codex.yaml`을 `target/debug/hosts/`에 복사하세요. Core만 빌드하면 Cargo가 공유 잠금 파일에서 프런트엔드 의존성을 제거할 수 있습니다.

전체 빌드는 별도의 새 체크아웃에서 먼저 `assemble.py`로 두 프런트엔드 저장소를 조립한 다음 진행하세요.

```text
bindings/
  python/                 ← Python 패키지 (`plugness`, 비동기/동기 IPC 클라이언트)
  node/                   ← Node.js ESM 패키지 (`plugness`, TypeScript 타입 정의)

crates/                   ← 이 저장소의 코어 crate (전체 22개 중 6개)
  plugness-types/         ← 외부 의존성 없는 값 타입 (Duration, Level, UsdAmount, 오류 코드)
  plugness-platform/      ← OS 파일 보안 경계 (디렉터리 pinning, reparse point 거부)
  plugness-ir/            ← 순수 IR 파싱·정규화·검증·정책 평가 (I/O 없음)
  plugness-conformance/   ← 순수 적합성 출력 정규화
  plugness-core/          ← 런타임 서비스, Trail/Ledger/IPC 데몬, `plugness` CLI
  test-hosts/             ← 스크립트 기반 테스트 호스트 시뮬레이터 (실제 호스트 강제 증거 아님)

spec/                     ← 기계 판독 계약 (IR 스키마, API 정의, 오류 카탈로그, 보고서 스키마)
conformance/              ← 구현 독립 정답 벡터와 공유 시나리오
hosts/                    ← 호스트 선언 (`claude.yaml`, `codex.yaml`) 및 호환성 표
examples/                 ← 실행 가능한 설정 예제 (`harness-code-project`)
tools/                    ← 명세·적합성·호환성·감사·벤치마크·릴리스 도구
docs/                     ← 사용 설명서, 레퍼런스, 운영, 설계(SRS/RFC), 검증 이력
```

### 실행 파이프라인

```text
YAML / Turtle 프로젝트 파일
    │
    ▼
FEP Frontend (plugness-frontend-yaml / plugness-frontend-onto, frontends.lock 해시 검증)
    │
    ▼
plugness-ir (순수 검증, 정규화, 불변 snapshot ID 계산)
    │
    ▼
plugness-core ──── 정책 엔진 (Fence · Action Policy · Shield · Credential Broker)
                ── Action Trail (추가 전용 해시 체인, 실행 전 기록)
                ── 운영 서비스 (Task Ledger · Live Config · Control · Approvals · Budget)
    │
    ▼
호스트 경계 (Claude Code / Codex) ◄── `plugness doctor`로 집행 수준 측정 (L0–L3)
```

### Crate 의존성 그래프 (코어)

```text
plugness-core ──┬──► plugness-conformance ──► plugness-ir ──► plugness-types
                ├──► plugness-ir ───────────────────────────► plugness-types
                ├──► plugness-platform
                └──► plugness-types

test-hosts      (독립 테스트 픽스처 바이너리)
```

## 저장소 구성

| 저장소 | 역할 | 주요 산출물 |
| --- | --- | --- |
| [`eastlighting1/plugness`](https://github.com/eastlighting1/plugness) | 코어 런타임, CLI, IR, Python·Node 바인딩, 문서, 릴리스 패키징 | `plugness`, PyPI `plugness`, npm `plugness`, Windows x64 번들 |
| [`eastlighting1/plugness-iac`](https://github.com/eastlighting1/plugness-iac) | 엄격한 YAML 선언형 frontend, JSON 스키마, Pack 및 Preset | `plugness-frontend-yaml` |
| [`eastlighting1/plugness-onto`](https://github.com/eastlighting1/plugness-onto) | RDF/Turtle 온톨로지 frontend, 어휘, SHACL Shape 및 감사 질의 | `plugness-frontend-onto`, `plugness-onto` |

## 소스에서 빌드

각 저장소는 독립적으로 빌드하고 배포합니다. npm과 ZIP 통합 빌드는 새 체크아웃에서 `assemble.py`로 고정된 두 프런트엔드 소스를 가져옵니다.

**사전 요구 사항:** Python 3.11+, Rust 1.85+ (edition 2024), Git.

```bash
git clone https://github.com/eastlighting1/plugness.git plugness-build
cd plugness-build
python assemble.py

# 코어 CLI 빌드
cargo build --release --locked -p plugness-core --bin plugness

# 코어 + 두 frontend 전체 빌드
cargo build --release --locked \
  -p plugness-core -p iac-protocol -p plugness-frontend-onto \
  --bin plugness --bin plugness-frontend-yaml --bin plugness-frontend-onto --bin plugness-onto
```

일반 코드 변경 시 CI는 Core와 공통 계약을 검사하고 Windows 단위 테스트와 통합 테스트를 병렬로 실행합니다. 패키징만 변경하면 설치를 검증하며, 문서만 변경하면 README 변환을 확인합니다. 전체 워크스페이스 검사는 매일, 수동 CI 실행 시, 새 릴리스 빌드 전에 실행합니다.

```bash
cargo build --locked -p plugness-core --features test-fixtures --bin plugness-test-codex
cargo build --locked -p plugness-test-hosts --bins
PLUGNESS_TEST_CODEX_EXE="$PWD/target/debug/plugness-test-codex" \
  cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

Windows x64 번들 생성과 PyPI/npm 패키징 절차는 [`BUILD-PACKAGES.md`](BUILD-PACKAGES.md)에 정리되어 있습니다.

## 프로젝트 현황

현재 `0.1.5`(초기 알파) 단계이며 `0.x` 버전에서는 호환되지 않는 변경이 발생할 수 있습니다([`CHANGELOG.md`](CHANGELOG.md) 참고). 양쪽 frontend 컴파일, 정규 IR 검증, 정책 판정, 해시 체인 Action Trail, Task Ledger, Python/Node IPC 클라이언트는 로컬에서 구현·검증되었습니다. 실제 호스트 관리 실행은 단일 구현자 Codex 흐름까지 확인되었으며, 공개 `serve` 자동 worker 배정, Router 제출 API, 중단된 세션의 공개 resume은 후속 통합 범위입니다.

## 비목표 (Non-goals)

결정론적 통제를 약화시키는 패턴은 의도적으로 범위에서 제외합니다.

- **프롬프트 기반 가드레일 미사용.** 시스템 프롬프트는 작업 안내일 뿐, 정책 판정이나 OS/도구 경계를 대신하지 않습니다.
- **조용한 강제 수준 하향 금지.** 호스트가 요구된 집행 수준을 제공하지 못하면 몰래 완화하지 않고 명시적으로 실패합니다.
- **컴파일 중 암묵적 네트워크 I/O 금지.** frontend는 로컬 파일과 번들 자산만 읽으며, 원격 URL 조회나 환경 변수 암묵 보간을 수행하지 않습니다.
- **frontend의 직접 파일 쓰기 금지.** frontend는 읽기 전용 JSON-RPC 프로세스로 파일 계획만 반환하며, 경로 제한·백업·쓰기는 코어가 담당합니다.
- **Main Agent 대체 안 함.** Plugness는 경계 집행과 증거 기록을 맡고, 작업 분해와 결과 수용 판단은 Main Agent와 사람이 수행합니다.

## 문서 지도

- [`docs/README.md`](docs/README.md) — 독자별 전체 문서 색인
- [`docs/user/ecosystem/README.md`](docs/user/ecosystem/README.md) — 8장 구성 Agent Ecosystem 사용 설명서
- [`docs/user/case-studies/README.md`](docs/user/case-studies/README.md) — 상황별 케이스 스터디 6편
- [`docs/user/yaml.md`](docs/user/yaml.md), [`docs/user/ontology.md`](docs/user/ontology.md), [`docs/user/ontology-advanced.md`](docs/user/ontology-advanced.md), [`docs/user/presets.md`](docs/user/presets.md) — 설정 작성 및 추론·감사 가이드
- [`docs/reference/cli-and-schema.md`](docs/reference/cli-and-schema.md) — CLI·IR 스키마 레퍼런스
- [`docs/operations/runtime-operations.md`](docs/operations/runtime-operations.md) — 런타임 운영·비밀값·복구 가이드
- [`docs/design/SRS.md`](docs/design/SRS.md), [`docs/design/Philosophy.md`](docs/design/Philosophy.md), [`docs/design/Glossary.md`](docs/design/Glossary.md) — 요구 명세, 설계 원칙, 용어집
- [`CONTRIBUTING.md`](CONTRIBUTING.md), [`SECURITY.md`](SECURITY.md), [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md), [`CHANGELOG.md`](CHANGELOG.md)

## 기여하기

PR을 열기 전에 [`CONTRIBUTING.md`](CONTRIBUTING.md)와 [`docs/design/Philosophy.md`](docs/design/Philosophy.md)를 먼저 읽어 주세요(Conventional Commits 및 DCO 서명 필요). 아래 다섯 원칙은 타협하지 않습니다.

1. **순수 IR 유지** — `plugness-ir`과 `plugness-types`는 파일시스템·시계·네트워크 I/O를 수행하지 않습니다.
2. **전역 기본 거부** — 처리되지 않은 분기, 검사 실패, 타임아웃은 모두 거부로 귀결됩니다.
3. **선기록 후실행** — Action Trail 기록에 실패하면 통제 대상 행동을 실행하지 않습니다.
4. **가짜 호스트 증거 금지** — 합성 `test-hosts` 통과를 실제 Claude Code·Codex 강제 승인으로 간주하지 않습니다.
5. **명세 우선** — IR 및 프로토콜 변경은 구현보다 RFC가 먼저입니다.

보안 취약점은 공개 이슈에 올리지 말고 GitHub Security Advisory로 비공개 신고해 주세요([`SECURITY.md`](SECURITY.md)).

## 라이선스

[MIT License](LICENSE-MIT) 또는 [Apache License, Version 2.0](LICENSE-APACHE) 중 하나를 선택해 사용할 수 있습니다. 자세한 내용은 [LICENSE.md](LICENSE.md)를 참고하세요.
