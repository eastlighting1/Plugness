# 기여 안내

Plugness에 관심을 가져 주셔서 고맙습니다. 이 문서는 버그 신고, 문서 수정, 코드 기여의 절차를 설명합니다.

- 보안 취약점은 이슈로 올리지 말고 [SECURITY.md](SECURITY.md)의 절차를 따릅니다.
- 모든 참여자는 [행동 강령](CODE_OF_CONDUCT.md)을 지킵니다.

## 시작하기 전에

| 하려는 일 | 먼저 할 일 |
|---|---|
| 버그 신고 | 같은 이슈가 있는지 검색하고, 버그 신고 양식으로 올립니다. `plugness --version`과 `plugness doctor --json` 출력을 붙여 주세요 |
| 기능 제안 | 기능 제안 양식으로 이슈를 엽니다. 무엇이 불편한지부터 적어 주세요 |
| 설정 형식(IR)·프로토콜 변경 | 코드보다 먼저 [RFC](docs/design/rfcs/README.md)를 씁니다. 명세([SRS](docs/design/SRS.md))는 구현이 몰래 바꾸지 않습니다 |
| 오타·문서 수정 | 바로 PR을 보내도 됩니다 |
| 큰 코드 변경 | 이슈에서 방향을 먼저 맞춥니다. 리뷰가 빨라집니다 |

## 개발 환경

| 도구 | 버전 | 쓰는 곳 |
|---|---|---|
| Rust | 1.85 이상 (MSRV 1.85, edition 2024) | 모든 crate |
| Python | 3.11 이상 | Python 바인딩, `tools/`, `eval/` |
| Node.js | 20 이상 | Node 바인딩, `tools/*.mjs` |
| PowerShell 7 | 선택 | Windows 검사 스크립트 |

## 저장소 구조

| 경로 | 내용 |
|---|---|
| `crates/` | 코어 Rust crate : `plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core`, `plugness-conformance`, `test-hosts` |
| `bindings/` | Node·Python IPC 바인딩 |
| `spec/` | 도구와 구현이 읽는 계약 : IR 스키마, API·오류 카탈로그. 사용법은 [spec/README.md](spec/README.md)를 참고하세요 |
| `conformance/` | 적합성 벡터(`core/`)와 공유 시나리오(`scenarios/`). 자세한 내용은 [conformance/README.md](conformance/README.md)에 있습니다 |
| `hosts/` | 호스트 선언과 호환성 표 |
| `fuzz/`, `eval/`, `examples/` | fuzz harness(별도 Cargo 패키지), 모델 평가 과제, 예제 프로젝트 |
| `docs/` | 사용 설명서, 명세, RFC, 테스트 설계 |
| `tools/` | 개발·검사·릴리스 도구. 용도별 폴더와 사용법은 [tools/README.md](tools/README.md)에 있습니다 |
| `ci/` | 릴리스·호환성 CI 템플릿 |

YAML 프런트엔드(`iac-*`, 팩, 프리셋)는 [Plugness-IaC](https://github.com/eastlighting1/Plugness-IaC)에서, 온톨로지 프런트엔드(`onto-*`, `plugness-frontend-onto`, 질의, 불변식)는 [Plugness-Onto](https://github.com/eastlighting1/Plugness-Onto)에서 각각 별도 저장소로 관리합니다.

코어 Rust crate는 루트 `Cargo.toml` 하나의 workspace에 모여 있고 `Cargo.lock`과 `target/`도 하나입니다. `fuzz/`만 별도 Cargo 패키지입니다. 구조와 이동 기록은 [repository-layout.md](docs/development/repository-layout.md)에 있습니다.

## 빌드와 테스트

저장소 루트에서 먼저 `python assemble.py`로 워크스페이스를 준비한 뒤 실행합니다.

```sh
# 0. 워크스페이스 준비
python assemble.py

# 1. Core 테스트용 Codex 실행 파일과 호스트 시뮬레이터 빌드
cargo build --locked -p plugness-core --features test-fixtures --bin plugness-test-codex
cargo build --locked -p plugness-test-hosts --bins
# PLUGNESS_TEST_CODEX_EXE에 위 실행 파일 경로를 지정합니다 (예: target/debug/plugness-test-codex[.exe])

# 2. 전체 코어 workspace 테스트 (CI와 동일)
cargo test --locked --workspace --features plugness-core/test-fixtures,plugness-platform/test-fixtures

# 3. 코어 crate만 선택 테스트
cargo test --locked -p plugness-core --features test-fixtures
```

### 포맷과 lint

기존 코드는 아직 `rustfmt` 기본 형식으로 통일되어 있지 않습니다(전체 포맷 정리는 별도 작업으로 한 번에 합니다). 그때까지는 다음을 지켜 주세요.

- 고친 부분만 주변 코드의 형식에 맞춥니다. 고치지 않은 파일 전체를 다시 포맷하는 커밋은 리뷰를 어렵게 하므로 보내지 않습니다.
- 새 파일은 `rustfmt`로 포맷합니다.
- `cargo clippy`의 새 경고를 늘리지 않습니다.

### 실제 호스트 테스트

Claude Code나 Codex를 실제로 실행하는 테스트는 API 키와 호스트 설치가 필요하므로 기본 테스트에서 빠져 있습니다. 해당 영역을 고쳤다면 PR 설명에 어떤 호스트 버전으로 확인했는지 적어 주세요. 호스트 호환 범위는 `hosts/compat/matrix.yaml`에 있습니다.

### 적합성 벡터

판정, Ledger, Live Config, Reader 등의 동작을 바꾸면 `conformance/core/`의 벡터가 실패할 수 있습니다. 벡터를 고쳐서 통과시키지 말고, 동작 변경이 의도한 것인지 먼저 확인합니다. 의도한 변경이면 벡터와 `conformance/core/CHANGELOG.md`를 함께 고칩니다.

## 코딩 규칙

- **실패하면 거부합니다(fail closed).** 판정, Shield, 기록, 비밀값 경로에서 오류가 나면 허용하지 않습니다. 새 코드 경로도 같은 원칙을 따릅니다.
- **오류에는 코드를 붙입니다.** 사용자에게 보이는 오류는 `spec/errors/error-catalog.json`의 `PLG-nnnn` 코드를 씁니다. 새 코드를 추가하면 카탈로그와 [사용 설명서 부록](docs/user/ecosystem/09-appendix.md)을 함께 갱신합니다.
- **새 의존성은 신중하게 추가합니다.** 라이선스(MIT/Apache-2.0 호환)와 MSRV를 확인하며 `ci/deny.toml` 기준을 통과해야 합니다.
- **비밀값을 로그나 테스트 fixture에 넣지 않습니다.** 테스트 키도 `secret://` 참조로 씁니다.
- 문서와 사용자 메시지에서 저장소 밖의 파일을 참조하지 않습니다.

## 커밋과 PR

### 커밋 메시지

[Conventional Commits](https://www.conventionalcommits.org/) 형식을 씁니다.

```text
fix(core): deny when the trail write fails before execution

Closes #123
```

| type | 쓰는 곳 |
|---|---|
| `feat` | 새 기능 |
| `fix` | 버그 수정 |
| `docs` | 문서만 변경 |
| `test` | 테스트·벡터만 변경 |
| `refactor`, `perf` | 동작이 같은 코드 변경, 성능 |
| `build`, `ci`, `chore` | 빌드, CI, 기타 |

scope는 `core`, `ir`, `platform`, `iac`, `onto`, `node`, `python`, `docs`, `conformance` 중에서 고릅니다. 호환되지 않는 변경은 type 뒤에 `!`를 붙이고 본문에 `BREAKING CHANGE:`를 씁니다.

### 서명 (DCO)

모든 커밋에 [Developer Certificate of Origin](https://developercertificate.org/) 서명을 붙입니다. 내가 이 코드를 기여할 권리가 있다는 확인입니다.

```sh
git commit -s -m "fix(core): ..."
```

커밋 본문 끝에 `Signed-off-by: 이름 <이메일>` 줄이 붙습니다.

### PR 체크리스트

- [ ] 변경 이유를 설명했다 (관련 이슈 링크)
- [ ] 테스트를 추가하거나 고쳤다
- [ ] 사용자에게 보이는 변경이면 `CHANGELOG.md`의 `Unreleased`에 한 줄 적었다
- [ ] 설정 필드·오류 코드·CLI가 바뀌었으면 문서를 함께 고쳤다
- [ ] CI가 통과한다

## 라이선스

기여한 코드는 저장소와 같은 MIT 또는 Apache-2.0 이중 라이선스로 배포됩니다. 별도로 밝히지 않는 한, Apache-2.0 라이선스의 정의에 따라 기여자가 제출한 모든 기여는 추가 조건 없이 위 이중 라이선스로 제공되는 것으로 봅니다.
