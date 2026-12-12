# 변경 기록

이 파일은 사용자에게 보이는 변경을 기록합니다. 형식은 [Keep a Changelog](https://keepachangelog.com/ko/1.1.0/)를, 버전은 [Semantic Versioning](https://semver.org/lang/ko/)을 따릅니다. 1.0 전(0.x)에는 minor 버전에서도 호환되지 않는 변경이 있을 수 있으며, 그런 변경은 **Breaking**으로 표시합니다.

적합성 벡터의 변경은 [conformance/core/CHANGELOG.md](conformance/core/CHANGELOG.md)에 따로 기록합니다.

## [Unreleased]

### Added

- 공개 저장소 기본 파일: `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, 이슈·PR 양식, 기본 CI
- [Agent Ecosystem 사용 설명서](docs/user/ecosystem/README.md)
- [케이스 스터디](docs/user/case-studies/README.md) 6편

### Changed

- **Breaking(소스 빌드)**: Rust crate 22개를 루트 `Cargo.toml` 하나의 workspace(`crates/`)로 합쳤다. `Cargo.lock`과 `target/`도 하나다. 이전의 `plugness/Cargo.toml`, `plugness-iac/Cargo.toml`, `plugness-onto/Cargo.toml`, `test-hosts/Cargo.toml`을 쓰던 빌드 명령은 루트에서 `-p <crate>`로 바꾼다. 의존성 버전은 바뀌지 않았다.
- 검증 증거 원본(`tracking/`의 실행 결과, 로그, 측정 데이터)을 저장소에서 빼고 릴리스 자산으로 낸다. 저장소에는 검토 기록과 구조 카탈로그, 버전별 해시([docs/history/verification/](docs/history/verification/0.1.0.md))만 남는다.
- 스키마와 계약 JSON을 `spec/`으로, 적합성 벡터와 시나리오를 `conformance/`로 옮겼다. 바인딩은 `bindings/`, 호스트 선언과 호환성 표는 `hosts/`에 있다. 이동표는 [저장소 구조 기록](docs/development/repository-layout.md)에 있다.

## [0.1.0] - 미출시

첫 공개 대상 버전. 아직 패키지로 게시하지 않았습니다.

### Added

- **선언형 설정.** YAML frontend(`plugness-iac`)와 Ontology frontend(`plugness-onto`)가 같은 IR로 변환된다. `validate`, `plan`, `apply`, `doctor`, `explain`.
- **Agent 정의와 경계.** Project, Domain, Blueprint, Brief, Class, Workcell, Tool Port, Handle. Fence, Action Policy, Input·Output Shield, Credential Broker, `Project.limits`.
- **외부 연결.** Web Gate, Egress Proxy, Private Connector(sql, http, command, file, mcp), Knowledge Index, Result Cache, Extension(rule, connector, check, scanner, classifier, backend).
- **위임과 수용.** Dispatch Table, Task Ledger, Output Check, 수용·수정 요청, Artifact Store, Working Context 재주입, Session Volume, Shared Workspace.
- **운영.** `serve` 데몬, Intent Router, Work Dispatcher, Agent Scaler, Agent Link, Agent Hub, Budget Guard, Agent Watch(OTLP), 교체 가능한 Backend.
- **실행 중 개입.** Live Config(변경 등급, 반영 시점 P1–P4), Agent Control(stop, pause, resume, steer, change-class), Human Attach.
- **감사.** 해시 체인 Action Trail(`trail verify`, `query`, `replay`), Run Fingerprint, 실행 시점 설정 조회(Reader).
- **호스트.** Claude Code, Codex. 호스트별 측정 수준은 `plugness doctor`로 확인한다.
- **바인딩.** Node(`plugness`, Node 20+), Python(`plugness`, Python 3.11+).

### Known issues

- `plugness explain`이 PLG-9008, PLG-9009 등 일부 코드에 `unknown_code`를 돌려준다.
- Extension의 `code_sha256`이 맞지 않으면 `validate`가 진단 없이 실패한다.
- Command Connector는 `idempotency`·`status`를 선언할 수 없어 쓰기 도구에 PLG-6014 경고가 항상 남는다.
- kind 폴더 밖에 두고 `include`하지 않은 파일은 경고 없이 무시된다.

[Unreleased]: https://github.com/OWNER/plugness/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/OWNER/plugness/releases/tag/v0.1.0
