# 내부 WBS 잔여 종결 작업

시작: 2026-12-03. 사용자 조건: 외부 조건이 필요한 잔여를 제외한 모든 작업을 해결하며 내부 미완료가 있으면 완료 선언하지 않는다.

기준은 `WBS-AUDIT.md`, 137개 항목의 `WBS-AUDIT-inventory.json`과 원 WBS/명세다. 아래는 실행 중인 작업 기록이며 완료 보고서가 아니다. `진행`은 통과 또는 완료가 아니다. 원 감사와 M7 동결 산출물을 보존한다.

## 현재 작업 지시: 구현만, 검증 보류

2026-12-03 후속 사용자 지시: **“나머지 다 끝내. 검증은 다음으로 미루고 구현에만.”**
이 지시 이후에는 빌드·테스트·평가·실호스트 실행을 하지 않는다. 아래 과거 로그의 통과 결과는
이후 바뀐 소스의 검증 결과로 승격하지 않는다. 최종 수락, 전체 추적 판정, clean build와 출시 gate는
다음 검증 작업이며, 이번 구현 상태는 [소스 작성 인계](WBS-SOURCE-ONLY-IMPLEMENTATION.md)에 별도로 기록한다.

| 묶음 | 관련 WBS | 실제 종료 조건 | 상태 |
|---|---|---|---|
| Ontology vocabulary/structural shapes | 5.1,5.2 | 명세의 데이터 산출물 내장·실제 적용·annotation/version·덮어쓰기 방지 회귀 | 진행 |
| Ontology authoring FEP | 5.10 | schema/fmt/migrate/packs.eject 실제 protocol·core 호출 및 성공/실패 회귀 | 진행 |
| Reader | 3.6.6.2,7.4.3 | pure query/candidate cache/freshness/경고 보존·복원/실제 file-read 계측 및 회귀 | 진행 |
| Fault/recovery | 3.7.4,7.4.1 | 45개 scenario의 실제 주입·재시작·I1~I6 사후 조건 검사 | 진행 |
| Surface conformance | 7.1.3,3.9.6 | 공유 normalizer·실제 surface runner·전체 vector 결과와 차이 검사 | 진행 |
| Parity/compatibility | 6.2,6.4 | 전체 시나리오·matrix 행·ET smoke·플랫폼 결과 연결 | 진행 |
| 영역별 composite/trace | 7.2,7.6 및 39 components | 기존 assertion을 정확히 연결하고 빠진 local 절차·oracle을 구현·실행; 범위별 종료 판정 | 대기 |
| 평가 adapter/실험 준비 | 7.5 | 실제 host adapter·trusted fixture checker·예산/identity 검증; 비용 필요한 실제 모델 실행만 외부 조건 | 진행 |
| 기준 충돌/계획/문서 | 1,2,8,9.4 | 내부적으로 해결 가능한 정합성 정리, 문서·예제·일정/역할/위험·보류 목록 대조 | 대기 |
| 최종 빌드·감사·재대조 | 9.1~9.3 | 고정 최종 소스 Windows/Linux 검증, 배포/증거 일치, 137항목 재감사에서 내부 잔여 0 | 대기 |

외부 조건은 실호스트 인증/계정, 지정 reference 장비, 독립 artifact/hosted 실행, 실제 시간 경과가 필요한 nightly, 실제 모델 선택·예산 및 명시적인 owner 결정으로 제한한다. 그 조건을 준비하는 도구·fixture·adapter·job의 미구현까지 외부 대기로 옮기지 않는다. 명세상 선택 대안은 적용 조건을 근거로 판단하며 실패한 실제 테스트를 면제하지 않는다.

## 새로 확보한 실행 근거

- `WBS-CLOSURE-normalizers.log`: 공유 Rust `plugness-conformance` normalizer와 실제 Node/Python binding API를 연결했다. 독립 기대값 50개 문서가 Rust 직접 호출, Node binding, Python async/sync binding, CLI, daemon RPC에서 일치했다. 입력으로 주어진 random 값 보존, 정확한 날짜/경로 규칙, 잘못된 normalizer/JSON pointer 거절을 포함한다. 이는 VT-CNF-02의 정규화 범위이며 전체 연산 vector 완료를 뜻하지 않는다. 원본 입력·출력은 `closure-normalizers-rD0TWE/`에 보존한다.

- Pending delivery: `session_delivery/pending.rs` stores immutable private captured bytes and durable ledger-bound request metadata before `ReportDone`; checks session/attempt/snapshot/blob identity, preserves planned artifact versions on partial publication, and does not re-run completed manual-acceptance checks. `session_e2e::pending_delivery_survives_native_kill_and_partial_publication` passed three actual kill points (`FP-OCK-RUNNING`, first/second `FP-ART-WRITE`) on Windows; fresh Store recovery reached done with exact bytes, one version per artifact and valid Trail. Manual-acceptance recovery twice also passed. Full R0/fault campaign remains in progress; these cases alone do not close 7.4.1.
- Ontology worker has passed full workspace and five actual FEP authoring tests; expanded parity source corpus/matrix is still running. Reader worker reports 50 pinned vectors on actual five surfaces plus Python sync/async, with admitted-session vectors still being integrated. These are progress observations, not final frozen-candidate evidence.

## 2026-12-03 후속 구현·검증

- Workcell 생성: private Ledger allocation journal을 생성/준비 시 기록한다. 죽은 owner의 pre-host allocation만 같은 mode/base/path에서 진단 diff 보존 후 회수한다. 살아 있는 owner, 다른 mode/base, 이미 시작된 attempt는 임의 삭제하지 않는다. `workcell_recovery::vt_flt_05_native_kill_allocation_reclaims_same_task_directory`는 copy와 실제 Git worktree에서 FP-WCL-CREATED kill → R0 → 새 lease 재시도를 통과했다. Git 목록은 원본 + task 하나다.
- Workcell 정리: host 종료·diff 검증 뒤 삭제 intent와 파일 digest 목록을 저장한다. R0가 terminal Ledger·immutable session·saved diff·남은 tree를 확인한 후 재개한다. `workcell_recovery::vt_flt_12_native_kill_cleanup_resumes_once_and_preserves_changed_files`는 copy/Git 각각 FP-WCL-CLEANUP-MID kill, 추가 파일 거절, 일부 삭제 후 재개를 통과했다. 총 여섯 변형이며 artifact version 하나와 유효 Trail을 검사했다.
- 실제 proxy process: session network가 core 자식 프로세스의 listener를 사용한다. private pipes로 parent의 authenticated Live 및 durable audit를 요청한다. child 죽음/owner pipe EOF는 fail closed이며 자동 rebind하지 않는다. PID + creation identity를 관측해 stage 3 `egress_down`을 적용하고 그 관측을 historical replay에 기록한다. `egress_fault::vt_flt_39_native_proxy_kill_denies_web_and_never_rebinds` 통과: 실제 인증 HTTP 200 → native child kill → 1초 이내 종료 관측/Trail, web allow→deny, 같은 주소 접속 실패, upstream 우회 없음, 두 판정 full replay 일치.
- `null_check_waits_for_acceptance_and_failed_checks_repair_then_fail`: canonical-invalid output 후 같은 attempt의 valid 제출이 성공하며 pending reservation이 오염되지 않는 회귀 통과. 정상 failed/cancelled cleanup도 통과.
- Fault 담당 검증: `WBS-CLOSURE-fault-session.log`, `WBS-CLOSURE-codex-recovery.log`와 `WBS-CLOSURE-fault-decisions.md`에 구체 범위를 기록한다. 숫자 합산만으로 전체 I1–I6 완료를 선언하지 않는다.
- Conformance 후속: Live70, snapshot-id60, decision combine36 실제 5개 surface 통과. diag 기존200 통과 후 catalog 생성기가 runtime21개를 누락한 결함을 발견해 221개로 확장 중이다. decision/hook 전체, Reader aggregate, 최종 10-set 행렬은 여전히 진행 중이다.
- Compatibility runner의 conformance corpus 경로를 `Implement/Test/conformance`로 수정하고 parity runtime executable을 artifact/plan/runner에 연결했다. compiled test의 원 checkout 경로 의존 때문에 source별 portable smoke 준비가 아직 필요하다.

위 근거는 작업 중 source의 로컬 회귀다. 최종 Windows/Linux clean candidate 검증, 137 WBS 항목과 1968 case 증거 추적, 실제 host adapter/CLI launcher 연결, 문서 전체 정합성과 내부 잔여 0 판정은 아직 완료하지 않았다.

## 후속 회귀와 실행 경로 연결

- YAML 병합 전용 contribution 변환을 분리했다. 상속된 collection과 다른 타입이면 병합 PLG-5001을 내고, 상속이 없는 잘못된 타입은 최종 schema PLG-3106으로 거절한다. scalar append는 PLG-5002 하나로 진단한다. 실제 compile 3조건 회귀 통과. 일반 contribution validator 계약은 유지한다.
- 검사 도중 산출물 바이트 변경을 게시 전에 거절한다. `changed_check_artifact_is_not_published_and_requires_restoration` 통과: checking 유지, 게시 없음, 변경 상태 복구 거절, 원래 바이트 복원 후 done 및 한 버전 게시.
- Workcell05(copy/Git), Workcell12(copy/Git 각각 정상·추가파일·부분삭제), proxy39에 공통 I1–I6 사후 검사 연결 후 모두 통과. 외부 효과가 없는 이 사례의 effect ID 목록은 빈 배열이며, 실제 효과를 발생시키는 다른 사례의 중복 방지 증명으로 확대 해석하지 않는다. 공통 I5는 실제 snapshot/Live/session에 대한 미등록 tool 거절이다. proxy39의 실제 web deny/replay는 별도 시나리오 assertion으로 검사한다.
- diag221 실제 5개 surface, Reader60 aggregate 완료 근거는 `WBS-CONFORMANCE-CLOSURE.md` 참조. hook24는 corpus 작성 단계이며 first-call headless attachment 등 실행 결함을 수정 중이다. corpus 수만으로 완료를 판정하지 않는다.
- Compatibility는 각 행의 검증된 source archive를 안전하게 별도 추출하고 native fixture/harness를 그 경로에서 다시 빌드하도록 연결했다. hook용 test-feature core, session 및 frontend fault test executable을 production bundle과 별도로 전달한다. 부분 parity 통과는 후속 conformance/smoke 실행을 막지 않지만 최종 상태를 pending_conditions로 유지한다. source 추출 3개 및 runner 계약 5개 테스트 통과; 실제 전체 행 실행은 남아 있다.
- Windows production wrapper는 child process의 exit code를 별도 캡처한다. doctor exit5와 production feature 확인을 분리하며 caller LASTEXITCODE를 덮어쓰지 않는다. 기존 production 승인/test-feature 거절/없는 파일 거절 3개 회귀 통과. 최종 신규 candidate 검사와는 구별한다.
- 과거 dist Linux/Windows target의 재생성 가능한 `.rlib/.rmeta/.d/.o/.obj` cache만 정리했다. 동결 배포 실행 파일·테스트 실행 파일·원본 archive·검증 결과는 보존했다.
