# 변경 기록

이 파일은 사용자에게 보이는 변경을 기록합니다. 형식은 [Keep a Changelog](https://keepachangelog.com/ko/1.1.0/)를, 버전은 [Semantic Versioning](https://semver.org/lang/ko/)을 따릅니다. 1.0 전(0.x)에는 minor 버전에서도 호환되지 않는 변경이 있을 수 있으며, 그런 변경은 **Breaking**으로 표시합니다.

적합성 벡터의 변경은 [conformance/core/CHANGELOG.md](conformance/core/CHANGELOG.md)에 따로 기록합니다.

## [Unreleased]

## [0.1.6] - 2026-12-17

### Added

- `plugness run --host claude`로 Claude Code(2.1.186 이상) 작업을 실행한다. 시작 전에 설치된 Claude로 금지된 호출을 시도해 거부되는지 확인하고, 세션의 모든 도구 호출을 Policy와 Fence로 판정한다. 자격 증명은 환경 변수로만 받는다. `apply_patch`와 Connector 도구는 Core가 Claude에 제공하며, Connector의 `ask` 판정은 `plugness approve`를 기다린다. 실행 중 모델과 effort 변경은 다음 턴에 적용된다. WebFetch는 Plugness가 Egress 규칙에 따라 실행한다. Bash는 아래의 컨테이너에서만 쓸 수 있다. 사용법과 제한은 [시작하기](docs/user/ecosystem/01-getting-started.md#claude-code에서-실행하기)에 있다.
- Claude를 Linux 컨테이너에서 실행해 `fence`와 `egress`를 L3로 강제한다. `PLUGNESS_CLAUDE_IMAGE`로 Claude Code가 든 이미지를 지정하면 L3을 요구하는 Blueprint와 Bash를 쓸 수 있다. 실행할 때마다 컨테이너 안에서 격리를 측정한다. `policy`는 두 호스트 모두 L2다. Windows의 Docker Desktop에서만 시험했다. 사용법은 [시작하기](docs/user/ecosystem/01-getting-started.md#컨테이너로-l3-격리하기)에 있다.
- Codex도 Linux 컨테이너에서 실행해 `fence`와 `egress`를 L3로 강제한다. 이미지는 `PLUGNESS_CODEX_IMAGE`로 지정한다. Codex 세션의 파일·셸·웹·Connector 도구는 Plugness가 직접 실행하며 호출마다 인자를 보고 판정한다.
- `--host`를 생략하면 Class의 모델로 호스트를 고른다. 위임된 작업과 `serve`의 세션도 같은 규칙을 쓴다.
- `plugness serve`가 대기 작업을 Blueprint에 배정하고 Claude나 Codex 세션을 시작한다. `task submit`(Intent Router), `task delegate`, 동시 실행 수 조절, 사람 검토 대기열, 멈추거나 중단된 세션의 재시작, Hub 메시지 전달이 두 호스트에서 동작한다. [6장](docs/user/ecosystem/06-run-many-agents.md)
- Main Agent가 `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, `plugness_control`, `plugness_link`로 하위 Agent를 쓴다. 기다리는 동안에는 turn을 쓰지 않는다.
- `ask` 판정을 받은 모든 도구 호출이 그 자리에서 `plugness approve`나 `plugness deny`를 기다린다. `plugness approve --list`가 대기 중인 호출을 보여 준다. Live Config의 확대 변경도 승인하면 바로 적용된다.
- `plugness run --resume SESSION`으로 중단된 세션을 이전 대화와 Workcell에서 이어 간다.
- `plugness trail replay SESSION`이 저장된 스냅샷과 입력으로 판정을 다시 계산해 기록과 비교한다.
- 외부 Backend 어댑터와 `plugness backend test`. 모든 인터페이스를 파일로 구현한 예제가 `examples/file-backend`에 있다.
- 공유 영역의 `common`·`agents`·`notes`, 결과 캐시, 외부 scanner와 classifier를 세션에 연결했다.
- `task.submit`과 `task.delegate`가 `input`·`done`과 함께 `inputs`·`done_criteria`라는 이름도 받는다.

### Changed

- `plugness diff`가 달라진 리소스와 필드를 하나씩 보여 준다. `--json`의 `changes[]`는 `kind`, `name`, `key_path`, `change`, `before`, `after`를 갖는다.
- Agent가 실행 중 지시(`control steer`)를 읽기 전에 일을 끝내면 결과를 내기 전에 한 turn을 더 돌아 지시를 읽는다.
- 복사 방식 Workcell이 `.plugness/generated/bin`을 복사하지 않고, 세션이 끝나면 비교용 기준 사본을 상태 DB에서 지운다. 프로젝트의 상태 파일이 크게 줄었다.

### Fixed

- `starter`를 쓰는 프리셋(`readonly` 포함)의 `limits/operator-deny-*` 규칙이 Claude의 Bash 명령과 일치하지 않던 문제(`PLG-6013`). `hosts/claude.yaml`이 Bash, 파일 도구, WebFetch의 입력 추출기를 선언한다.
- 선택한 호스트에 없는 셸·쓰기 도구의 규칙에도 `plan`이 `PLG-6013`을 보고하던 문제. 이런 호출은 Policy 전에 거부된다. 알 수 없는 도구 이름은 계속 경고한다.
- 복사한 프로젝트에서 `serve`와 IPC 클라이언트가 `PLG-9065`로 시작하지 못하던 문제. 복사하면서 풀린 `.plugness/live/`의 비공개 권한을 현재 사용자 소유일 때만 다시 설정한다. 종료되지 않은 호스트 프로세스 기록이 있는 복사본은 원본의 프로세스를 건드리지 않도록 계속 거부한다.
- 더 새로운 MCP 버전을 요청하거나 `_meta`를 보내는 클라이언트(현재 Claude Code 포함)가 `plugness mcp`에 연결하지 못하던 문제. 서버가 지원하는 버전으로 답한다.
- `PLG-9065 startup_recovery_failed` 메시지에 실패한 복구 단계를 함께 표시한다.
- Connector 도구를 문서의 `<connector>.<tool>` 이름으로 적으면 호출할 수 없던 문제. 비밀 이름의 밑줄(`secret://orders_api`), `argv`의 `python` 같은 이름, 세션 Egress 프록시가 떠 있을 때의 HTTP Connector 호출도 처리한다.
- `body`를 적지 않은 HTTP 쓰기 도구가 입력 없이 요청을 보내던 문제. 경로와 쿼리에 쓰지 않은 입력을 JSON 본문으로 보낸다.
- Brief가 허용하는 작업 ID(`T-88213`, `shop-412.1`)로 세션이 `setup_failed`가 되던 문제.
- Budget이 있는 Agent의 위임과 Hub 전송이 `budget_unavailable`로 실패하던 문제.
- 확장 프로그램의 `run`에 적은 `node` 같은 이름을 찾지 못하거나 Windows에서 실행하지 못하던 문제.
- `run`과 `doctor`가 Project의 `default_domain`을 쓰지 않던 문제와 `run`이 동시 작업 수를 1로 제한하던 문제. `dispatch.max_concurrent`(기본값 4)를 따른다.
- 240자보다 긴 경로나 64 MiB를 넘는 프로젝트 때문에 Workcell을 만들지 못할 때 이유 없이 `setup_failed`로 끝나던 문제. `workcell_path_unsupported`와 `workcell_too_large`로 경로와 한도를 알려 준다.
- `plan`이 호스트 선언 파일의 상한과 호스트 오류를 반영하지 않고 실행할 수 있다고 답하던 문제. 실행할 수 없는 구성이면 이유와 종료 코드 4로 답하고, `apply`는 파일을 쓰기 전에 멈춘다.
- `path`·`url` 조건이 있는 프로젝트(예: `code-worker` 프리셋)에서 `validate`가 `CHK-6013`을 미확인으로 남기고 종료 코드 1로 끝나던 문제.
- Codex에서 `Write`·`Edit`의 인자를 제어할 수 없다고 잘못 안내하던 `PLG-7008`.
- `workcell.mode: copy`의 저장소에 첫 커밋이 없어 `git status`가 모든 파일을 새 파일로 보여 주던 문제.
- git 2.45.1보다 낮은 버전에서 git worktree Workcell이 이유 없이 `setup_failed`로 끝나던 문제. `git_version_unsupported`로 필요한 버전을 알려 준다.
- 실행 위치가 프로젝트 밖일 때 명령 목록만 출력하던 문제. 오류 이유를 먼저 보여 준다.
- npm 패키지에서 Output Check의 `commands`를 쓸 수 없던 문제. `PLUGNESS_CHECK_EXECUTABLES`로 실행 파일 잠금 파일을 지정한다.

## [0.1.5] - 2026-12-14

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

[Unreleased]: https://github.com/eastlighting1/Plugness/compare/v0.1.6...HEAD
[0.1.6]: https://github.com/eastlighting1/Plugness/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/eastlighting1/Plugness/releases/tag/v0.1.5
[0.1.0]: https://github.com/OWNER/plugness/releases/tag/v0.1.0
