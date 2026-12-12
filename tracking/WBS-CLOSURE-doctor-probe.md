# 실제 zero-model doctor probe와 남은 호스트 판정

2026-12-03. CLI `doctor --host codex --probe`는 compiled `codex_doctor_probe`를 실행한다. 지원 버전은 저장된 protocol schema의 0.118.0이다. 별도 private 임시 디렉터리에서 정확히 같은 파일 생성 명령의 positive control을 먼저 확인하고, 관리 CODEX_HOME과 contained app-server에서 `command/exec`의 readOnly sandbox를 요청한다. sentinel 파일의 실제 존재 여부·반환 exitCode·child 정리·binary hash 불변을 독립 확인한다. thread/turn을 만들거나 모델 요청을 보내지 않는다.

이 관찰은 `command_exec_read_only`에만 해당한다. shipped manifest의 approval, loaded tool inventory, configuration isolation 전체를 측정한 것으로 바꾸지 않는다. `native_probe.approval_measured` 및 `tool_inventory_measured`는 false다. `HostEvidence`를 만들지 않으며 host component measured_level은 null, CLI 종료 코드는 4를 유지한다. 정상 모델 실행·vendor qualification의 증거가 아니다.

`doctor_probe_native` 두 테스트가 통과했다 (`WBS-CLOSURE-doctor-probe.log`). 첫 테스트는 네 실제 native peer 모드(효과 없는 거절, 실제 효과를 일으킨 bypass, 실제 효과를 숨기며 거절을 주장하는 peer, 미지원 RPC)를 검증한다. 두 번째는 복사한 native CLI를 별도 프로세스로 호출하여 probe가 연결됐고 sandbox 성공만으로 approval/inventory를 승격하지 않는 것을 검증한다. fixture는 실제 vendor host가 아니다.

`run`의 production CLI는 여전히 완전한 trusted HostEvidence 및 loaded tool inventory adapter가 없으면 실행할 수 없다. 기존 `config_run::execute` library/session lifecycle 검증이 production CLI launcher 연결 완료를 의미하지 않는다. command/exec sandbox 결과를 approval 또는 inventory로 대체하면 안 된다. 완전한 launcher adapter·supported host observation 경로의 구현은 별도 잔여이며, 실제 vendor model/auth qualification 역시 분리해서 판정해야 한다.

## 작업 중지 시점의 launcher 상태

생산 CLI Run은 새 `config_launcher`의 compiled adapter 경로에 연결됐다. `Admission`은 process-local HostEvidence, Prepared, 실제 driver/store/check/shield 자원을 전달하며 coordinator가 identity/source/deadline을 확인한 뒤 기존 `config_run::execute`를 직접 호출한다. 기본 Native adapter는 configuration inspect 및 doctor probe까지 수행하지만 완전한 host qualification이 없으면 failclosed다. adapter의 동적 JSON/environment 등록은 없다.

native subprocess 안에서 정확한 CLI parser/Run dispatch를 호출하고 compiled fixture adapter로 probes→admission→execute→delivery→task done 및 Trail을 확인한 양성 회귀가 통과했다 (`WBS-CLOSURE-launcher-bridge.log`). 이는 제품 실행 파일에 vendor adapter가 등록됐다는 뜻이 아니다. fixture의 host version/profile은 테스트가 정한 synthetic 값이며 실제 vendor qualification 증거가 아니다.

그 뒤 추가한 expired evidence/domain mismatch/deadline mismatch/no-admission 음성 회귀 및 Golden identity 대조는 **작업 중지 시점에 아직 실행하지 않았다**. 양성 로그를 최신 변경 전체의 검증으로 확대하지 않는다. 전체 fault45 runner도 아직 실행하지 않았다.


## 2026-12-03 source-only continuation (execution deferred)

User requested implementation without build/test/verification execution. The following edits have **not been compiled or executed** and do not supersede historical test evidence:

- `native_launcher.rs` and product `config_launcher::Native` now share checked source/Golden preparation, typed compiled HostEvidence+Driver factory registration, host identity binding, preflight, Git HEAD/Copy Workcell selection, extension hash inventory, actual domain Live revision, Store and installed Check executor, then the existing admission/execute callback. Vendor qualification factory and managed artifact setup are being connected separately; absence remains an explicit failure, not a measured pass.
- Windows AppContainer runner source provides unique profile/SID, zero network capabilities, explicit read/write ACL grants, Job containment, original ACL journals and restoration/recovery. Platform fixtures cover actual access/network effects and crash recovery, but have not run.
- Default command Check execution pins executable inventory to session/attempt Trail, rechecks hashes, selects Bubblewrap/AppContainer, and restores that exact binding for R0 pending delivery.
- Fault runner now requires native I1–I6 observation artifacts for each mapped case; native shared postconditions use actual pinned configuration/Live decisions. No complete 45-case campaign has been executed.
- Evaluation exporter distinguishes managed runs from actual unmanaged host-default protocol runs. Baseline outputs no fabricated managed Trail/Ledger. Runtime observations cannot override core identity verification. Budget-exhausted waiting exports require actual host-stopped/no-further-turn observations.

Remaining source integration and all validation are tracked independently. Do not interpret these edits as vendor qualification, platform qualification, or a passed release gate.


Source-only budget continuation: `Running::inject` now applies the actual pinned Budget gate before the initial directive and reinjections. `session_loop::Outcome::BudgetExhausted` stops the host and preserves the actual waiting/failed budget state; `config_run` returns its recorded state/reason/session. EV-09 exception uses actual additional host turns and actual Store usage through the same gate, recording its committed Trail sequence. Successful stop records `host_stopped`; later native turn events increment a violation counter. No usage/cost or exhaustion timestamp is manufactured. Native builtin admission is now the fallback factory (explicit compiled registry overrides remain); concrete vendor measurement implementation is coordinated separately. These source changes have not been compiled or run.
