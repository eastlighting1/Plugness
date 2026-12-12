# WBS 4·5·6 항목별 재감사

감사일: 2026-12-03 (Asia/Seoul). 2026-12-02 M7 산출물을 기준으로 WBS dictionary의 **26개 leaf**(4.1–4.11, 5.1–5.10, 6.1–6.5)를 대조했다. 제품 코드는 수정하지 않았다. WBS의 산출물·인수 기준을 D1/D2/F 요구사항, 현재 구현과 이름 있는 테스트, 최종 배포 검증 기록에 대조했다. 새로 실행한 검사는 최종 ontology 실행 파일의 handshake와 누락 의심 FEP 방법 네 개에 대한 읽기 전용 호출이다. 전체 Rust 테스트를 다시 실행한 감사는 아니다.

`구현 근거 있음`은 아래의 구체적인 범위가 구현되었다는 뜻이며, 해당 YF/OF 계열의 모든 요구사항과 복합 인수 사례가 인증되었다는 뜻이 아니다. `검증 잔여`와 `확정 미구현`을 구분했다. 옛 체크포인트의 미래 작업 문구만으로 현재 미구현을 판정하지 않았다.

## 전체 항목 대조

경로는 `Implement/` 기준이다. `Y`는 `plugness-iac/crates`, `O`는 `plugness-onto/crates`, `C`는 `plugness/crates/plugness-core`를 뜻한다.

| WBS | 범위와 실제 확인 근거 | 판정 | 아직 할 일 / 다음 행동 |
|---|---|---|---|
| 4.1 | Strict YAML: `Y/iac-syntax/src/{lib,cst,fuel,surface_scalar}.rs`; `tests/strict.rs`의 금지 토큰·정확한 경계, `parser_regressions.rs::yf_syn_14_actual_byte_and_node_fuel_exhaustion_is_sticky`, 405-file corpus 검사 | 구현 근거 있음 | 이번 점검에서 새 제품 누락은 확인하지 못했다. 과거 ledger의 “loader/FEP 추후”는 현재 잔여가 아니다. 전체 YML 복합사례 판정은 7.2.4와 분리해서 마무리한다. |
| 4.2 | Loader: `Y/iac-loader/src/{lib,secure,references}.rs`; `tests/references.rs`는 실제 파일 참조·크기·SecretRef 경계를 검사, `secure_tests.rs`는 경로 핸들 검증 | 구현 근거 있음 | 전역 플랫폼 잔여(예: 권한이 없어 실행하지 못한 Windows symlink 사례)는 따로 유지한다. 프런트엔드 통합 자체가 아직 없다는 옛 문구는 해소됐다. |
| 4.3 | Envelope/schema: `Y/iac-model/src/{validation,contribution}.rs`, `tests/{envelope,surface,hints,core_parity}.rs`; 실제 core schema와 surface 변환 연결 | 구현 근거 있음 | 모든 YF-ENV 인수 행에 대응하는 실행 판정·복합사례 연결을 검토한다. 이번 감사만으로 별도 기능 누락을 확정하지 않았다. |
| 4.4 | Packs/presets: `Y/iac-packs/src/{catalog,resolver,prepare,lock,presentation}.rs`; `content.rs`는 6개 pack의 정확한 내용·정책 효과, 최종 M7 14개 preset 프로젝트 검증 | 구현 근거 있음 | 옛 source archive의 숨김 Blueprint 누락은 build.rs의 자산 가드와 최종 independent preset 검사로 수정됐다. 초기 불량 bundle을 완료 근거로 쓰지 않는다. |
| 4.5 | Five-layer merge: `Y/iac-merge/src/{lib,kernel,origins,rules,run}.rs`; `tests/origins.rs`의 first-writer, 리스트 재색인·opaque 경계와 integration 테스트 | 구현 근거 있음 | 새 미구현은 확인하지 못했다. 정확한 요구사항 연결 및 전체 시나리오 결과 묶음을 보완하는 일과 merge 코드 부재를 혼동하지 않는다. |
| 4.6 | Rules compiler: `Y/iac-rules/src/{engine,effects}.rs`; `integration.rs::yf_rul_08_14_generated_deny_policy_wins_actual_core_selection`, `tc187_seeded.rs`의 순서·병합·해시 generated oracle | 구현 근거 있음 | 모든 rules 복합 시나리오를 최종 parity campaign에 포함한다. 기존 테스트는 Policy/Check 생성과 core 결정까지 확인한다. |
| 4.7 | Brief templates: `Y/iac-tools/src/brief.rs`, `Y/iac-model/src/brief_template.rs`; `brief_vectors.rs::yf_brf_04_05_12_shared_render_vectors`, 실제 rules/Brief integration | 구현 근거 있음 | 새 기능 누락은 확인하지 못했다. 입력 경계·필수 필드·canonical bytes의 기존 증거를 요구사항별 판정에 연결한다. |
| 4.8 | YAML init/fmt/migrate/schema/explain: `Y/iac-protocol/src/{lib,tools}.rs`, `Y/iac-tools/src/{yaml,migrate,schema,explain}.rs`; `m3_core_operations.rs::tools_use_real_frontend_and_core_confirmation_backup_and_idempotence` | 구현 근거 있음 | 현재 release migration은 동일 버전 no-op이며 알려지지 않은 버전은 거절한다. 과거 release가 없으므로 역사적 변환 체인 부재 자체를 미구현으로 세지 않는다. Ontology의 별도 미구현과 구분한다. |
| 4.9 | Diagnostics/origins: `Y/iac-diagnostics/src/lib.rs`의 redaction·상한·wire diagnostics; merge origin 테스트와 실제 FEP 응답 | 구현 근거 있음 | 전체 diagnostic code/severity·위치 복합 검증을 최종 YML/공통 corpus에 연결한다. 이번 점검에서 확정된 별도 제품 누락은 없다. |
| 4.10 | YAML export/golden 지원: `Y/iac-tools/src/export.rs`, `m3_core_operations.rs::freeze_verify_and_convert_recompile_real_yaml` | 구현 있음, 사양 충돌 미해결 | 단일 Domain이며 `default_domain`이 없는 직접 IR은 YAML compiler가 필드를 유도하므로 동일 snapshot export를 거절한다. 보편적 valid-IR round-trip 요구와 이 authoring 규칙의 기준선 결정을 해결해야 한다. 외부 host 조건이 아니다. |
| 4.11 | FEP server: `Y/iac-protocol/src/lib.rs`, `tests/server_process.rs::yf_fep_04_05_07_real_binary_stream_hash_and_clean_eof`, `tests/m1_generated.rs`, bounded framing·panic recovery | 구현 있음, campaign 검증 잔여 | 200개 generated project/실제 server 증거와 별개로 전체 corpus·정해진 nightly fuzz 예산의 최종 버전 결과를 연결한다. 서버가 없다는 상태는 아니다. |
| 5.1 | Vocabulary: `O/onto-infer/src/lib.rs::builtin_graph`, `plugness-onto/contracts/{projection-fields,vocab-map}.json`; `onto-project/src/tests.rs::every_core_schema_leaf_has_a_checked_vocabulary_mapping` | **확정 미구현 있음** | OF-VOC-01의 5개 Turtle 모듈, OF-VOC-03의 RDF property `component/irPath` annotation, OF-VOC-14 module versionInfo를 산출·내장해야 한다. OF-VOC-15의 audit concept classes도 현재 builtin class 목록에 없다. OF-VOC-13의 annotated schema FEP는 5.10과 함께 구현한다. 매핑 JSON 검사 통과가 이 산출물 존재를 대신하지 않는다. |
| 5.2 | Shapes: `O/onto-shacl/src/lib.rs::check`는 projection-fields JSON과 Rust 검사로 Pre/PostShapes를 수행; `invariants/builtin.ttl`은 13개 invariant에 해당 | **산출물 구현 잔여** | OF-SHP-09의 embedded shipped structural shape data와 class별 shape 산출물이 확인되지 않았다. 일반 구조 검증은 있으나 invariant 파일을 structural shape library와 동일시할 수 없다. class/VO shape 자료, shipped IRI 재사용 거절, 덮어쓰기 방지 검증을 추가·입증한다. 세부 제약 누락 여부는 추가 case audit 대상이다. |
| 5.3 | Turtle/import: `O/onto-graph/src/{turtle,lib}.rs`, `O/plugness-frontend-onto/src/loader.rs`; `m6_catalog_security.rs`, catalog entity/외부 target 거절과 bounded import | 구현 근거 있음 | 새 입력 parser 누락은 확인하지 못했다. builtin module 이름을 import에서 허용하는 것과 실제 vocabulary 모듈 파일을 제공하는 것은 다르므로 5.1은 별도 해결한다. |
| 5.4 | Inference: `O/onto-infer/src/lib.rs::infer`는 delta-premise 조건, 1024 rounds, 고정 rule 순서·derivation; `m6_rule_matrix.rs` 27 positive/near-miss, `m6_properties.rs` | 구현 있음, 독립 검증 잔여 | OF-INF-11/OF-TST-04가 요구하는 27-rule 전체 random-order confluence oracle은 없다. 현 독립 shuffled closure는 R1/R2/R3 subset(생성 graph는 type/subclass 위주)이고, 27개 rule의 고정 fixture는 다른 검사다. 전체 rule 조합 oracle·derivation replay campaign을 추가한다. |
| 5.5 | Ordering/grounding: `O/onto-ground/src/lib.rs::{ordering_key,ground}`; `classes_ground_into_deterministic_safe_order_with_origins`, `ordered_policy_preserves_author_order_and_warns_priority`, 1000 generated policies | 구현 근거 있음 | `SC-class-level-rules`, `SC-ordering-priority`의 정식 양방향 conversion/parity campaign을 6.2에서 완료한다. catalogue와 규칙 간 모순(TC089/106/108 등)은 별도 기준선 결정이 필요하다. |
| 5.6 | IR projection: `O/onto-project/src/{lib,conditions,export}.rs`, field_corpus의 독립 field oracle·invalid mutations, 15-kind export/parse/project test | 구현 근거 있음 | WBS 본문의 “14 kinds”와 현재 Extension 포함 15개를 명시적으로 구분한다. field corpus와 전체 composite ONT case의 완료를 혼동하지 않는다. 새 확정 projector 누락은 찾지 못했다. |
| 5.7 | Invariants/query: `O/onto-shacl`의 13 invariant positive/negative pairs, `O/onto-query`의 12 named queries; standalone CLI/FEP/core/Node/Python 실제 최종 제품 검증 | 구현 있음, 특정 검증 잔여 | OF-QRY-06의 동일 입력 Windows/Linux 결과 bytes 직접 비교 campaign, 극단 query 예산·전수 catalogue 판정이 남는다. 직접 query library는 순수 VALUES 병적 대수에 외부 감독이 필요하지만 제품 CLI/FEP는 process deadline으로 보호된다. 현재 SPARQL이 미구현이라는 parity.md 문구는 잘못된 최신 설명이다. |
| 5.8 | Profiles/presets: `O/plugness-frontend-onto/src/profiles.rs`의 실제 neutral pack→Turtle/층 merge, `six_profiles_compile_and_preserve_every_neutral_standalone_resource`, `preset_project_name_can_equal_blueprint_name` | 구현 근거 있음 | reviewer Project/Blueprint IRI 충돌은 수정됐고 최종 14-project independent 계약 검사가 통과했다. Ontology `packs.eject`는 여전히 없으며 5.10 protocol 잔여로 추적한다. |
| 5.9 | Determinism/export/parity: `O/onto-project/src/export.rs`, `m3_determinism.rs`, `dual_frontend.rs`의 six-presets/15-kinds actual process round trips | 구현 있음, 검증·사양 잔여 | 모든 applicable scenario의 정식 matrix, 10-shuffle-per-scenario, cross-OS stored IDs, 양방향 byte-equal 재변환 증거를 완결한다. 단일-domain default 유도 충돌은 4.10과 같은 한 개의 공유 문제다. |
| 5.10 | Diagnostics/FEP: `O/plugness-frontend-onto/src/{protocol,operations,diagnostics}.rs`, 실제 query/explain·framing test; 최종 실행 파일을 직접 호출 | **확정 미구현 있음** | `schema`, `fmt`, `migrate`, `packs.eject` 네 방법이 모두 `-32601 method_not_found`. OF-FEP-06/07/08/09의 산출물이 남았다. protocol에서 optional이라는 이유로 D2의 개별 shall 요구를 완료 처리하면 안 된다. 형식·예산·nightly corpus 검증도 별도 잔여다. |
| 6.1 | Bundling/lock: `tools/build-m3-bundle.ps1`, `verify-production-build.ps1`, `source-distribution.py`; 최종 Windows/Linux 11-file bundle, 4361 build-input hash 일치 | 구현·실제 빌드 근거 있음 | Windows finalizer 외부 wrapper exit5를 성공으로 정규화하지 않은 상태가 남는다. artifact 자체 independent 검사 통과와 wrapper 절차 성공을 구분해 원인을 고친 뒤 재검증해야 한다. 과거 불량 preset archive와 test-feature bundle은 superseded이다. |
| 6.2 | Parity/round-trip: `shared_scenarios.rs`가 13 named sources + stored projected oracle 검사; `dual_frontend.rs`가 6 preset/15-kind 왕복, M7 independent 14-project preset 검사 | **검증 job 구현 잔여** | VT-PAR-01..08의 모든 applicable scenario·error multiset·expectedSnapshotId를 수집하는 `target/parity-matrix.json` 전체 job을 확인하지 못했다. 현재 M7 CI의 product parity script/preset test는 전체 시나리오 행렬이 아니다. 시나리오별 양방향 변환·M6 class rule 포함 matrix runner와 결과를 추가해야 한다. |
| 6.3 | freeze/verify/diff/convert/run: `C/src/{config_golden,golden_image,run_coordinator}.rs`; `session_e2e.rs::golden_source_free_child_compaction_delivery_and_cleanup`, actual product conversion | 구현 있음, 기준선 잔여 | 소스 없이 golden 실행하는 fake-host 증거는 존재한다. 보편 valid-IR conversion의 default_domain 충돌을 해결하고 정식 scenario conversion 결과에 연결한다. real-host gate는 golden 기능 부재와 다르다. |
| 6.4 | CI/compatibility: `ci/m7-workflow.yml.template`, `tools/{test-compatibility,dev-link}.ps1`, `C/src/frontend_doctor.rs`; local latest/pinned 제품 실행·incompatible doctor 검증 | **job 구현·환경 잔여 모두 있음** | runner는 latest core와 2 frontend set만 실행한다. VT-CI-03의 matrix 모든 core release 행·conformance runners·ET-BPT/POL/TRL 연결이 필요하다. hosted workflow 설치/published artifacts는 외부 조건이다. `tracking/compatibility-matrix.json`의 localEvidence.latest는 옛 cli-presets-verified라 final runtime 검증과 동기화해야 한다. |
| 6.5 | Document-review demo: `C/tests/session_e2e.rs::m7_document_review_both_frontends_through_native_fake_lifecycle`, `tools/test-m7-demo.ps1`, `M7-demo-evidence/{yaml,onto}.json`; 동일 snapshot, Check·done·Trail/archived IR 재구성 | fake-host story 구현·실행 근거 있음 | real host는 G0 통과 시 조건부 잔여다. 두 표기법은 YAML authoring과 실제 ontology export/recompile 경로이며 독립 수기 ontology story라고 과장하지 않는다. 더 넓은 PHI063–068 negative/interactive 복합사례를 이 demo 하나로 완료 처리하지 않는다. |

## 새로 확인한 제품/산출물 누락

### F-A1: ontology vocabulary 산출물은 매핑 코드와 다르다

D2 OF-VOC-01은 `plg-core.ttl`, `plg-capability.ttl`, `plg-policy.ttl`, `plg-enforcement.ttl`, `plg-ops.ttl` 다섯 Turtle 파일을 요구한다. 현재 production loader는 그 module IRI의 import를 특별히 허용한 뒤 `onto_infer::builtin_graph(tools)`를 합친다. 해당 함수는 kind/tool/effect/data/level/decision taxonomy를 Rust에서 생성한다. 다섯 파일·module versionInfo·property의 `plg:component`/`plg:irPath` annotation을 발견하지 못했다. `contracts/vocab-map.json`은 schema→term 연결 검증에는 쓰이지만 RDF vocabulary 파일을 대체하지 않는다. builtin class 목록에 OF-VOC-15의 Instance/Task/Attempt/Trail/Ledger/WorkingContext/Fingerprint/Reader도 없다. 이들은 외부 계정이나 real host가 없어도 구현 가능한 항목이다.

### F-A2: ontology authoring FEP 네 방법

최종 `dist/m7-windows-clean/Implement/dist/cli-runtime-verified/plugness-frontend-onto.exe`에 handshake 이후 `schema`, `fmt`, `migrate`, `packs.eject`를 각각 호출했다. 네 응답 모두 `-32601`/`method_not_found`이다. 응답 원본: `tracking/WBS-AUDIT-onto-methods.jsonl`. 각 방법의 dispatch branch와 capability도 없다. D2 §16.1의 optional 표시는 FEP negotiation을 뜻한다. OF-VOC-13과 OF-FEP-06..09의 개별 shall 요구가 사라지는 것은 아니다. 특히 현재 단일 vocabulary version에서 migrate는 빈 plan을 반환하면 되는 구현 가능한 잔여다.

### F-A3: structural shape 자료와 invariant 자료의 구분

`onto-shacl::check(Pre/PostShapes)`는 `projection-fields.json`의 card/terms와 Rust 검사로 structural validation을 구현한다. `include_bytes!`로 읽는 유일한 Turtle은 13개 invariant인 `invariants/builtin.ttl`이다. 따라서 구조 검증 기능이 전혀 없다는 판정은 잘못이지만, WBS가 명시한 class별 SHACL shape 산출물과 OF-SHP-09의 embedded shipped shapes·IRI 보호까지 납품됐다는 판정도 근거가 없다. 이 산출물과 그것을 authoritative하게 적용하는 경로를 추가하거나, 같은 계약을 충족하는 자료가 있다면 정확한 위치·실행 검증으로 입증해야 한다.

## 정식 검증을 추가해야 하는 구체적인 범위

- 전체 rule random-order confluence: `m6_properties.rs::closure`는 독립 oracle이지만 transitive subset에 한정된다. 27-form positive/near-miss matrix와 서로 대체되지 않는다.
- 전체 parity job: 13개 named compile fixture, 6개 preset 왕복, 15-kind 단일 fixture, 최종 14개 preset 프로젝트는 각각 유효하다. 그러나 적용 가능한 모든 시나리오에 대한 expected snapshot/diagnostic multiset/양방향 변환/10 shuffles/Windows-Linux 비교를 수집한 matrix와 동일하지 않다.
- Compatibility job: `test-compatibility.ps1`는 matrix 파일의 행을 순회하지 않으며 `$latestCore`를 고정하고 latest/pinned frontend directory 두 개를 돌린다. smoke e2e ET-BPT/POL/TRL와 conformance runner 전체를 호출하지 않는다. 이는 단순히 hosted 자격증명이 없어서 실행 못 한 문제만은 아니다.
- `docs/parity.md`의 “query authoring planned / no SPARQL advertised”와 optional capability 목록은 현재 query/explain 구현과 어긋난다. `README.md`도 M3 ledger만 안내한다. 해당 현재 설명과 compatibility-matrix의 로컬 최종 artifact 경로를 갱신해야 한다.

## 실행 순서 제안

1. 5.1 vocabulary 데이터와 5.2 shipped structural shapes를 구현하고 field/annotation/version/override 계약을 검사한다.
2. 5.10의 schema → migrate → fmt → packs.eject를 실제 FEP/core 경로로 연결한다. schema는 vocabulary 매핑을 사용한다.
3. 4.10/5.9/6.3의 default_domain round-trip 기준선 충돌을 결정하고 해당 회귀를 고정한다.
4. 5.4의 전 rule 독립 property 검증과 6.2의 전체 scenario matrix를 구현·실행한다.
5. 6.4를 matrix 행 기반 CI로 연결하고 현재 문서/경로를 정리한다. 이후 published/hosted 조건이 갖춰질 때 정식 nightly와 real-host demo를 실행한다.

이번 결과는 기존 M7의 “남은 것은 검증뿐”이라는 해석을 지지하지 않는다. 특히 5.1·5.2·5.10에는 산출물 또는 제품 기능 구현 잔여가 있고, 6.2·6.4에는 실행 가능한 검사 job의 구현 잔여가 있다. 반대로 이미 구현된 YAML/ontology query/golden/fake-host demo를 옛 ledger의 미래형 문구 때문에 다시 미구현으로 분류하지 않는다.
