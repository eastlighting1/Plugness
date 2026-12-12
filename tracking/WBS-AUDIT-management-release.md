# WBS 재감사 — 관리·공통 계약·문서·출시

감사 기준일: 2026-12-03 (M7 구현 동결 기록은 2026-12-02). 대상은 WBS 1, 2, 8, 9의 최하위 작업 18개다. WBS 사전의 산출물과 완료 조건을 직접 읽고 아래 파일의 내용 및 검증 코드를 대조했다. 제품 코드를 수정하거나 전체 테스트를 다시 실행한 감사가 아니다. 과거 기록의 ‘나중에 구현’ 문구는 현재 소스와 대조했고, 검토 기록을 찾지 못한 경우 실제 구현 부재로 바꾸어 말하지 않는다.

경로는 `Implement/` 기준이다. ‘확인’은 표에 적힌 범위의 확인이며 WBS 전체 수락이나 출시 승인이 아니다.

| WBS | 요구 산출물·완료 기준 | 현재 확인한 근거 | 남은 일과 분류 |
|---|---|---|---|
| 1.1 | 작업별 책임·마일스톤이 있는 계획, 자원 배정 일정, 위험·상태 기록 | `WBS.md`의 역할·선행관계·마일스톤, `tracking/EXECUTION-ORDER.md`, `M7-GOVERNANCE.md`의 위험표, `PROGRESS.md` | **부분/계획 미확인**: 자원을 배정한 실제 일정은 확인되지 않는다. WBS 자체도 인원·달력 미정이라고 밝힌다. 가능한 작업·의존성·책임·종료 조건부터 실행 계획으로 만들고 실제 인원/일정은 정해졌을 때 채워야 한다. 역할표 추출은 자원 배정 일정 작성과 다르다. |
| 1.2 | 결정 기록, CR 절차, 위임 결정별 소유자 검토, 모든 CR 종료 | `rfcs/README.md`, `rfcs/M3-parity-contract-questions.md`, `tracking/M7-GOVERNANCE.md`, `M7-COVERAGE-CR-001.md` | **검토/판정 미완료**: ADR-018 이후와 수락된 PROPOSED 항목 각각의 kept/reversed 기록을 확인하지 못했다. M3 변환·M6 규칙/진단·PHI099 관련 판단도 미종결이다. 구현 진행 허용은 모든 결정의 공식 수락 기록이 아니다. |
| 1.3 | G0-01~19 일정·결과/CR, 의존 마일스톤 시작 전 기록 | `tracking/M5-GATE-REGISTER.md`, `EXECUTION-ORDER.md`, 각 M2~M7 ledger | **게이트 미종결**: 실제 호스트 미측정 조건과 일부 로컬 캠페인 잔여가 있다. 기록에 ‘대기’가 있다는 것은 완료 조건의 ‘결과 또는 CR’가 있다는 뜻이 아니다. 사용자가 허용한 구현 진행과 WBS 원문의 엄격한 완료-시작 조건 충족은 구분해야 한다. M5 표의 M6 미래형 등 오래된 설명도 갱신 대상이다. |
| 1.4 | 세 저장소, 양 플랫폼 빌드·MIT/Apache, ENV-1~5 가용 | `plugness/`, `plugness-iac/`, `plugness-onto/`, 라이선스, `ci/`, 최종 양 플랫폼 산출물·로그 | **로컬 구현 확인/외부 환경 미완료**: 세 로컬 workspace와 양 플랫폼 실행은 있다. 독립 저장소 배포·호스팅 CI·인증된 실호스트·전용 측정 장비를 모두 확보한 증거는 없다. 이는 로컬 코드 부재가 아니다. |
| 2.1 | SRS·용어·철학 기준과 요구사항→WBS/테스트 추적 유지 | `tools/baseline.mjs`, `tracking/baseline.json`, `tools/trace-check`, `tracking/M7-ledger-verification.json` | **구조 정합성 확인/추적·판정 잔여**: 2,507 요구사항과 1,968 사례 목록 대조는 통과했다. 1,630 필수 검증 연결은 미해결이며 승인되지 않은 기준 변경안도 남아 있다. 1,630은 미구현 기능 개수가 아니다. `baseline.mjs`의 `status: not-started`는 목록 생성 기본값이므로 실제 진행률에 사용하면 안 된다. |
| 2.2 | IR v1alpha1, canonical/snapshot 규칙, 변경 절차 및 검토 | `SRS-Annexes/B-ir-and-resource-specification.md`, `rfcs/README.md`, `plugness/schema/ir/`, `plugness-types/src/parameters/defaults.rs` 및 실제 양 frontend 공통 IR 검증 | **계약/공통 버전 확인, 검토 기록 미확인**: 현재 코드가 같은 IR 버전을 사용하는 근거는 있다. 명시적인 계약 검토·수락 기록은 별도로 정리해야 한다. 전체 runtime 수락을 이 계약 항목으로 중복 청구하지 않는다. |
| 2.3 | FEP 방법·오류·버전·capability 계약과 양 frontend/core의 공통 버전 | `SRS-Annexes/C-interface-specification.md` 등 원문 계약, 버전 상수, 양 frontend handshake·core client, 실제 product parity 기록 | **공통 프로토콜 구현 확인**: FEP 1과 공통 IR 버전은 실제 산출물로 확인된다. Ontology의 요구된 개별 방법 미구현은 5.1/5.10의 별도 잔여이며 ‘같은 버전’만으로 모든 방법이 구현됐다고 판단하지 않는다. |
| 2.4 | 의도·기대 IR/진단·버전이 있는 전체 시나리오 corpus와 release asset | `Test/conformance/m0-manifest.json`, `Test/conformance/`, `tools/conformance-corpus.mjs`와 실제 frontend fixtures | **부분 구현/검증 및 배포 잔여**: 버전·해시가 있는 로컬 corpus는 존재한다. 요구된 전체 시나리오 기대 결과·실행 조합의 완결성과 독립 배포 asset은 확인되지 않는다. 목록만으로 완료를 선언하면 안 된다. |
| 2.5 | 중립 6개 pack 표, YAML/ontology 동일 의미, 안전 pack 거부 시나리오 | Annex D1의 RS-PACK, `plugness-iac/crates/iac-packs/tests/content.rs`의 실제 Policy/정확한 inventory 검사, ontology profiles, 최종 14 preset 검증 | **산출물·로컬 검증 확인**: pack 표·구현·거부 테스트가 있다. 6개 pack과 7개 preset은 다른 집합이다. 이번 감사에서 이 항목 고유의 확정 누락은 찾지 못했다. 전체 필드별 독립 대조의 완결 여부는 6.2/7.2의 범위로 남긴다. |
| 2.6 | 버전 축·출시 순서·기계 판독 matrix, nightly에서 사용 가능 | `contracts/release-order.md`, `tracking/compatibility-matrix.json`, `tools/compatibility.mjs`, `test-compatibility.ps1` | **정의/로컬 실행 확인, 자동화 연결 잔여**: 현재 checker는 두 set의 `blocked` 상태를 요구하고, 실행기는 latest/pinned 두 조합을 자체 구성한다. 전체 matrix 행 기반의 nightly 실행·독립 배포 증거는 6.4와 함께 남는다. matrix의 localEvidence는 최종 runtime bundle 이전 경로를 가리켜 최신화가 필요하다. |
| 8.1 | YAML/ontology 수준 0~3 가이드, 두 파일 시작이 그대로 실행 | `guides/yaml.md`, `guides/ontology.md`, `dual_frontend.rs::user_guides_two_file_starts_compile_as_written` | **핵심 산출물/시작 예제 확인, 문서 갱신 잔여**: 테스트는 문서의 runnable 블록 두 개를 실제 파일로 만들고 양 frontend로 compile한다. 문서에는 아직 세 바이너리·여섯 공통 preset 및 과거 기능 범위 설명이 남아 있다. 최종 네 바이너리/일곱 preset 및 query 등 현행 기능에 맞춰 통합해야 한다. |
| 8.2 | 모든 CLI 명령·schema·오류 코드·해결 설명 | `tools/generate-m7-reference.py`, 최종 core SHA를 기록한 `guides/reference.md`, 15 canonical schema 링크, 200 diagnostics 표 | **생성 산출물 확인, 문서 검증 잔여**: generator는 실제 CLI synopsis와 catalog를 읽는다. schema 표는 최상위 속성만 요약하고 상세 schema로 연결한다. PHI099 명칭/문장 검사 미충족과 변경안이 남아 있다. 생성 성공만으로 모든 설명의 정확성이 증명되지는 않는다. |
| 8.3 | 수준별·preset별 예제, 양 frontend compile | `guides/presets.md`, 각 frontend presets, `tools/test-m7-examples.mjs`, `tracking/M7-release-runtime-examples.json` | **7개 preset×2 표기 검증 확인/수준별 예제 범위 보완**: 독립 Blueprint·tool·instruction·fence 등 기대값까지 검사한다. 시작 예제와 preset 외에 수준 1~3 전체 문서 조각의 실행·검증 집합은 확인하지 못했다. 실제 비실행 설명과 runnable 예제를 구분해 목록화해야 한다. |
| 8.4 | doctor/probe/gate/closure/risk/recovery 운영 설명 | `guides/m5-operations.md`, `m6-ontology-depth.md`, `m7-operations.md` | **가이드 있음/현행 연결·검증 잔여**: 상태 구분과 복구 지침은 있다. ‘현재 G0’ 링크가 과거 M5 register를 가리키며 최종 기능 상태를 모두 반영하지 않는다. 명령 예시 전체 실행/운영자 수락 검증은 확인되지 않는다. |
| 9.1 | Windows/Linux 실행 파일, clean source build, 재현 빌드 설명 | `tracking/M7-RELEASE.md`, `M7-source-delivery-equivalence.json`, 최종 두 bundle과 source tar | **배포 산출물 확인/최종 clean-build 증거 보완**: 최종 배포 소스 4,610개, 실제 빌드 입력 4,361개 차이 0. 최종 runtime 변경은 검증된 기존 clean baseline 위 재빌드이며 양 플랫폼 최종 후보를 다시 빈 환경에서 빌드한 증거와 구분해야 한다. Windows 외부 래퍼 exit 5가 남아 성공/실패 전달 계약 정리도 필요하다. 실행 파일 byte 재현성까지 입증한 것은 아니다. |
| 9.2 | CI 라이선스 allow-list·dependency audit, 발견 종료/수락 | `ci/deny.toml`, `tools/dependency-audit.mjs`, `security-patches.mjs`, `M7-dependency-audit.json`, `M7-security-patches.json`, notices | **로컬 감사 확인/hosted 실행 미완료**: 6개 lock의 audit/deny 12개 검사가 통과했고 vendored SQLite/XML은 별도 해시/feature guard를 사용한다. audit의 path dependency 제외를 clean verdict로 오인하지 않았다. CI 템플릿을 실제 저장소에 설치·실행한 증거는 없다. |
| 9.3 | 실패 P1 없음, 완료된 coverage, 통과 또는 CR로 처리된 출시 게이트 | `tools/release-gate`, `M7-release-gates.json`, `M7-release-verdict.json`, `M7-ledger-verification.json` | **명백히 미완료**: 현행 20개 중 green 0 / red 3 / missing 17. 검토 도구와 정직한 판정 기록을 만든 것은 출시 조건 충족과 다르다. 내부 구현/검증, 실호스트·nightly·모델 평가, 미종결 CR 각각을 닫아야 한다. |
| 9.4 | 보류 항목별 이유·복귀 조건과 인수인계 | `tracking/M7-HANDOVER.md`의 6개 행과 재현/검증/운영 진입점 | **문서 산출물 확인/보류 목록 정합성 잔여**: WBS 1.2가 명시한 SBOM·attestation은 handover 보류 목록에 명시되지 않았고, installer/auto-update는 추가돼 있다. 기준 목록과 일대일 대조가 필요하다. 문서 인계는 가능하지만 선행 9.3 미완료인 상태에서 출시 인수 완료로 표현하면 안 된다. |

## 우선 처리할 구체 항목

1. **현재 상태 문서 통합**: 가이드 8.1/8.4, compatibility localEvidence 2.6, G0 register 1.3의 과거 미래형·경로를 실제 최종 상태와 맞춘다. 과거 ledger는 지우지 말고 최신 기록으로 연결한다.
2. **계약과 구현 간 차이 관리**: 다른 분담 감사에서 확인한 실제 미구현을 먼저 남은 작업으로 배정한다. 허용되지 않은 기능 축소를 ‘기준과 일치’로 기록하지 않는다. 판단이 필요한 항목은 요구사항 ID와 현행 동작을 붙여 CR로 다룬다.
3. **실행 가능한 검증과 외부 조건 분리**: corpus·matrix 전체 연결 및 결과 집계·최종 clean-build/래퍼 종료코드는 내부 작업이다. 실호스트 인증·모델 예산·hosted runner 및 owner 판정은 각각 별도 선행 조건이다.
4. **보류 범위 대조**: npm/PyPI 배포·서명·SBOM·attestation 등 WBS에서 보류한 제품 범위를 이번 감사의 ‘미구현’ 합계에 포함하지 않는다. 반대로 내부 검증 누락을 새 보류 기능으로 옮기지 않는다.

현재 M7 동결 소스와 결과 파일은 수정하지 않았다. 이번 감사 문서들은 그 뒤에 추가된 검토 기록이다.
