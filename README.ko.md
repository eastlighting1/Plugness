<h1 align="center">Plugness</h1>

<p align="center">
  <strong>AI 코딩 에이전트를 위한 선언형 실행 하네스, 정책 런타임, 해시 체인 감사 로그</strong>
</p>

<p align="center">
  <a href="https://pypi.org/project/plugness/"><img src="https://img.shields.io/pypi/v/plugness" alt="PyPI version"></a>
  <a href="https://www.npmjs.com/package/plugness"><img src="https://img.shields.io/npm/v/plugness" alt="npm version"></a>
  <img src="https://img.shields.io/badge/status-alpha-D97706" alt="Alpha">
  <img src="https://img.shields.io/badge/engine-Rust-CE412B" alt="Rust">
  <img src="https://img.shields.io/badge/focus-local--first-0F766E" alt="Local-first">
  <a href="https://github.com/eastlighting1/Plugness/blob/main/LICENSE.md"><img src="https://img.shields.io/badge/license-MIT_OR_Apache--2.0-4B5563" alt="MIT OR Apache-2.0"></a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness/actions/workflows/ci.yml"><img src="https://github.com/eastlighting1/Plugness/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/eastlighting1/Plugness/actions/workflows/release.yml"><img src="https://github.com/eastlighting1/Plugness/actions/workflows/release.yml/badge.svg" alt="Release"></a>
</p>

<p align="center">
  <a href="#핵심-원칙">핵심 원칙</a> |
  <a href="#빠른-시작">빠른 시작</a> |
  <a href="#아키텍처와-구성-요소">아키텍처와 구성 요소</a> |
  <a href="#문서-안내">문서 안내</a> |
  <a href="#저장소-구조와-패키징">저장소 구조와 패키징</a>
</p>

<p align="center">
  <a href="https://github.com/eastlighting1/Plugness/blob/main/README.md">English</a> · <strong>한국어</strong> · <a href="https://github.com/eastlighting1/Plugness/blob/main/README.zh-CN.md">简体中文</a>
</p>

**Plugness**는 Claude Code나 Codex 같은 AI Agent를 정해진 규칙 안에서 안전하게 실행하는 도구입니다. 프롬프트에 금지 문장을 적어 두는 대신, 모델 바깥의 Rust 코어가 도구 정책 판정, 작업 공간 격리, 실행 중 제어, 감사 기록을 직접 강제합니다.

모델은 행동을 제안할 뿐이고, 실제 실행 여부는 Plugness가 결정합니다. 모든 규칙은 Git으로 관리할 수 있는 Strict YAML이나 RDF/OWL 온톨로지로 작성합니다. 두 형식 모두 같은 중간 표현(IR)으로 컴파일되며 의미가 같으면 동일한 스냅샷 ID를 만들어 냅니다.

## 핵심 원칙

Plugness의 모든 보안 경계는 세 가지 원칙으로 동작합니다.

1. **모델은 제안하고 Plugness가 결정합니다.** 모든 도구 호출, 입출력, 작업 위임, 네트워크 요청을 모델 바깥의 정책 코어가 `allow`, `ask`, `deny` 중 하나로 판정합니다.
2. **규칙이 없으면 거부합니다.** 일치하는 규칙이 없거나 검사기 오류, 비밀값 누락, 필수 집행 수준 미달이 발생하면 권한을 낮춰 진행하지 않고 즉시 거부합니다.
3. **기록한 다음 실행합니다.** 모든 판정과 실행 내역은 해시 체인으로 이어진 Action Trail에 먼저 기록됩니다. 기록에 실패하면 실행도 중단됩니다.

## 아키텍처와 구성 요소

Plugness는 설정 작성 단계와 실제 실행 단계를 공통 IR 기준으로 나눕니다. 프런트엔드는 설정 검증, 계획 확인, 세션 시작 시점에만 동작하고, 실행 중인 런타임은 이미 컴파일된 불변 스냅샷만 읽어 빠르게 판정합니다.

```mermaid
flowchart TD
    Y["YAML 프로젝트 (plugness.yaml)"] --> IAC["plugness-iac (YAML 프런트엔드)"]
    O["Ontology 프로젝트 (plugness.onto.ttl)"] --> ONTO["plugness-onto (온톨로지 프런트엔드)"]
    IAC --> IR["공통 정규 IR (15종 리소스)"]
    ONTO --> IR
    IR --> CORE["plugness 코어 & CLI (Rust)"]
    CORE --> VAL["설정 검증 · 스냅샷 · Golden Image"]
    CORE --> RT["정책 엔진 · Shield · Workcell · Action Trail"]
    CORE --> HOST["Claude Code · Codex 드라이버 & Node/Python 바인딩"]
```

전체 프로젝트는 역할에 따라 세 저장소로 나뉩니다.

- **`plugness` (현재 저장소)** : Rust 코어, IR 스키마, 정책 엔진, 런타임, 호스트 드라이버, CLI, Node.js·Python 바인딩을 담고 있습니다. 자세한 안내는 [한국어 문서 허브](docs/ko/README.md)에서 시작하세요.
- **[`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md)** : Strict YAML 파서, 번들 팩, 시작 프리셋을 관리하는 YAML 설정 프런트엔드 저장소입니다.
- **[`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md)** : Turtle/SHACL 검증, 제한 추론, 불변식, 읽기 전용 SPARQL 감사 질의를 관리하는 온톨로지 프런트엔드 저장소입니다.

## 빠른 시작

사전 빌드된 패키지는 **Windows x64** 환경의 **Python 3.11 이상** 또는 **Node.js 20 이상**을 지원합니다. 사용할 설정 형식에 맞는 패키지를 설치하세요.

| 입력 형식 | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| JSON IR 전용 | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

프런트엔드 없이 JSON IR만 바로 실행하는 방법은 [Direct JSON IR 예제](examples/direct-ir/README.md)에 있습니다. 패키지는 [PyPI](https://pypi.org/project/plugness/), [npm](https://www.npmjs.com/package/plugness), [GitHub Releases](https://github.com/eastlighting1/Plugness/releases)에서도 받을 수 있습니다.

프로젝트 로컬로 설치했다면 아래 명령 앞에 `uv run`이나 `npx`를 붙여 실행하세요.

```sh
# 1. 프리셋으로 새 프로젝트 초기화 (YAML 또는 Ontology)
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
# 온톨로지로 시작할 때: plugness --root my-project init --frontend onto --preset readonly

# 2. 번들 팩 해시 고정 및 설정 검증
plugness --root my-project pack lock
plugness --root my-project validate

# 3. 호스트 요구 사항 확인 및 실측 집행 수준 점검
plugness --root my-project plan --host codex
plugness --root my-project doctor --probe --host codex
```

소스에서 직접 빌드하고 테스트하려면 Rust 1.85 이상(edition 2024)이 필요합니다. 먼저 `assemble.py`로 Cargo workspace를 준비한 뒤 테스트를 실행하세요.

```sh
python assemble.py
cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

## 문서 안내

처음 시작한다면 [10분 첫 실습 가이드](examples/quickstart-walkthrough/README.ko.md), [한국어 문서 허브](docs/ko/README.md), 또는 [1장. 시작하기](docs/user/ecosystem/01-getting-started.md)부터 읽어 보세요. 전체 언어별 색인은 [docs/README.md](docs/README.md)에 있습니다.

- **설정 작성** : [프리셋 안내](docs/ko/presets.md), [YAML 가이드](docs/ko/yaml.md), [Ontology 가이드](docs/ko/ontology.md), [Ontology 추론·감사 질의](docs/ko/ontology-advanced.md)
- **기능 설명서와 실전 사례** : [Agent Ecosystem 설명서 01–09장](docs/user/ecosystem/README.md), [케이스 스터디 CS-A–F](docs/user/case-studies/README.md), [운영·복구 가이드](docs/ko/operations.md)
- **레퍼런스와 바인딩** : [CLI·스키마 레퍼런스](docs/reference/cli-and-schema.md), [오류 코드 안내](docs/ko/errors.md), [아키텍처](docs/ko/architecture.md), [Node.js 바인딩](bindings/node/README.ko.md), [Python 바인딩](bindings/python/README.ko.md)
- **설계 명세** : [요구 명세(SRS)](docs/design/SRS.md), [설계 원칙](docs/design/Philosophy.md), [용어 사전](docs/design/Glossary.md), [구현 계약 목록](docs/design/contracts/README.md)

## 저장소 구조와 패키징

코어 저장소의 주요 폴더와 역할은 다음과 같습니다.

- `crates/` : Rust 코어 워크스페이스입니다.
  - `plugness-types` : 공통 타입과 오류 카탈로그
  - `plugness-ir` : 정규 IR과 스키마 검증
  - `plugness-platform` : OS 격리 프리미티브
  - `plugness-core` : 정책 엔진, 런타임, 호스트 드라이버, CLI
  - `plugness-conformance` : 적합성 테스트 러너
  - `test-hosts` : 테스트용 호스트 시뮬레이터
- `bindings/` : CLI와 같은 코어를 호출하는 IPC 클라이언트입니다.
  - [Node.js 바인딩](bindings/node/README.ko.md)
  - [Python 바인딩](bindings/python/README.ko.md)
- 계약과 검증
  - [`spec/`](spec/README.md) : IR 스키마, API 정의, 오류 코드 카탈로그
  - [`conformance/`](conformance/README.md) : 구현 독립 적합성 테스트 벡터
  - [`hosts/`](hosts/README.md) : Claude Code·Codex 버전별 호스트 능력 선언
- 문서와 예제
  - [`docs/`](docs/README.md) : 다국어 사용자 문서와 설계 명세
  - `examples/` : 바로 실행해 볼 수 있는 예제 프로젝트
- 도구, 자동화, 품질 관리
  - [`tools/`](tools/README.md) : 스키마 생성, 적합성 검사, 릴리스 스크립트
  - `ci/`, `.github/` : CI 설정과 GitHub Actions 워크플로 템플릿
  - `fuzz/` : 파서 퍼징 테스트
  - `eval/` : 모델 행동 평가 과제
  - `vendor/` : 오프라인 잠금 빌드용 의존성

패키지 빌드 진입점은 [Cargo.toml](Cargo.toml), [bindings/node/package.json](bindings/node/package.json), [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml)입니다. 릴리스 패키징 절차는 [BUILD-PACKAGES.md](BUILD-PACKAGES.md)에서 확인할 수 있으며, 소스 아카이브는 아래 명령으로 생성합니다.

```sh
python tools/release/source-distribution.py --out dist/source.tar
```

## 참여 및 정책

빌드 환경, 테스트 방법, 커밋 규칙은 [기여 안내](CONTRIBUTING.md)를 참고하세요. 보안 취약점은 [보안 정책](SECURITY.md)에 따라 비공개로 신고해 주시고, 모든 참여자는 [행동 강령](CODE_OF_CONDUCT.md)을 따릅니다.

버전별 변경 내역은 [변경 기록](CHANGELOG.md)에 있으며, 라이선스는 [MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE) 이중 라이선스입니다([LICENSE.md](LICENSE.md)).
