# WBS 3 항목별 재감사

검토 기준: 현재 `WBS.md`의 outline, 4.3 dictionary, 5.1–5.6 component dictionary. WBS 3의 leaf는 **63개**이며 3.10은 없다. 아래는 구현 존재와 남은 완료 조건을 분리한 감사이며 새 테스트 실행 결과가 아니다. 코드의 분기·저장·호출 경로, 명명된 테스트, M0–M7 로그/ledger를 대조했다. 모든 요구사항을 새로 독립 증명한 전수 코드 리뷰라는 뜻은 아니다.

경로 약어: `C`=`plugness/crates/plugness-core`, `I`=`plugness/crates/plugness-ir`, `T`=`plugness/crates/plugness-types`, `P`=`plugness/crates/plugness-platform`. 모두 Implement 기준이다. `V`=구현 및 제한된 검증 근거 있음, WBS 인수 조건의 전수 판정은 남음; `E`=실호스트/권한/환경 조건 추가 필요; `D`=명세 충돌 또는 과거 증거 보존 공백; `P`=관측 성능 목표 미달. `V`는 미구현이나 완료를 뜻하지 않는다.

WBS 5의 공통 인수 조건은 (a) DR 전수 검증, (b) ET 통과, (c) 추적된 개별 case 통과, (d) Y/O 양쪽 구성 실행, (e) 의존 gate 통과 또는 CR이다. 아래 39개 component/service의 `공통 ET 종결`은 이 다섯 조건을 해당 ET/DR별로 닫는 작업이다. 단순 unit test 수나 7개 preset 성공으로 대체할 수 없다. M7의 1,630건은 전체 제품의 필수 검증 연결 미해결 수이며 1,630개 코드 결함이나 본 표만의 건수가 아니다.

## 기반·IR·영속성: 9개

| WBS | 범위와 확인한 구현/검증 근거 | 판정·남은 일 |
|---|---|---|
| 3.1 | Workspace 순수/I/O crate 분리, `T/src`, `P/src`; Windows/Linux 실제 검증 로그와 foundation/M0 검사 | V/E. 최종 동일 후보의 양 플랫폼 hash vector 동등성과 Windows symlink 권한 사례까지 닫아야 함. 단순 compile 성공은 전체 portability 판정 아님. |
| 3.2.1 | `I/src/schema/{engine,resources,export}.rs`, `validation.rs`, `limits.rs`; 15 schema drift 검사와 SCH 테스트 | V. Annex B 406개 요구 행의 accept/default/reject 및 한계값을 실제 assertion과 일대일 연결하고 SCH 전수 결과 종결. |
| 3.2.2 | `I/src/canonical.rs`, `snapshot.rs`, `origin.rs`; `C/src/snapshot_{store,publication}.rs`, 원자 게시/오염 거절 테스트 | V/E. 최종 양 플랫폼 동일 vector 비교와 모든 crash/partial publication 사례 결과를 연결. |
| 3.2.3 | `I/src/semantic.rs`, `capability.rs`, `pinning.rs`, `explain_catalog.rs`; 실제 FEP 41개 explain 응답 기록 | V/E. explain 문자열 존재와 실제 각 CHK 양성/음성 발생은 다름. 41 check 각각의 발생 증거 및 실제 host capability gate 필요. |
| 3.2.4 | `T/src/parameters/{generated,defaults}.rs`, `I/src/schema`; 생성 catalog/default/range 검사 | V/D. 118 parameter의 경계값·실제 소비 경로 PRM 판정; M5 PRM 명세 충돌은 별도 해결. catalog에 값이 있음만으로 소비 완료 아님. |
| 3.3 | `C/src/frontend_{discovery,launch,handshake,lock,reproduce}.rs`, 실제 YAML/Ontology FEP/product 기록 | V. 두 실제 frontend 각각 모든 protocol method, timeout/hash mismatch/reproducibility를 같은 후보에 결합한 전수 결과 종결. |
| 3.4 | `I/src/decision.rs`, `policy_set.rs`, `C/src/decision_record.rs`, `pinned_decision.rs`; commit-before-return, M7 HashOnly 병렬 receipt 회귀 | V/P. 4 mode/오류 행렬의 전체 동등성 판정과 성능 목표 종결. 로컬 16-client timeout은 안전 거절이지만 성능 통과 아님. |
| 3.5.1 | `C/src/sqlite_store.rs`, migrations 1–6, `trail_store.rs`; current-schema held-writer regression와 1,000 commit 검사 | V. data dictionary 각 열·retention·fault-matrix assertion 종결. 최근 schema read fast path와 기존 500ms 결정 제한 유지 확인. |
| 3.5.2 | `C/src/backend.rs`에 12 interfaces, `backend_*`, `knowledge_watch_suite.rs`; 실제 기본 adapter conformance 기록 | V. 초기 M4의 나머지 5 default adapter는 M5에서 추가됨(현재 미구현으로 재집계하면 오류). 12개 모두의 최종 후보 결과/IF-BKD 연결 종결; 범위 밖 외부 adapter는 별개. |

## 공간·관계: 10개

| WBS | 범위와 확인한 구현/검증 근거 | 판정·남은 일 |
|---|---|---|
| 3.6.1.1 | DOM: typed DomainId, Store API domain 검사, `multiagent_tests::queue_dead_letter_is_atomic_and_wrong_domain_never_mutates` | V. ET-DOM 공통 종결; 모든 물리 경로/키/메시지까지 domain negative assertion 대조. |
| 3.6.1.2 | WCL: `C/src/workcell_{plan,git,copy,paths}.rs`, `session_e2e` 실제 worktree/copy/cleanup | V/E. ET-WCL 공통 종결; Linux Git >=2.45.1 worktree 성공 환경 및 Windows symlink privilege 사례 잔여. |
| 3.6.1.3 | TPT: `I/src/tool_port.rs`, `C/src/tool_port_check.rs`; `caller_cannot_replace_pinned_tool_port_expectation` | V/E. ET-TPT 공통 종결, 실제 host가 로드한 inventory 및 hidden built-in 우회 측정. |
| 3.6.1.4 | HDL: `C/src/multiagent_tests.rs`의 `handles_cas_replacement_and_terminal_cleanup_are_atomic`, `headless_handle_conflict_rolls_back_second_session` | V. ET-HDL 공통 종결; 현재 epoch/종료 후 handle 경쟁 사례 매핑. |
| 3.6.1.5 | DSP: `I/src/delegation.rs`, `C/src/multiagent_service.rs::delegate`, authority subset 검사 | V. ET-DSP 공통 종결; Y/O dispatch table 구성→권한 제한 실제 호출 연결. |
| 3.6.1.6 | WEB: `C/src/egress_runtime.rs::Policy`, Live gate와 session proxy 소유 테스트 | V/E. ET-WEB 공통 종결; 두 실호스트에서 web-off 우회 없음 측정. |
| 3.6.1.7 | EGR: `C/src/egress_runtime.rs` 실제 TCP listener/upstream 인증·allow list, `session_e2e::m5_native_session_owns_authenticated_proxy_and_shutdown` | V/E. ET-EGR 공통 종결; 실호스트 sandbox/네트워크 경계와 전체 PRX 오류·우회 campaign. |
| 3.6.1.8 | PCN: `C/src/connector_{service,http,gateway}.rs`, 고정 query/field/argument 및 durable reconcile 기록 | V/E. ET-PCN 공통 종결; 실제 vendor MCP gateway 및 전체 write/reconcile fault matrix. |
| 3.6.1.9 | LNK: `I/src/delegation.rs`, `C/src/multiagent_service.rs` 대상/깊이/authority 제한 | V/D. ET-LNK 공통 종결; M4 link schema/tool 문서 불일치 해결 후 동일 계약 검증. |
| 3.6.1.10 | HUB: `C/src/multiagent_queue.rs`, `multiagent_service.rs::hub_send`; `cross_domain_hub_uses_authenticated_route_receipts_not_receiver_task_identity` | V. ET-HUB 공통 종결; queue/retry/receipt/재시작 전체 case와 cross-domain proof 연결. |

## 경계·권한: 5개

| WBS | 범위와 확인한 구현/검증 근거 | 판정·남은 일 |
|---|---|---|
| 3.6.2.1 | FNC: `I/src/tool_fence.rs`, capability/host controlled options, measured admission | V/E. ET-FNC 공통 종결; 실제 Claude/Codex file/network/shell 강제 수준과 G0 closure/CR. |
| 3.6.2.2 | POL: `I/src/policy_set.rs`, `policy_condition.rs`, `decision.rs`; ordered rules/default deny, M6 policy conditions | V/D. ET-POL 공통 종결; M6 ontology/catalogue 모순 해결 및 54 관련 case 전체 판정. |
| 3.6.2.3 | ISH: `C/src/shield_runtime.rs::inspect_input`, `I/src/input_shield.rs`, durable input flags; `input_audit_failure_and_classifier_error_block` | V/E. ET-ISH 공통 종결; 실제 host input 유입 경로 누락 없음과 classifier timeout/flag 전파의 전체 표면 확인. |
| 3.6.2.4 | OSH: `C/src/shield_runtime.rs::{scan,inspect_output}`, delivery consumer; `output_shield_block_uses_check_retry_budget_and_never_delivers` | V. ET-OSH 공통 종결; secret/path/diff 및 모든 delivery 표면 case 종결. |
| 3.6.2.5 | CRB: `C/src/credential_broker.rs::{EnvStore,FileStore,Broker}`, zeroizing credentials; `mapped_rotation_audit_and_mask`, `vt_flt_46_secret_failure_has_no_fallback_or_echo` | V/E. ET-CRB 공통 종결; 실제 host process/env/log sentinel audit 전체 실행. |

## 요청·실행: 9개

| WBS | 범위와 확인한 구현/검증 근거 | 판정·남은 일 |
|---|---|---|
| 3.6.3.1 | BPT: `I/src/schema/blueprint.rs`, references/pinning, source snapshot→session identity; M7 14 preset 독립 검증 | V. ET-BPT 공통 종결; 전체 role/class/fence/reference 조합 case까지 preset 성공으로 대체하지 않음. |
| 3.6.3.2 | BRF: `I/src/brief_template.rs`, `C/src/brief_runtime.rs`, `working_context.rs`; template 필수값 및 고정 brief 소비 | V. ET-BRF 공통 종결; raw/template 양쪽 immutable brief/invalid field 전체 case. |
| 3.6.3.3 | CLS: `I/src/class_support.rs`, `budget_configuration.rs`, turn configuration | V/E. ET-CLS 공통 종결; 실제 host model/reasoning/max_turns 적용 근거와 동적 class 변경 소비 확인. |
| 3.6.3.4 | INS: `C/src/session_lifecycle.rs`, `session_e2e::real_child_start_compaction_check_delivery_and_autoaccept` | V/E. ET-INS 공통 종결; 실제 host start/resume/admission 및 전 단계 실패 case. |
| 3.6.3.5 | RTR: `C/src/multiagent_runtime.rs::route_request`, `router_ranks_unicode_enum_and_durable_review`, 승인 단회 소비 회귀 | V. ET-RTR 공통 종결; task_type/keyword/model enum/ask 오류 case Y/O 결합. |
| 3.6.3.6 | DSC: `C/src/multiagent_runtime.rs::dispatch_next`, 실제 SQL Immediate claim/lease; `dispatcher_claims_by_policy_and_counts_all_occupied_slots` | V/E. ET-DSC 공통 종결; factory의 실호스트 측정 provider 필요, fail-closed queued 상태는 미구현 placeholder 아님. |
| 3.6.3.7 | RCH: `C/src/multiagent_cache.rs`; `accepted_cache_verifies_artifacts_and_current_ttl_before_task_creation`, normalized read-only key 검사 | V/D. ET-RCH 공통 종결; A2 cache-hit vs C queued-only response shape 명세 충돌 판정. |
| 3.6.3.8 | SCL: `C/src/multiagent_runtime.rs::Coordinator`, `scaler_formula_retry_boundaries_and_idle_exclusions` | V/E. ET-SCL 공통 종결; actual host 종료 확인/idle/retry lifecycle campaign. |
| 3.6.3.9 | OCK: `C/src/output_check.rs`, `output_check_command.rs`, tests/output_check*.rs; 실제 child timeout/capture 정리 | V/E. ET-OCK 공통 종결; host와 OS 격리 조건에서 command 실패/error/no-progress 전체 사례. |

## 정보·기억: 6개

| WBS | 범위와 확인한 구현/검증 근거 | 판정·남은 일 |
|---|---|---|
| 3.6.4.1 | WKC: `C/src/working_context.rs::build`, `session_context.rs`; durable audit-before-injection, compaction steer 실제 child 회귀 | V/E/D. ET-WKC 공통 종결; default injection 구현됨. conditional MCP-resource/new-thread fallback은 해당 host spike 결과로 필요 여부 결정. |
| 3.6.4.2 | SVL: `C/src/session_volume.rs`, `session_resume.rs`; checkpoint/hash/handoff 및 `resume_restores_checkpoint_and_reuses_only_stored_session` | V/E. ET-SVL 공통 종결; 실호스트 파일/새 thread 여부 및 crash 복구 matrix. |
| 3.6.4.3 | SWS: `C/src/multiagent_notes.rs`; `physical_note_append_preserves_prefix_and_detects_file_corruption`, scoped shared path 검사 | V/E. ET-SWS 공통 종결; host가 own subdir 외 쓰기를 못 하는 실제 경계 검증. |
| 3.6.4.4 | ART: `C/src/artifact_store.rs`, `session_delivery.rs`; `artifact_failure_keeps_workcell_and_prevents_done` | V. ET-ART 공통 종결; immutable/hash/retention/Domain 전체 case 및 delivery matrix. |
| 3.6.4.5 | LDG: `C/src/ledger_transition.rs`, `session_store.rs`, attempts/leases; 실제 transaction/epoch/owner tests | V. ET-LDG 공통 종결; 103 case 전수 결과와 recovery/fault I1–I6 연결. |
| 3.6.4.6 | KIX: `C/src/knowledge_index.rs`, `session_knowledge_pin.rs`, `service_knowledge_watch.rs`; immutable FTS5/source chunk pins, `pinned_search_shields_results_rejects_repin_and_audits_backend_failure` | V. ET-KIX 공통 종결; source exclusions/size/version/Shield/restart 모든 case 및 Y/O 실행 판정. |

## 관찰·개입: 5개

| WBS | 범위와 확인한 구현/검증 근거 | 판정·남은 일 |
|---|---|---|
| 3.6.5.1 | WCH: `C/src/watch.rs`, `watch_runtime.rs`, `watch_otlp.rs`; actual HTTP protobuf collector 테스트 및 durable alarm/outbox | V/E. ET-WCH 공통 종결. **gRPC 성공 테스트가 없다**: 코드에 HTTP2/grpc-status 처리 있음, 실제 HTTP/2 curl+collector 환경으로 success/trailer/partial rejection 검증 필요. 기능 전부 미구현이라고 분류하지 않음. |
| 3.6.5.2 | TRL: `C/src/trail_store.rs`, `decision_record.rs`; hash-chain, HashOnly receipt, M7 최종 860 record 실제 verify | V. ET-TRL 공통 종결; retention/truncation/crash 전체 case. HashOnly를 full replay 증거로 취급하지 않음. |
| 3.6.5.3 | CTL: `C/src/live_runtime.rs`, session/control 통합; `m4_live_pause_steer_resume_and_stop_cross_native_session_boundaries` | V/E. ET-CTL 공통 종결; 실호스트 interrupt/grace/강제종료와 P1/P2 적용 시점 전체 검증. |
| 3.6.5.4 | ATT: `C/src/approval_lifecycle.rs`, `approval_store.rs`, `approval_operator_tests.rs`; one-time proof/expiry/audit 원자성 | V/E. ET-ATT 공통 종결; 실호스트 승인 요청 wire와 timeout/stop/cancel 조합. |
| 3.6.5.5 | BUD: `I/src/budget.rs`, `C/src/budget_{gate,wait}_store.rs`, tests/budget_{turn,gate,wait}.rs | V/E. ET-BUD 공통 종결; 실제 usage/price/version 입력과 전체 unknown/over-limit/retry/delegation case. |

## 핵심 서비스: 4개

| WBS | 범위와 확인한 구현/검증 근거 | 판정·남은 일 |
|---|---|---|
| 3.6.6.1 | RBL: `C/src/config_{load,prepare,publish,ready}.rs`, frontend client와 I semantic/capability/pinning 연결 | V/E. ET-RBL 공통 종결; 8 stage 각각 실패·diagnostic·양 frontend 실행과 measured host prerequisite. |
| 3.6.6.2 | RDR: `C/src/service_reader.rs::reader_operator/latest_checked/run_projection`; pinned/current/Live/provenance, M4 Reader 4 focused tests | V/P/D. **매 latest 요청이 checked compile을 수행**하고 effective_config는 매번 SnapshotIndex를 새로 구성: DR-RDR-18(PROPOSED)의 요청 간 candidate cache가 없음. M7 관측 p95 목표 미달, file-read counter 미구현(DR-RDR-09 측정). archived snapshot diagnostics 복원 없음(DR-RDR-21 PROPOSED). A3 alias/pagination vs C wire 및 no-process query 계약 재검토. |
| 3.6.6.3 | LIV: `I/src/live_{document,merge,policy,control,decision_inputs}.rs`, `C/src/live_{runtime,preparation}.rs`; persisted revision/acknowledged application 분리 | V/E. ET-LIV 공통 종결; 모든 mutable field/P1/P2/매 decision 재읽기/failure 조합과 host 실제 적용 증거. |
| 3.6.6.4 | FPR: `I/src/fingerprint.rs`, session/apply measured record 결합; `prepared_headless_attach_is_atomic_idempotent_and_rejects_changed_fingerprint` | V/E. ET-FPR 공통 종결; 두 실제 host version/manifest/measured level로 동일 후보 증거 결합. |

## 세션·호스트·인터페이스: 15개

| WBS | 범위와 확인한 구현/검증 근거 | 판정·남은 일 |
|---|---|---|
| 3.7.1 | `C/src/session_lifecycle.rs`, native session tests; `actual_child_setup_failure_steps_cleanup_and_no_running_admission` | V/E. 15 start step 각각 success/failure 목록과 actual assertion 대조; fake child 성공을 실호스트 인수로 치환하지 않음. |
| 3.7.2 | `I/src/turn_*`, `C/src/codex_managed_runtime.rs`, `m4_production_codex_driver_admits_checked_turn_and_compaction_steer` | V/E/D. P1/P2/live/turn/no-progress 전수 runtime 판정; 조건부 new-thread fallback은 host gate 판단 필요. |
| 3.7.3 | `C/src/multiagent_service.rs` delegate/collect/amend, confirmed stop/owner/epoch; stale result 회귀 | V/E/D. stale/cancel/termination 및 actual host lifecycle 전수 case; cache-hit response 계약 충돌 관련. |
| 3.7.4 | `C/src/session_resume*.rs`, session/ledger recovery, kill/reopen tests; named fault points | V. 45 fault scenario I1–I6 전체 campaign 미완료. 코드가 있으므로 외부 host만 기다리는 것으로 분류하면 오류. |
| 3.8.1 | `C/src/claude_hook_{runtime,binding,events}.rs`; actual CLI fake caller, M7 parallel HashOnly receipt 회귀 | V/E. fake Claude 각 event와 fail-closed 경로 존재; version-bound 실제 hook inventory/daemon/direct/stale timeout gate 및 모든 event case 종결. |
| 3.8.2 | `C/src/codex_{stdio,process,driver,approval_transport,session_bridge}.rs`; authenticated native fake server transport tests | V/E. 실제 Codex 전체 message inventory·approval/interrupt/compaction G0 판단 및 조건부 MCP-only closure 적용 여부. |
| 3.8.3 | `C/src/host_launcher.rs`, session binding/doctor/audit; native launcher와 unmanaged 판별 테스트 | V/E. FR-HST-11/12 전체 실제 vendor 시작 경로와 우회/미관리 세션 실험. |
| 3.8.4 | `C/src/config_{plan,apply,drift}.rs`, `apply_transaction.rs`, host file edits, actual CLI source/golden/backup/no-overwrite tests | V/E. 최종 후보에서 두 host managed file idempotence/프로젝트 밖 쓰기 없음/실제 적용 전수 판정. |
| 3.8.5 | `C/src/host_probe.rs`, `frontend_doctor.rs`, measured manifests/admission; missing/failing control run 거절 | V/E. 실제 버전별 control probes와 G0 통과/CR가 필요. 선언-only manifest는 승인 아님. |
| 3.9.1 | `C/src/ipc_{daemon,handshake,connection}.rs`, `service_api.rs`; native auth/role/framing 및 16 client capacity | V/P. 전 operation/role/이벤트의 최종 후보 공통 corpus; 16 client throughput timeout과 성능 목표 미달 잔여. |
| 3.9.2 | `C/src/cli_{arguments,operation,service,output}.rs`, operation contract와 generated reference; 실제 CLI product groups | V. 47 CLI 요구별 option/JSON/exit-code 명세와 전 command 입력 조합 결과 종결. 10 product group 통과가 전체 command 판정 아님. |
| 3.9.3 | MCP exposure/schema/Policy adapter, `C/tests/m7_mcp_semantics.rs` actual adapter operator/subagent/unknown-key 회귀 | V/E. 11 agent tool 전 schema/role/Policy와 양 vendor 실제 MCP gate 필요. |
| 3.9.4 | `plugness/bindings/node/index.mjs`, Python bindings; actual async/sync/callback/session IPC, Node silent-hello timeout 3 tests | V. 같은 입력에 대한 전체 facade library/CLI 동등성 corpus 미종결; 일부 actual product checks는 통과. |
| 3.9.5 | `C/src/extension_runtime.rs`, `extension_code.rs`, `backend_admission.rs`, tests/extension_runtime.rs | V. stricter-only와 실패 adapter 거절 경로 존재; 모든 IF-EXT/BKD case/admission surface 최종 판정. 외부 adapter 제작은 명시적 제외 범위. |
| 3.9.6 | `C/src/service_api.rs`, `service_conformance.rs`, operation catalogue; shared dispatcher와 실제 CLI/IPC/MCP/library 경로 | V. 4-mode 동일 입력 전 corpus zero-difference 판정 미완료. facade 코드 공유는 출력 동등성 증명을 대신하지 않음. |

## 우선적으로 닫을 실제 잔여

1. **로컬에서 할 수 있는 구현/성능 작업:** RDR latest 반복 compile 때문에 발생한 지연을 개선하고 freshness/오류/pinning을 유지하는 회귀 검증. `service_reader.rs` effective_config 분기는 호출마다 canonical candidate 및 SnapshotIndex를 새로 만든다(315–326행 부근). 요청 간 candidate cache를 요구하는 Annex A3 DR-RDR-18(PROPOSED) 구현은 이 경로에 없다. Reader file-access counter도 현재 null이며 DR-RDR-09 측정에 필요하다. daemon/one-shot 목표 미달은 dedicated runner 재측정과 병목 분석을 함께 요구한다. 관측된 개발 빌드 미달만으로 release build 결함을 확정하지는 않는다. DR-RDR-09는 5ms를 명시적으로 target(not a requirement)으로 구분하므로 미달을 mandatory 기능 결함 수로 세지 않는다.
2. **명세/증거 보존 결정:** RDR archive 진단 정보가 현재 snapshot load 분기에서 복원되지 않는다. `service_reader.rs`는 빈 diagnostics로 시작하고 latest 분기에서만 채운다. 정확한 상대 요구는 Annex A3 DR-RDR-21(PROPOSED)의 snapshot build warnings 반환이며, Annex C 응답에도 diagnostics 배열은 필수다. PROPOSED 상세의 채택/우선순위를 정한 뒤 필요하면 저장·읽기 구현을 보완해야 한다. 또한 `latest_checked`→`config_golden::checked`→Frontend source compile은 외부 프로세스 실행 경로다. FR-RDR-08/DR-RDR-07의 query no-command/no-process 조건과 freshness 재검사 설계의 경계를 재검토해야 한다. wire alias/pagination 충돌은 M4-READER/M4-ACCEPTANCE에 기록되어 있다. 과거 경고가 없다는 이유로 빈 배열을 완전한 진단 증거로 취급하거나 계약을 조용히 면제하면 안 된다.
3. **로컬 검증 작업:** 39 ET의 DR/case/Y/O/게이트 조건 종결, 45 fault scenario I1–I6, 12 backend/전체 facade 표면 동등성, 전 schema/check/parameter/CLI case. 기존 scoped 테스트가 실제로 해당 조건을 검증하는지 확인한 뒤 연결해야 한다. 새 태그만 붙여 닫는 작업이 아니다.
4. **환경을 준비하면 가능한 검증:** Watch gRPC 실제 HTTP/2 collector, Linux 지원 Git worktree, Windows symlink privilege. 모두 실제 제품 미구현으로 단정하지 않고 빠진 실행 증거로 분리한다.
5. **실호스트/결정 대기:** Claude/Codex G0, sandbox/control 적용, hidden tools, inventory/approval/compaction/interrupt/MCP. 조건부 closure plan은 그 결과에 따라 구현 필요 여부를 판단한다. 현재 fail-closed 거절은 의도된 동작이다.

이번 감사에서 WBS 3의 **전체 leaf 구현이 통째로 없는 항목은 확인하지 못했다**. 이는 63/63 완료나 각 기능의 완전성을 증명한 결과가 아니다. 위의 확정된 관측 공백과 공통 ET 인수 조건 때문에 63개 leaf 모두를 무조건 완료 처리할 근거는 없다. 신규 변경은 이 감사 문서뿐이며 제품·기존 evidence·release source inventory는 변경하지 않았다.

근거 기록: `M0-CI.md`, `M2-ACCEPTANCE.md`, `M3-ACCEPTANCE.md`, `M4-ACCEPTANCE.md`, `M4-READER.md`, `M5-ACCEPTANCE.md`, `M5-{BOUNDARY,NETWORK}.md`, `M6-ACCEPTANCE.md`, `M7-{ACCEPTANCE,COVERAGE,PERFORMANCE,READER-PERFORMANCE}.md`, `M7-vt-windows-aggregate.json`, `M7-vt-linux-aggregate.json`. 과거 ledger의 “다음 M4/M5”나 “후속에 추가” 문장은 이후 milestone 코드와 대조하여 현재 미구현으로 재집계하지 않았다.
