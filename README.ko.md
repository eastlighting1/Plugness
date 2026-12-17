# Plugness

> 언어: [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

**Plugness**는 Claude Code나 Codex 같은 AI Agent를 정해진 규칙 안에서 안전하게 실행하는 선언형 하네스입니다. 프롬프트의 금지 문장에 의존하는 대신, 모델 바깥의 단일 Rust 코어에서 도구 정책 판정, 격리된 작업 공간(Workcell), 실행 중 제어, 해시 체인 감사 기록(Action Trail)을 일관되게 강제합니다.

모델은 행동을 제안할 뿐이고, 실제 실행 여부는 Plugness가 결정합니다. 모든 규칙은 Git으로 버전 관리할 수 있는 **Strict YAML**(`plugness-iac`) 또는 **RDF/OWL 온톨로지**(`plugness-onto`)로 작성합니다. 두 프런트엔드는 같은 15종 리소스를 공통 중간 표현(IR)으로 컴파일하며 의미가 같으면 동일한 스냅샷 ID를 만들어 내므로, 팀에 맞는 표기법을 고르고 `plugness convert`로 두 형식 사이를 오갈 수도 있습니다.

## 핵심 원칙

Plugness의 모든 보안 경계는 세 가지 원칙을 따릅니다. 첫째, **모델은 제안하고 Plugness가 결정합니다.** 모든 도구 호출, 입출력, 위임, 네트워크 요청을 모델 바깥의 정책 코어가 `allow`, `ask`, `deny`로 판정합니다. 둘째, **규칙이 없으면 거부합니다(fail closed).** 일치하는 규칙이 없거나 검사기 오류, 비밀값 누락, 필수 집행 수준 미달이 발생하면 조용히 낮추지 않고 즉시 거부합니다. 셋째, **기록한 다음 실행합니다.** 모든 판정과 실행은 해시 체인으로 이어진 Action Trail에 먼저 기록되며, 기록에 실패하면 실행도 중단됩니다.

## 아키텍처와 구성 요소

Plugness는 공통 정규 IR을 중심으로 설정 작성과 런타임 집행을 분리합니다. 프런트엔드는 검증, 계획, 고정, 세션 시작 시점에만 동작하고, 실제 런타임 코어는 이미 컴파일된 불변 스냅샷만 읽어 빠르게 판정합니다.

```mermaid
flowchart TD
    Y["YAML 프로젝트 (plugness.yaml)"] --> IAC["plugness-iac (Strict YAML, 팩, 병합, rules)"]
    O["Ontology 프로젝트 (plugness.onto.ttl)"] --> ONTO["plugness-onto (Turtle, SHACL, 추론, SPARQL)"]
    IAC --> IR["공통 정규 IR (15종 리소스)"]
    ONTO --> IR
    IR --> CORE["plugness 코어 & CLI (Rust)"]
    CORE --> VAL["스키마·의미 검증, 스냅샷, Golden Image"]
    CORE --> RT["정책 엔진, Shield, Broker, Budget, Workcell, Action Trail"]
    CORE --> HOST["호스트 드라이버 (Claude Code, Codex) & Node/Python 바인딩"]
```

전체 프로젝트는 세 저장소로 나뉘어 관리됩니다. 현재 저장소인 **`plugness`**는 Rust 코어, IR 스키마, 정책 엔진, 런타임, 호스트 드라이버, CLI, Node.js·Python 바인딩을 담당합니다([EN](docs/en/README.md) · [KO](docs/ko/README.md) · [ZH-CN](docs/zh-CN/README.md)). YAML 프런트엔드는 [**`Plugness-IaC`**](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md)에서 번들 팩, 프리셋, Strict YAML 파서와 함께 관리합니다([EN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md)). 온톨로지 프런트엔드는 [**`Plugness-Onto`**](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md)에서 SHACL 형태 검증, 제한 추론, 불변식, 읽기 전용 SPARQL 감사 질의와 함께 관리합니다([EN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md)).

## 빠른 시작

현재 사전 빌드된 패키지는 **Windows x64** 환경의 **Python 3.11 이상** 또는 **Node.js 20 이상**을 지원합니다. 사용할 설정 형식에 맞는 패키지를 설치하세요.

| 입력 형식 | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| JSON IR 전용 | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

프런트엔드 없이 JSON IR만 쓰는 방법은 [Direct JSON IR 예제](examples/direct-ir/README.md)에서 볼 수 있으며, 패키지는 [PyPI](https://pypi.org/project/plugness/), [npm](https://www.npmjs.com/package/plugness), [GitHub Releases(Windows ZIP)](https://github.com/eastlighting1/Plugness/releases)에서 받을 수 있습니다. 프로젝트 로컬로 설치했다면 아래 명령 앞에 `uv run` 또는 `npx`를 붙여 실행하세요.

```sh
# 1. 프리셋으로 새 프로젝트 초기화 (YAML 또는 Ontology)
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
# 또는: plugness --root my-project init --frontend onto --preset readonly

# 2. 번들 팩 해시 고정 및 설정 검증
plugness --root my-project pack lock
plugness --root my-project validate

# 3. 호스트 요구 사항 확인 및 실측 집행 수준 점검
plugness --root my-project plan --host codex
plugness --root my-project doctor --probe --host codex
```

소스에서 직접 빌드하고 테스트하려면 Rust 1.85 이상(edition 2024)이 필요하며, 먼저 `assemble.py`로 Cargo workspace를 준비한 뒤 테스트를 실행합니다.

```sh
python assemble.py
cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

## 문서

전체 문서는 [한국어 문서 허브](docs/ko/README.md)에서 시작할 수 있습니다([English](docs/en/README.md) · [简体中文](docs/zh-CN/README.md) · [전체 색인](docs/README.md)).

설정을 작성할 때는 YAML 가이드([EN](docs/en/yaml.md) · [KO](docs/ko/yaml.md) · [ZH-CN](docs/zh-CN/yaml.md)), Ontology 가이드([EN](docs/en/ontology.md) · [KO](docs/ko/ontology.md) · [ZH-CN](docs/zh-CN/ontology.md)), Ontology 추론·감사 질의([EN](docs/en/ontology-advanced.md) · [KO](docs/ko/ontology-advanced.md) · [ZH-CN](docs/zh-CN/ontology-advanced.md)), 프리셋 안내([EN](docs/en/presets.md) · [KO](docs/ko/presets.md) · [ZH-CN](docs/zh-CN/presets.md))를 참고하세요.

실무 운영과 전체 기능 흐름은 운영·복구 가이드([EN](docs/en/operations.md) · [KO](docs/ko/operations.md) · [ZH-CN](docs/zh-CN/operations.md)), Agent Ecosystem 설명서 01–09장([EN](docs/en/ecosystem/README.md) · [KO](docs/user/ecosystem/README.md) · [ZH-CN](docs/zh-CN/ecosystem/README.md)), 케이스 스터디 CS-A–F([EN](docs/en/case-studies/README.md) · [KO](docs/user/case-studies/README.md) · [ZH-CN](docs/zh-CN/case-studies/README.md))에 정리되어 있습니다.

정확한 명령어, 스키마, 규범 명세와 라이브러리 API는 [CLI·스키마 레퍼런스](docs/reference/cli-and-schema.md), [요구 명세(SRS)](docs/design/SRS.md), [용어 사전](docs/design/Glossary.md), [설계 원칙](docs/design/Philosophy.md), [구현 계약 목록](docs/design/contracts/README.md), 그리고 [Node.js](bindings/node/README.ko.md)·[Python](bindings/python/README.ko.md) 바인딩 문서에서 확인할 수 있습니다.

## 저장소 구조와 패키징

이 코어 저장소에서 `crates/`는 Rust 코어 워크스페이스(`plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core`, `plugness-conformance`, `test-hosts`)를 담고 있으며, `bindings/`는 [Node.js](bindings/node/README.ko.md)와 [Python](bindings/python/README.ko.md) IPC 바인딩을 제공합니다. 기계 판독 계약(IR 스키마, API 정의, 오류 카탈로그)은 [spec/](spec/README.md)에, 구현 독립 적합성 벡터와 공유 시나리오는 [conformance/](conformance/README.md)에, 버전별 호스트 능력 선언과 호환성 표는 [hosts/](hosts/README.md)에 있습니다.

그 밖에 [docs/](docs/README.md)(다국어 문서·명세·개발 자료), `fuzz/`, `eval/`, `examples/`, [tools/](tools/README.md), `ci/`, `.github/`, `vendor/`(오프라인 잠금 빌드 의존성), [tracking/](tracking/README.md)(인수 기록과 구조 카탈로그; 실행 로그 원본은 릴리스 자산으로 배포)가 함께 구성되어 있습니다.

패키지 진입점은 [Cargo.toml](Cargo.toml), [bindings/node/package.json](bindings/node/package.json), [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml)입니다. 릴리스 패키징 절차는 [BUILD-PACKAGES.md](BUILD-PACKAGES.md)에 있으며, 소스 아카이브는 `python tools/release/source-distribution.py --out dist/source.tar`로 생성합니다.

## 참여 및 정책

빌드, 테스트, Conventional Commits, DCO 규칙은 [기여 안내](CONTRIBUTING.md)에서 확인하세요. 보안 취약점은 [보안 정책](SECURITY.md)에 따라 비공개로 신고해 주시고, 참여 시 [행동 강령](CODE_OF_CONDUCT.md)을 지켜 주세요. 버전별 변경 내역은 [변경 기록](CHANGELOG.md)에 있으며, 라이선스는 [MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE) 이중 라이선스입니다([LICENSE.md](LICENSE.md)).
