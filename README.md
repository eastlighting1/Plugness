# plugness 0.1.0

Rust runtime, CLI, Python and Node clients. [Windows x64 bundle](https://github.com/eastlighting1/plugness/releases/tag/v0.1.0)

Build in a fresh checkout with Python 3.11+ and Rust 1.85+. The script downloads the other two v0.1.0 repositories and restores the shared workspace. Use this disposable checkout for builds only.

~~~sh
python assemble.py
cargo build --release --locked -p plugness-core --bin plugness
~~~

## Assembled workspace

Plugness의 소스, 선언형 frontend, 언어 바인딩과 개발 도구를 포함하는 배포 루트입니다. 이 폴더의 구조 정리는 출시 승인 또는 패키지 게시 완료를 뜻하지 않습니다.

## 폴더 구조

| 경로 | 내용 |
| --- | --- |
| [docs/](docs/README.md) | 독자별 문서: `user/`(사용 설명서), `reference/`, `operations/`, `design/`(명세·RFC·계약), `development/`(테스트 설계·추적성), `history/` |
| [crates/](crates/) | 모든 Rust crate. 루트 `Cargo.toml`이 하나의 workspace로 묶는다: core(`plugness-*`), YAML frontend(`iac-*`), Ontology frontend(`onto-*`, `plugness-frontend-onto`), 테스트 호스트(`test-hosts`) |
| `bindings/` | Node(`node/`)·Python(`python/`) 바인딩 |
| [spec/](spec/README.md) | 도구와 구현이 읽는 기계 판독 계약: IR·frontend 스키마, API·오류 카탈로그 |
| [conformance/](conformance/README.md) | 구현과 무관한 정답 벡터와 공유 시나리오 |
| `hosts/` | 호스트(Claude, Codex) 선언과 호환성 표(`compat/`) |
| `plugness-iac/` | YAML frontend의 preset·pack, corpus, 검증 도구와 기록 |
| `plugness-onto/` | Ontology frontend의 질의·규칙·invariant, corpus, 도구 |
| `Test/` | 실행 스크립트 |
| `fuzz/`, `eval/`, `examples/` | fuzz harness(별도 Cargo 패키지), 모델 평가 입력·도구, 예제 프로젝트 |
| [tools/](tools/README.md) | 개발·검사·릴리스 도구. 용도별 하위 폴더(`spec`, `conformance`, `compat`, `release`, `audit`, `bench`, `product-tests`, `case-studies`, `dev`) |
| `ci/` | 릴리스·호환성 CI 템플릿, MSRV·Linux 실행 스크립트 |
| `.github/` | 기본 CI(`workflows/ci.yml`), 이슈·PR 양식, Dependabot |
| `vendor/` | 소스 빌드에 필요한 vendored dependency |
| `tracking/` | 개발 이력·검토·검증 증거. 현재 결과와 과거 기록을 구분해서 읽습니다. |
| `dist/`, `artifacts/` | 생성 산출물. Git 및 소스 아카이브 대상이 아닙니다. |

## 문서

- [Agent Ecosystem 사용 설명서](docs/user/ecosystem/README.md), [케이스 스터디](docs/user/case-studies/README.md)
- [문서 안내](docs/README.md)
- [요구 명세](docs/design/SRS.md), [용어](docs/design/Glossary.md), [설계 원칙](docs/design/Philosophy.md)
- [WBS](docs/history/WBS.md)
- [전체 테스트 설계](docs/development/testing/Test-Scenarios.md)
- [Ecosystem 서비스별 테스트 설계](docs/development/testing/Ecosystem/Test-Scenarios.md)
- [폴더 정리와 배포 범위](docs/development/repository-layout.md)

## 패키징 경계

GitHub 소스 루트는 이 디렉터리입니다. Python 패키지의 빌드 진입점은 [pyproject.toml](bindings/python/pyproject.toml), Node 패키지는 [package.json](bindings/node/package.json), Rust workspace는 [Cargo.toml](Cargo.toml)입니다. 전체 저장소를 그대로 PyPI 패키지 내용으로 취급하지 않습니다.

소스 아카이브 도구는 `python tools/release/source-distribution.py --out dist/source.tar`입니다(이 디렉터리에서 실행). 아카이브 생성은 컴파일·배포·게시를 수행하지 않습니다. 실제 패키지의 외부 실행 파일 의존성과 배포 검증은 별도 확인이 필요합니다.

## 참여

- [기여 안내](CONTRIBUTING.md): 빌드, 테스트, 커밋 규칙(Conventional Commits, DCO)
- [보안 정책](SECURITY.md): 취약점은 비공개로 신고합니다
- [행동 강령](CODE_OF_CONDUCT.md)
- [변경 기록](CHANGELOG.md)

라이선스: [안내](LICENSE.md), [MIT](LICENSE-MIT), [Apache-2.0](LICENSE-APACHE).
