# Fault 검증의 기준 대조와 실행 범위

2026-12-03. 최종 출시 판정이 아닌 구현·검증 작업 기록이다. 기존 45개 catalog의 `executable_verdict:false`를 일괄 변경하지 않는다.

## VT-FLT-38: 오류의 중간 상태와 최종 상태

Annex F 1309행은 명령 timeout/missing에서 `checking` 유지라고 적혀 있다. 반면 이미 채택된 G ADR-018과 A2 DR-OCK-08/DR-LDG-09는 bounded re-run 후 Human Attach 요청과 `failed(check_error)`를 명시한다. 적용 기준은 채택 ADR이다. `flt38_hanging_and_missing_native_checks_never_complete_task`는 실제 600초 sleep 명령을 100ms에서 중단하고, 없는 executable도 실행한다. **각 실행 시에는 checking**, 두 번 모두 error, 재시도 후 failed/check_error, 정상 완료 없음 및 Trail을 검증한다. 실패 결과를 pass로 바꾸지 않는다. F의 최종 상태 문구도 채택 ADR과 일치하도록 갱신했다. 요구조건의 임의 완화가 아닌 이미 채택된 전이의 문서 정합성 수정이다.

## VT-FLT-23: 원격 LedgerStore fixture와 배포 범위

WBS 24행은 defaults 이외 external backend adapters를 명시적으로 제외한다. 3.5.2(391행)는 twelve interfaces와 default local implementations를 대상으로 하고, 9.4(526행)에 external adapters 보류를 명시한다. F 1294행은 stub remote LedgerStore disconnect 후 task.delegate 실패·decision deny·Reader role 응답을 요구한다.

현재 기본 task/decision transaction 경로는 sqlite Store를 직접 사용한다. WBS 범위에 따라 remote adapter 변형은 **OUT_OF_SCOPE**로 기록하며, 외부 조건 대기나 remote 검증 통과로 계산하지 않는다. 기본 local 저장소 장애는 실제 SQLite 파일 경로를 디렉터리로 대체하여 주입했다. `flt23_default_ledger_unavailable_denies_mutation_but_fresh_snapshot_reader_works`는 실제 native hook의 PLG9001 거절, 별도 CLI task.delegate 실패·무변경, 별도 CLI explicit Snapshot Reader 성공, 저장소 복원 후 task.delegate·hook 재시도 성공 및 Trail을 검증하여 통과했다. 이는 remote adapter 검증의 대체 통과 선언이 아니라 WBS에 포함된 default backend 보호 경계의 실행 증거다.

이 과정에서 explicit immutable Snapshot Reader도 local service의 선행 SQLite open 때문에 실패하던 결함을 고쳤다. explicit snapshot의 순수 configuration query만 Store 없이 수행하며, latest와 run_config/attempt 조회는 기존 저장소·freshness 경계를 유지한다. 실행 로그: `WBS-CLOSURE-fault23.log`.

## 새로 확인한 실제 결함과 수정

- HostLost의 세 번째 loss가 retries_exhausted 오류만 반환하여 task를 running에 남기던 경로를 failed/retries_exhausted, attempt lost로 수정했다. Native host 세 번 종료·저장 session ID와 checkpoint 복구 회귀가 검증한다.
- 미해결 write_intent가 있는 HostLost는 재시도하지 않고 reconcile로 격리한다. 새 Codex recovery 경로는 저장 thread를 thread/read로 읽고 Ledger와 비교한 후에만 resume·turn 진입을 허용한다. 완료된 write의 외부 효과를 재실행하거나 가짜 write_result를 만들지 않는다.
- hook의 손상 snapshot과 stale source를 각각 PLG-9002/9003으로 거절한다. 실제 native hook 프로세스와 persistent session binding으로 검사한다.
- proxy worker panic이 alive=true를 남기던 경로는 listener 폐쇄·alive=false·egress_down audit로 변경했다. 추가로 `egress_fault::vt_flt_39_native_proxy_kill_denies_web_and_never_rebinds`가 실제 child PID 종료, web allow→deny, listener 폐쇄, 재시작 부재 및 Trail replay를 검증했다.

## 실행 근거

- `WBS-CLOSURE-fault-session.log`: native session/hook/check/Codex fault 테스트의 최근 실행. 명령 종료 코드와 개별 결과를 함께 확인한다. 실패 로그를 성공 증거로 해석하지 않는다.
- `../artifacts/fault-campaign/VT-FLT-13-kill.json`: 실제 daemon accept 경계 kill → 새 프로세스 R0 → complete audit 이후 claim의 관찰값.
- `fault_campaign.rs`의 26개 numbered scenario와 `support/fault_session_cases.rs`의 native 11개를 root 소유 Workcell/connector/pending delivery 테스트와 합쳐 전체 45행을 대조해야 한다. 수만 일치한다고 전체 I1–I6 또는 최종 플랫폼 검증 완료가 되는 것은 아니다.

## 공통 native 사후 oracle

`tests/support/fault_postconditions.rs`는 실제 external effect ID 중복, DB task 상태와 마지막 state_transition 일치, contiguous verified Trail, active Snapshot 무결성 및 실제 Live 조회, actual Snapshot Config/Live와 저장된 session/task를 사용한 `decision_entry::record`의 unlisted-tool deny, Live tmp/journal 부재 및 전달된 native PID 정리를 확인한다. 각 시나리오의 원래 실제효과·복구 assertions도 유지한다. 정상 보존된 reconcile workcell/checkpoint를 임의 삭제하여 cleanup 성공으로 만들지 않는다.

F29는 동일 손상 snapshot으로 세 번 모두 실제 hook deny를 확인한 뒤 테스트가 보관한 정상 snapshot bytes를 복원하고 일반 사후 oracle을 실행한다. 이는 자동 복구 기능의 증거가 아니라 외부 손상 입력 복구 후 불변식 확인이며, 손상 상태의 failclosed 증거와 구분한다. PID 조회는 공통 platform process_identity로 수행한다. 최근 11 native case 실행이 전부 통과했다.


## 2026-12-03 implementation handoff, execution deferred

All 45 IDs VT-FLT-04..48 have named executable routes in `fault-closure-executions.json`; none is satisfied by the structural catalog. The closure runner requires exact one-test success, unchanged executable hashes, and emitted actual I1–I6 observations. It additionally rejects duplicate effects, missing verified Trail counts, absent pinned Snapshot/Live, missing recorded denial sequence, residual temporary files/journal, and mismatched native test identity. Shared native assertions and campaign-specific injections are source-written. F23 remote adapter remains explicitly OUT_OF_SCOPE under the WBS, not passed; its default SQLite variant has its own actual route. No all-45 pass is claimed: the aggregate campaign and all new source edits await the next authorized verification stage.
