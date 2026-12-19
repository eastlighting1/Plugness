# 변경 기록

이 파일은 사용자에게 보이는 변경 사항을 기록합니다. 형식은 [Keep a Changelog](https://keepachangelog.com/ko/1.1.0/)를, 버전은 [Semantic Versioning](https://semver.org/lang/ko/)을 따릅니다. 1.0 이전(0.x)에는 minor 버전에서도 호환되지 않는 변경이 포함될 수 있으며, 해당 항목은 **Breaking**으로 표시합니다.

적합성 벡터의 변경은 [conformance/core/CHANGELOG.md](conformance/core/CHANGELOG.md)에 별도로 기록합니다.

## [Unreleased]

### Added

- 업무 프리셋 여섯 개를 추가했습니다: `paper-writing`(논문 작성), `market-research`(시장 조사), `bug-fix`(버그 수정), `data-analysis`(데이터 분석), `translation`(번역), `customer-support`(고객 문의). `plugness init --preset NAME`이 업무에 필요한 역할, 권한, 외부 연결, 완료 조건 설정을 YAML이나 Turtle로 만듭니다. 자세한 내용은 [프리셋 안내](docs/ko/presets.md#업무-프리셋)에 있습니다.

### Changed

- `plugness plan`이 실행 전에 막힐 설정을 찾아냅니다. 비밀 저장소가 모르는 `secret://` 참조는 `PLG-4006`(종료 코드 3)으로, Connector의 프로그램이 없으면 `connector_program_missing`(종료 코드 4)으로 끝납니다. `apply`도 같은 이유로 파일을 쓰지 않습니다.
- `plugness hub send`가 라우팅 표를 따릅니다. `operator@<domain>`에서 출발하는 경로가 표에 없으면 `no_route`로 거부하고 메시지를 dead-letter 대기열에 남깁니다.
- `instructions`에 시각이 붙은 날짜, UUID, Plugness 세션 ID가 있으면 `validate`가 `PLG-6030` 오류로 거부합니다.

### Fixed

- Codex가 한 항목을 256조각보다 잘게 나눠 보내면 작업이 `run_host_lost`로 끝나던 문제를 고쳤습니다. 긴 답변이 중간에 끊기지 않습니다. 크기 제한은 그대로입니다.
- Agent가 `plugness_report_done`으로 직접 완료를 보고하면 세션이 `run_driver_failed`로 끝나고 Output Check가 실행되지 않던 문제를 고쳤습니다. 이제 보고는 기록만 하고, Agent가 턴을 마치면 Plugness가 최종 결과를 검사하고 전달합니다. 이 도구의 응답은 `checking`이 아니라 `running`입니다.
- 앞 작업의 산출물을 `inputs`로 넘길 때 키 옆에 버전이나 설명을 덧붙이면 내용이 전달되지 않고 아무 안내도 없던 문제를 고쳤습니다. 이제 설명이 붙어도 키를 찾아 전달하고, 이미 있는 작업의 산출물인데 키가 틀리면 `artifact_not_found`로 거부합니다. `plugness_request_changes`로 추가한 산출물도 다음 턴에 전달합니다.
- 다른 프로세스가 상태 저장소를 닫는 순간에 저장소를 열면, SQLite가 지우는 `-wal`·`-shm` 파일 때문에 열기가 드물게 실패하던 문제를 고쳤습니다.
- Windows에서 호스트와 git 같은 일반 명령을 동시에 시작하면 그 명령이 호스트의 파이프를 물려받아, 호스트가 끝난 뒤에도 종료가 실패(`host_stop_failed`)하던 문제를 고쳤습니다.
- Output Check 명령이 시간 제한을 넘긴 뒤 출력 정리까지 늦어지면 실패 이유가 `command_timeout` 대신 `capture_cleanup_failed`로 기록되던 문제를 고쳤습니다.
- 공유 노트에 아직 아무도 쓰지 않았을 때 Agent가 노트 파일을 읽으면 변조로 판단해 그 뒤의 파일 쓰기까지 막던 문제를 고쳤습니다. 기록이 있는 노트 파일이 사라지면 지금처럼 변조로 처리합니다.
- `multi-agent` 프리셋의 `lead`가 위임 도구를 쓸 권한이 없어 `worker`에게 일을 맡기지 못하던 문제를 고쳤습니다. 위임에 필요한 규칙을 `team-policy`로 추가했습니다.
- Windows에서 `cmd.exe`를 거쳐 `plugness serve`를 실행하면 모든 작업이 `host_start_failed`로 끝나던 문제를 고쳤습니다. `cmd.exe`가 만드는 `=C:` 같은 숨은 환경 변수 때문에 워커가 시작되지 못했습니다. 워커를 시작하지 못한 이유는 이제 Action Trail의 `worker_not_started`에 남습니다.
- 시작하기, YAML·Ontology 안내, 에코시스템 2·3·5·6장, 사례 A·E·F에서 그대로 실행하면 실패하던 명령과 예제를 고쳤습니다.

### Removed

- 개발 단계별 인수 기록(`tracking/`, `docs/history/`), 자동 생성 추적표, 쓰지 않는 CI 템플릿과 이 기록만 검사하던 스크립트를 저장소에서 뺐습니다. 이전 내용은 `v0.1.6` 태그에서 볼 수 있습니다. 제품 동작은 바뀌지 않습니다.

## [0.1.6] - 2026-12-17

### Added

- `plugness run --host claude`로 Claude Code(2.1.186 이상) 작업을 실행할 수 있습니다. 시작 전에 설치된 Claude로 금지된 호출을 시험해 거부 여부를 확인하며, 세션의 모든 도구 호출을 Policy와 Fence로 판정합니다. 자격 증명은 환경 변수로만 전달받고, `apply_patch`와 Connector 도구는 Core가 Claude에 제공합니다. Connector의 `ask` 판정은 `plugness approve`를 기다리며, 실행 중 변경한 모델과 effort는 다음 턴에 반영됩니다. WebFetch는 Plugness가 Egress 규칙에 따라 직접 실행하고, Bash는 아래 컨테이너 환경에서만 허용됩니다. 자세한 사용법과 제한은 [시작하기](docs/user/ecosystem/01-getting-started.md#claude-code에서-실행하기)에 있습니다.
- Claude를 Linux 컨테이너에서 실행해 `fence`와 `egress`를 L3 수준으로 강제할 수 있습니다. `PLUGNESS_CLAUDE_IMAGE`로 Claude Code가 포함된 이미지를 지정하면 L3을 요구하는 Blueprint와 Bash를 사용할 수 있으며, 실행할 때마다 컨테이너 안에서 격리 상태를 측정합니다(`policy`는 두 호스트 모두 L2입니다). 현재 Windows Docker Desktop 환경에서 검증했으며, 사용법은 [시작하기](docs/user/ecosystem/01-getting-started.md#컨테이너로-l3-격리하기)를 참고하세요.
- Codex도 Linux 컨테이너에서 실행해 `fence`와 `egress`를 L3 수준으로 강제할 수 있습니다. 이미지는 `PLUGNESS_CODEX_IMAGE`로 지정합니다. Codex 세션의 파일, 셸, 웹, Connector 도구는 Plugness가 직접 실행하며 호출마다 인자를 검사해 판정합니다.
- `--host`를 생략하면 Class의 모델에 따라 호스트를 자동으로 선택합니다. 위임된 작업과 `serve`의 세션에도 같은 규칙이 적용됩니다.
- `plugness serve`가 대기 작업을 Blueprint에 배정하고 Claude 또는 Codex 세션을 시작합니다. `task submit`(Intent Router), `task delegate`, 동시 실행 수 조절, 사람 검토 대기열, 중단된 세션 재시작, Hub 메시지 전달이 두 호스트에서 모두 동작합니다([6장](docs/user/ecosystem/06-run-many-agents.md)).
- Main Agent가 `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel`, `plugness_control`, `plugness_link`로 하위 Agent를 제어할 수 있습니다. 결과를 기다리는 동안에는 턴을 소모하지 않습니다.
- `ask` 판정을 받은 모든 도구 호출이 그 자리에서 `plugness approve` 또는 `plugness deny`를 기다립니다. `plugness approve --list`로 대기 중인 호출을 조회할 수 있으며, Live Config의 권한 확대 변경도 승인 즉시 반영됩니다.
- `plugness run --resume SESSION`으로 중단된 세션을 이전 대화와 Workcell 상태에서 이어갈 수 있습니다.
- `plugness trail replay SESSION`이 저장된 스냅샷과 입력으로 판정을 다시 계산해 기존 기록과 대조합니다.
- 외부 Backend 어댑터와 `plugness backend test`를 추가했습니다. 모든 인터페이스를 파일로 구현한 예제는 [examples/file-backend](examples/file-backend/README.md)에 있습니다.
- 공유 영역의 `common`·`agents`·`notes`, 결과 캐시, 외부 scanner와 classifier를 세션에 연결했습니다.
- `task.submit`과 `task.delegate`가 `input`·`done`뿐 아니라 `inputs`·`done_criteria` 필드명도 함께 받습니다.

### Changed

- `plugness diff`가 달라진 리소스와 필드를 항목별로 보여 줍니다. `--json` 출력의 `changes[]`에는 `kind`, `name`, `key_path`, `change`, `before`, `after`가 포함됩니다.
- Agent가 실행 중 지시(`control steer`)를 읽기 전에 작업을 마치면 결과를 제출하기 전에 한 턴을 더 진행해 지시를 읽습니다.
- 복사 방식 Workcell이 `.plugness/generated/bin`을 복사하지 않으며, 세션 종료 시 비교용 기준 사본을 상태 DB에서 정리해 프로젝트 상태 파일 크기를 크게 줄였습니다.

### Fixed

- `starter`를 사용하는 프리셋(`readonly` 포함)의 `limits/operator-deny-*` 규칙이 Claude의 Bash 명령과 일치하지 않던 문제(`PLG-6013`)를 수정했습니다. `hosts/claude.yaml`이 Bash, 파일 도구, WebFetch의 입력 추출기를 선언합니다.
- 선택한 호스트에 없는 셸·쓰기 도구의 규칙에도 `plan`이 `PLG-6013`을 보고하던 문제를 수정했습니다. 해당 호출은 Policy 평가 전에 거부되며, 알 수 없는 도구 이름은 계속 경고합니다.
- 복사한 프로젝트에서 `serve`와 IPC 클라이언트가 `PLG-9065`로 시작하지 못하던 문제를 수정했습니다. 복사 과정에서 풀린 `.plugness/live/`의 비공개 권한을 현재 사용자 소유일 때만 다시 설정하며, 종료되지 않은 호스트 프로세스 기록이 남은 복사본은 원본 프로세스 보호를 위해 계속 거부합니다.
- 더 새로운 MCP 버전을 요청하거나 `_meta`를 보내는 클라이언트(최신 Claude Code 포함)가 `plugness mcp`에 연결하지 못하던 문제를 수정했습니다. 서버가 지원하는 버전으로 응답합니다.
- `PLG-9065 startup_recovery_failed` 메시지에 실패한 복구 단계를 함께 표시합니다.
- Connector 도구를 문서의 `<connector>.<tool>` 이름으로 적었을 때 호출되지 않던 문제를 수정했습니다. 비밀 이름의 밑줄(`secret://orders_api`), `argv`의 `python` 같은 실행 파일명, 세션 Egress 프록시가 활성화된 상태에서의 HTTP Connector 호출도 함께 처리합니다.
- `body`를 지정하지 않은 HTTP 쓰기 도구가 본문 없이 요청을 보내던 문제를 수정했습니다. 경로와 쿼리에 쓰이지 않은 입력을 JSON 본문으로 전송합니다.
- Brief가 허용하는 작업 ID(`T-88213`, `shop-412.1`)로 세션이 `setup_failed`가 되던 문제를 수정했습니다.
- Budget이 설정된 Agent의 위임과 Hub 전송이 `budget_unavailable`로 실패하던 문제를 수정했습니다.
- 확장 프로그램의 `run`에 적은 `node` 같은 실행 파일 이름을 찾지 못하거나 Windows에서 실행하지 못하던 문제를 수정했습니다.
- `run`과 `doctor`가 Project의 `default_domain`을 반영하지 않던 문제와 `run`이 동시 작업 수를 1로 제한하던 문제를 수정해 `dispatch.max_concurrent`(기본값 4)를 따르도록 했습니다.
- 240자를 넘는 경로나 64 MiB를 초과하는 프로젝트에서 Workcell 생성이 이유 없이 `setup_failed`로 끝나던 문제를 수정해 `workcell_path_unsupported`와 `workcell_too_large`로 경로와 한도를 안내합니다.
- `plan`이 호스트 선언 파일의 상한과 호스트 오류를 반영하지 않고 실행 가능하다고 답하던 문제를 수정했습니다. 실행할 수 없는 구성이면 사유와 함께 종료 코드 4를 반환하며, `apply`는 파일을 쓰기 전에 중단합니다.
- `path`·`url` 조건이 포함된 프로젝트(예 : `code-worker` 프리셋)에서 `validate`가 `CHK-6013`을 미확인으로 남기고 종료 코드 1로 끝나던 문제를 수정했습니다.
- Codex에서 `Write`·`Edit`의 인자를 제어할 수 없다고 잘못 안내하던 `PLG-7008`을 수정했습니다.
- `workcell.mode: copy` 저장소에 첫 커밋이 없어 `git status`가 모든 파일을 새 파일로 표시하던 문제를 수정했습니다.
- git 2.45.1 미만 버전에서 git worktree Workcell이 이유 없이 `setup_failed`로 끝나던 문제를 수정해 `git_version_unsupported`로 필요 버전을 안내합니다.
- 프로젝트 디렉터리 밖에서 실행했을 때 오류 이유 대신 명령 목록만 출력하던 문제를 수정했습니다.
- npm 패키지에서 Output Check의 `commands`를 쓸 수 없던 문제를 수정해 `PLUGNESS_CHECK_EXECUTABLES`로 실행 파일 잠금 파일을 지정할 수 있게 했습니다.

## [0.1.5] - 2026-12-14

### Added

- 공개 저장소 기본 파일(`CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, 이슈·PR 양식, 기본 CI)을 추가했습니다.
- [Agent Ecosystem 사용 설명서](docs/user/ecosystem/README.md)를 추가했습니다.
- [케이스 스터디](docs/user/case-studies/README.md) 6편을 추가했습니다.

### Changed

- **Breaking(소스 빌드)** : Rust crate 22개를 루트 `Cargo.toml` 하나의 workspace(`crates/`)로 통합했습니다(`Cargo.lock`과 `target/`도 단일화). 기존 하위 `Cargo.toml`을 지정하던 빌드 명령은 루트에서 `-p <crate>` 형식으로 변경되었습니다.
- 검증 증거 원본(`tracking/`의 실행 결과, 로그, 측정 데이터)을 저장소에서 분리해 릴리스 자산으로 배포합니다. 저장소에는 검토 기록, 구조 카탈로그, 버전별 해시([docs/history/verification/0.1.0.md](https://github.com/eastlighting1/Plugness/blob/v0.1.6/docs/history/verification/0.1.0.md))만 유지합니다.
- 스키마와 계약 JSON을 `spec/`으로, 적합성 벡터와 시나리오를 `conformance/`로, 바인딩은 `bindings/`로, 호스트 선언과 호환성 표는 `hosts/`로 정리했습니다. 이동 표는 [저장소 구조 기록](docs/development/repository-layout.md)에 있습니다.

## [0.1.0] - 미출시

첫 공개 대상 버전이며, 패키지로 게시되지 않았습니다.

### Added

- **선언형 설정** : YAML 프런트엔드(`plugness-iac`)와 Ontology 프런트엔드(`plugness-onto`)가 동일한 IR로 변환됩니다(`validate`, `plan`, `apply`, `doctor`, `explain`).
- **Agent 정의와 경계** : Project, Domain, Blueprint, Brief, Class, Workcell, Tool Port, Handle과 Fence, Action Policy, Input·Output Shield, Credential Broker, `Project.limits`를 지원합니다.
- **외부 연결** : Web Gate, Egress Proxy, Private Connector(`sql`, `http`, `command`, `file`, `mcp`), Knowledge Index, Result Cache, Extension(`rule`, `connector`, `check`, `scanner`, `classifier`, `backend`)을 지원합니다.
- **위임과 수용** : Dispatch Table, Task Ledger, Output Check, 수용·수정 요청, Artifact Store, Working Context 재주입, Session Volume, Shared Workspace를 지원합니다.
- **운영** : `serve` 데몬, Intent Router, Work Dispatcher, Agent Scaler, Agent Link, Agent Hub, Budget Guard, Agent Watch(OTLP), 교체 가능한 Backend를 지원합니다.
- **실행 중 개입** : Live Config(변경 등급, 반영 시점 P1–P4), Agent Control(`stop`, `pause`, `resume`, `steer`, `change-class`), Human Attach를 지원합니다.
- **감사** : 해시 체인 Action Trail(`trail verify`, `query`, `replay`), Run Fingerprint, 실행 시점 설정 조회(Reader)를 지원합니다.
- **호스트** : Claude Code와 Codex를 지원하며, 호스트별 실측 수준은 `plugness doctor`로 확인합니다.
- **바인딩** : Node.js(`plugness`, Node 20+)와 Python(`plugness`, Python 3.11+) 바인딩을 제공합니다.

### Known issues

- `plugness explain`이 `PLG-9008`, `PLG-9009` 등 일부 코드에 `unknown_code`를 반환합니다.
- Extension의 `code_sha256`이 일치하지 않으면 `validate`가 진단 메시지 없이 실패합니다.
- Command Connector는 `idempotency`와 `status`를 선언할 수 없어 쓰기 도구에 `PLG-6014` 경고가 항상 남습니다.
- kind 폴더 밖에 두고 `include`하지 않은 파일은 경고 없이 무시됩니다.

[Unreleased] : https://github.com/eastlighting1/Plugness/compare/v0.1.6...HEAD
[0.1.6] : https://github.com/eastlighting1/Plugness/compare/v0.1.5...v0.1.6
[0.1.5] : https://github.com/eastlighting1/Plugness/releases/tag/v0.1.5
[0.1.0] : https://github.com/eastlighting1/Plugness/tree/v0.1.0
