# Plugness

> 언어: [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

**Plugness**는 AI Agent(Claude Code, Codex)를 결정론적 정책 판정, 격리된 작업 공간(Workcell), 실행 중 제어, 해시 체인 감사 기록(Action Trail) 위에서 안전하게 운영하기 위한 선언형 하네스입니다.

모델은 행동을 제안하고, Plugness가 결정합니다. 모든 규칙은 버전 관리되는 선언형 설정—**Strict YAML**(`plugness-iac`) 또는 **RDF/OWL 온톨로지**(`plugness-onto`)—으로 작성되며, 공통 중간 표현(IR)으로 컴파일되어 하나의 Rust 코어가 일관되게 판정합니다.

## 핵심 원칙

1. **모델은 제안하고 Plugness가 결정한다.** 모든 도구 호출, 입출력, 위임, 네트워크 요청을 모델 바깥의 정책 코어가 `allow` / `ask` / `deny`로 판정합니다. 프롬프트의 금지 문장은 보안 통제가 아닙니다.
2. **규칙이 없으면 거부한다(fail closed).** 일치하는 규칙이 없거나, 검사기 오류·비밀값 누락·필수 집행 수준 미달이 발생하면 자동으로 거부합니다.
3. **기록한 다음 실행한다.** 모든 판정과 실행은 해시 체인으로 이어진 Action Trail에 먼저 기록된 뒤 진행됩니다.

## 아키텍처와 구성 요소

```text
  YAML 프로젝트 (plugness.yaml)          Ontology 프로젝트 (plugness.onto.ttl)
        │                                          │
        ▼                                          ▼
  plugness-iac (YAML 프런트엔드)        plugness-onto (온톨로지 프런트엔드)
  - Strict YAML, 팩, 병합,              - RDF/Turtle, SHACL 형태 검증,
    rules 축약, Brief 템플릿              고정 추론, SPARQL 감사 질의
        │                                          │
        └──────────────► 공통 정규 IR ◄─────────────┘
                              │
                              ▼
                   plugness (Rust 코어 & CLI)
                   - 스키마·의미 검증, 스냅샷, Golden Image
                   - 정책 엔진, Shield, Credential Broker, Budget Guard
                   - Workcell, Task Ledger, Live Config, Action Trail
                   - 호스트 드라이버(Claude Code, Codex) · Node/Python 바인딩
```

| 구성 요소 | 위치 | 역할 | 문서 (EN / KO / ZH-CN) |
| --- | --- | --- | --- |
| **`plugness`** (코어) | `.` (`crates/plugness-*`, `bindings/`) | IR 스키마, 정책 엔진, 런타임, 호스트 드라이버, CLI, Node·Python 바인딩 | [EN](docs/en/README.md) · [KO](docs/ko/README.md) · [ZH-CN](docs/zh-CN/README.md) |
| **`plugness-iac`** | [plugness-iac/](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md) | Terraform 스타일 Strict YAML 설정 프런트엔드, 팩, 프리셋 | [EN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.zh-CN.md) |
| **`plugness-onto`** | [plugness-onto/](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md) | 제한 추론·불변식·SPARQL 감사 질의를 지원하는 RDF/Turtle 온톨로지 프런트엔드 | [EN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.md) · [KO](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md) · [ZH-CN](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.zh-CN.md) |

두 설정 프런트엔드는 동일한 15종 리소스를 다루며 의미가 같으면 동일한 스냅샷 ID를 생성합니다. `plugness convert`로 YAML과 온톨로지 프로젝트 간 상호 변환도 가능합니다.

## 빠른 시작

Windows x64에서 Python 3.11 이상 또는 Node.js 20 이상으로 설치하세요. 아래 방법 중 하나를 선택하세요.

| 입력 형식 | Python | Node.js |
| --- | --- | --- |
| JSON IR + YAML + Turtle | `uv add plugness` | `npm i plugness` |
| JSON IR | `uv add plugness-core` | `npm i plugness-core` |
| JSON IR + YAML | `uv add "plugness-core[iac]"` | `npm i plugness-core plugness-iac` |
| JSON IR + Turtle | `uv add "plugness-core[onto]"` | `npm i plugness-core plugness-onto` |

[JSON IR](examples/direct-ir/README.md) · [PyPI](https://pypi.org/project/plugness/) · [npm](https://www.npmjs.com/package/plugness) · [ZIP](https://github.com/eastlighting1/Plugness/releases)

프로젝트에 설치했다면 아래 `plugness` 대신 `uv run plugness` 또는 `npx plugness`를 사용하세요.

```powershell
# 1. 프리셋으로 새 프로젝트 초기화 (YAML 또는 Ontology)
mkdir my-project
plugness --root my-project init --frontend yaml --preset readonly
# 또는: plugness --root my-project init --frontend onto --preset readonly

# 2. 번들 팩 해시 고정 및 설정 검증
plugness --root my-project pack lock
plugness --root my-project validate

```

`plugness-core` 0.1.5의 `readonly` 프리셋에서는 `validate`가 성공해도 `plan`이 `PLG-6013`을 보고할 수 있습니다. `limits/operator-deny-bash` 규칙은 Bash가 제공하지 않는 `argv`를 검사하므로 이 규칙으로 Bash 실행을 차단할 수 없습니다. 이후 버전에서는 수정되었습니다.

```powershell
# 3. 호스트 요구 사항 확인 및 실측 집행 수준 점검
plugness --root my-project plan --host codex
plugness --root my-project doctor --probe --host codex
```

소스에서 빌드·테스트(Rust 1.85+ / edition 2024):

```sh
python assemble.py
cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures
```

## 문서

- **문서 허브**: [English](docs/en/README.md) | [한국어](docs/ko/README.md) | [简体中文](docs/zh-CN/README.md) | [전체 안내](docs/README.md)
- **설정 작성 가이드**:
  - YAML: [EN](docs/en/yaml.md) · [KO](docs/ko/yaml.md) · [ZH-CN](docs/zh-CN/yaml.md)
  - Ontology: [EN](docs/en/ontology.md) · [KO](docs/ko/ontology.md) · [ZH-CN](docs/zh-CN/ontology.md)
  - Ontology 추론·감사 질의: [EN](docs/en/ontology-advanced.md) · [KO](docs/ko/ontology-advanced.md) · [ZH-CN](docs/zh-CN/ontology-advanced.md)
  - 프리셋: [EN](docs/en/presets.md) · [KO](docs/ko/presets.md) · [ZH-CN](docs/zh-CN/presets.md)
- **운영 및 복구**: [EN](docs/en/operations.md) · [KO](docs/ko/operations.md) · [ZH-CN](docs/zh-CN/operations.md)
- **Agent Ecosystem 기능 설명서 (01–09장)**: [EN](docs/en/ecosystem/README.md) · [KO](docs/user/ecosystem/README.md) · [ZH-CN](docs/zh-CN/ecosystem/README.md)
- **케이스 스터디 (CS-A–F)**: [EN](docs/en/case-studies/README.md) · [KO](docs/user/case-studies/README.md) · [ZH-CN](docs/zh-CN/case-studies/README.md)
- **레퍼런스 및 명세**: [CLI·스키마 레퍼런스](docs/reference/cli-and-schema.md) · [요구 명세(SRS)](docs/design/SRS.md) · [용어 사전](docs/design/Glossary.md) · [설계 원칙](docs/design/Philosophy.md) · [구현 계약 목록](docs/design/contracts/README.md)
- **언어 바인딩**: [Node.js (`plugness`)](bindings/node/README.ko.md) · [Python (`plugness`)](bindings/python/README.ko.md)

## 저장소 구조

| 경로 | 내용 |
| --- | --- |
| [docs/](docs/README.md) | 다국어(`en/`, `ko/`, `zh-CN/`) 및 독자별 문서(`user/`, `reference/`, `operations/`, `design/`, `development/`, `history/`) |
| `crates/` (`python assemble.py`) | 단일 Cargo workspace: 코어(`plugness-*`), YAML 프런트엔드(`iac-*`), 온톨로지 프런트엔드(`onto-*`, `plugness-frontend-onto`), 테스트 호스트(`test-hosts`) |
| `bindings/` | [Node.js](bindings/node/README.ko.md)·[Python](bindings/python/README.ko.md) 바인딩 |
| [spec/](spec/README.md) | 기계 판독 계약: IR·YAML·Ontology 스키마, API·오류 카탈로그 |
| [conformance/](conformance/README.md) | 구현 독립 적합성 벡터와 공유 시나리오 |
| [hosts/](hosts/README.md) | 호스트(Claude Code, Codex) 능력 선언과 호환성 표(`compat/`) |
| [plugness-iac/](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md) | YAML 프런트엔드 팩, 프리셋, 문법 코퍼스 및 전용 도구 |
| [plugness-onto/](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md) | 온톨로지 프런트엔드 질의, 추론 규칙, 불변식, 코퍼스 및 전용 도구 |
| `fuzz/`, `eval/`, `examples/` | fuzz harness(별도 Cargo 패키지), 모델 평가 과제, 예제 프로젝트 |
| [tools/](tools/README.md) | 명세 생성, 적합성, 호환성, 릴리스, 감사, 벤치마크, 제품 회귀 도구 |
| `ci/`, `.github/` | 기본 CI, 릴리스·호환성 템플릿, 이슈·PR 양식, Dependabot |
| `vendor/` | 오프라인 잠금 빌드에 필요한 vendored 의존성 |
| [tracking/](tracking/README.md) | 개발 인수 기록과 구조 카탈로그(실행 로그·증거 원본은 릴리스 자산으로 배포) |

## 패키징 경계

이 디렉터리가 GitHub 소스 루트입니다. 패키지 진입점은 [Cargo.toml](Cargo.toml)(Rust workspace), [bindings/node/package.json](bindings/node/package.json)(Node.js), [bindings/python/plugness/pyproject.toml](bindings/python/plugness/pyproject.toml)(Python)입니다. 소스 아카이브는 `python tools/release/source-distribution.py --out dist/source.tar`로 생성합니다.

## 참여 및 정책

- [기여 안내](CONTRIBUTING.md) (빌드, 테스트, Conventional Commits, DCO)
- [보안 정책](SECURITY.md) (비공개 취약점 신고)
- [행동 강령](CODE_OF_CONDUCT.md)
- [변경 기록](CHANGELOG.md)
- 라이선스: [MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE) 이중 라이선스 ([LICENSE.md](LICENSE.md)).
