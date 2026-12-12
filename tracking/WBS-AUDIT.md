# WBS 전체 재감사와 남은 작업

감사일: **2026-12-03**. 비교 기준은 `Implement/WBS.md`와 2026-12-02 M7 구현 동결 후 현재 소스·테스트·실행 기록이다.

**아직 하지 않은 일이 있다. 검증만 남은 상태도 아니다.** Ontology의 요구 산출물·FEP 기능, 전체 검증 job 연결, Reader 계측 등 내부에서 진행할 수 있는 구현 작업이 확인됐다. M7까지 구현 단계를 진행했다는 말과 WBS의 모든 완료 조건을 충족했다는 말은 구분해야 한다.

## 조사 범위와 읽는 방법

WBS outline의 **162개 요소 중 최하위 작업 137개를 각각 한 행씩** 대조했다. 나머지 25개는 자식 작업을 묶은 상위 항목이며 별도 미구현 작업으로 중복 계산하지 않았다. Section 4 사전과 Section 5의 39개 component 공통 완료 조건, Section 6~10의 마일스톤·선행관계·판정 규칙도 적용했다.

| WBS | 최하위 작업 수 | 항목별 근거와 잔여 기록 |
|---|---:|---|
| 1 관리 | 4 | [관리·계약·문서·출시](WBS-AUDIT-management-release.md) |
| 2 공통 계약 | 6 | [관리·계약·문서·출시](WBS-AUDIT-management-release.md) |
| 3 Core | 63 | [Core 63개 항목](WBS-AUDIT-core.md) |
| 4 YAML | 11 | [Frontend·통합 26개 항목](WBS-AUDIT-frontends.md) |
| 5 Ontology | 10 | [Frontend·통합 26개 항목](WBS-AUDIT-frontends.md) |
| 6 통합 | 5 | [Frontend·통합 26개 항목](WBS-AUDIT-frontends.md) |
| 7 검증 | 30 | [검증 30개 항목](WBS-AUDIT-verification.md) |
| 8 문서 | 4 | [관리·계약·문서·출시](WBS-AUDIT-management-release.md) |
| 9 출시 | 4 | [관리·계약·문서·출시](WBS-AUDIT-management-release.md) |

기계 대조 결과는 `WBS-AUDIT-inventory.json`에 저장한다. 이는 **감사 행의 누락·중복 검사**이며 137개 작업이 모두 완료됐다는 인증이 아니다. 파일 존재나 테스트 총수만으로 완료를 판정하지 않았다. 각 분담에서 코드 경로·named assertion·실행 범위를 확인했지만 2,507개 요구사항 모두를 새로 독립 증명하는 전수 코드 검증은 아니다.

## 확인된 구현·산출물 잔여

| 관련 WBS | 구체적으로 남은 일 | 근거와 판단 범위 |
|---|---|---|
| **5.1** | 배포할 vocabulary Turtle 모듈 5개, property별 `plg:component`/`plg:irPath`, module versionInfo, 요구된 audit concept classes | OF-VOC-01/03/14/15. 현재 Rust `builtin_graph`와 projection mapping은 있으나 지정된 vocabulary 데이터 산출물과 같지 않다. 실호스트 없이 진행 가능하다. |
| **5.2** | class별 structural SHACL 데이터 산출물, embedded shape의 authoritative 적용·교체 금지 검증 | Rust structural 검사와 13개 invariant Turtle은 존재한다. OF-SHP-09의 shipped structural shapes를 납품한 증거는 없다. ‘구조 검증 자체가 없다’고 해석하면 안 된다. |
| **5.10**, 5.1 | Ontology FEP `schema`, `fmt`, `migrate`, `packs.eject` | 최종 배포 실행 파일에 네 방법을 호출했으며 모두 `-32601 method_not_found`. `WBS-AUDIT-onto-methods.jsonl`에 응답을 보존했다. OF-VOC-13/OF-FEP-06~09 요구가 있으며 protocol의 optional capability 표시만으로 생략할 수 없다. |
| **6.2** | 전체 적용 시나리오의 snapshot/진단/양방향 round-trip/shuffle/platform 결과를 모으는 parity matrix job | 현재 13 fixture, 일부 왕복, 14 preset 프로젝트는 실제 검증이지만 전체 VT-PAR 행렬이 아니다. runner·oracle·결과 연결 구현이 남았다. |
| **6.4** | compatibility matrix 행 기반 실행, 각 core 조합의 conformance runner와 ET-BPT/POL/TRL 연결 | 현재 스크립트는 latest core를 고정해 latest/pinned frontend 두 set만 순회한다. 이 부분은 hosted 계정 부족과 별개인 내부 자동화 작업이다. |
| **3.6.6.2**, 7.4.3 | Reader 파일 읽기 횟수 계측 및 반복 조회 경로 개선 | 현재 file-read 결과는 null이며 latest 요청은 frontend compile을 다시 호출한다. 요청 간 candidate cache와 archived build warnings는 DR-RDR-18/21의 PROPOSED 상세와 관련되므로 채택/계약 판단을 명시한 뒤 구현을 닫아야 한다. no-process query 조건과 compile/freshness 경계도 검토가 필요하다. |
| **7.1.3**, 3.9.6 | 동일 vector를 실제 Rust/Node/Python/CLI/daemon surface에서 실행·비교하는 전체 runner 연결 | M0 Node/Python의 Rust test-adapter 호출과 별도 제품 smoke가 전체 독립 surface 동등성 증명은 아니다. |
| **7.4.1**, 3.7.4 | 45개 fault scenario 전체의 주입·실행·I1~I6 사후 oracle | catalog 검사는 구조적 목록 검사이며 `executable_verdict:false`다. 실제 kill/rollback 테스트는 일부 존재한다. 나머지는 외부 호스트만 기다릴 일이 아니다. |
| **7.5** | 실제 model adapter 연결·평가 실행·task/model/condition별 결과 | 12 task/24 case, scorer, budget control은 있다. 계획된 720 cell은 not_run이다. adapter 준비는 내부 작업이고 실제 실행에는 모델 선택·인증·예산 조건도 필요하다. |

## 구현은 있으나 완료 검증·기준 정리가 남은 부분

| 관련 WBS | 잔여와 다음 판단 |
|---|---|
| **3.1~3.9.6** | 주요 모듈·기능과 실제 회귀가 존재한다. 다만 각 leaf의 전체 요구조건 수락을 모두 입증한 것은 아니다. 특히 39개 component는 DR 전수, ET, 개별 case, Y/O 실행, gate/CR의 공통 조건을 각각 닫아야 한다. |
| **4.1~4.11**, **5.3~5.9** | parser/loader/merge/grounding/query/export 등은 구현됐다. 영역별 복합 case 전체, 모든 추론 규칙의 독립 property oracle, 교차 OS 결정성·진단 비교는 개별 결과 연결이 필요하다. |
| **4.10 / 5.9 / 6.3** | valid IR에서 단일 Domain의 `default_domain` 생략과 YAML 자동 도출이 충돌한다. 임의 완화 없이 기준 판단 및 round-trip 회귀가 필요하다. |
| **7.2.1~7.2.14** | 1,968 case inventory와 영역별 테스트는 있으나 각 case의 절차·기대 결과 전부 구현/실행됐다는 판정은 없다. 미해결 필수 추적 연결 **1,630건은 미구현 기능 수나 미작성 테스트 수가 아니다**. 기존 증거를 먼저 재연결하고 실제 빠진 assertion을 추가해야 한다. |
| **7.4.3 / 7.2.13** | 최신 로컬 개발 pilot p95는 단일 daemon17.9188ms, 4-client57.5540ms, one-shot58.0074ms. 16-client193요청 중11timeout이 관찰됐다. 정식 sample/cache/reference 환경 측정, 계측·baseline 연결이 남는다. 개발 pilot 미달을 production release 측정 결과로 바꾸지 않는다. Reader5ms는 상세 조건에서 target과 mandatory requirement를 구분한다. |
| **1.1 / 1.2 / 1.3 / 2.1** | 실행 일정·자원 배정, 위임 결정 owner review, G0 결과/CR, 기준 충돌 종료. 진행 허용과 공식 판정 기록은 서로 다르다. |
| **8.1~8.4 / 2.6** | 과거 여섯 preset·query 미지원·M6 미래형, 예전 bundle 경로 등 현재 문서와 실제 구현의 불일치 정리. PHI099 기준 문구/검사 개선안의 판정도 남아 있다. |
| **9.1 / 6.1** | 최종 배포물과 source/build-input 일치는 검증됐다. 최종 후보의 양 플랫폼 완전 clean-build 증거와 Windows wrapper exit5의 전달 문제는 별도 마무리 대상이다. |
| **9.3 / 9.4** | 출시 gate는 green0/red3/missing17. 인수 문서는 있지만 출시 승인 조건은 미완료다. 보류 목록의 SBOM·attestation 명시 등 WBS와의 정합성도 정리해야 한다. |

## 외부 조건이 필요한 잔여

- **1.4, 3.8.x, 7.3.x:** 인증된 실제 Claude/Codex 버전에서 hook·approval·tool inventory·sandbox·compaction·MCP 등 G0 실측. fake-host 통과로 대신하지 않는다.
- **6.4, 7.1.4, 9.2:** 독립 배포 artifact, 실제 hosted workflow·runner 설정과 실행. 내부 job 미구현 부분은 먼저 구현할 수 있다.
- **7.4.2:** hosted sanitizer/장시간/7연속 nightly 결과. 현재 local20target corpus replay의 panic/hang 없음 결과는 이미 있다.
- **7.4.3:** 전용 reference 환경·정확한 warm/cold 예산·서로 다른 두 날짜의 baseline 비교.
- **7.5:** 실제 모델·인증·비용 한도. synthetic scorer test를 모델 평가 결과로 세지 않는다.
- **1.2:** 명세의 PROPOSED/충돌 항목에 대한 owner 판단. 감사 단계에서 임의 승인하지 않는다.

## 다시 만들 필요가 없는 것

이미 구현·검증된 공통 IR, YAML/ontology compile과 query, 실제 IPC bindings, native fake-host lifecycle, golden source-free 실행, 7개 preset 양 표기 검증, 현재 fuzz corpus replay, 최종 Windows/Linux bundle과 dependency patch/audit, coverage·미해결 사항을 기록하는 보고 체계는 보존한다. 과거 M0/M4/M5 문서의 미래형 문장만 보고 다시 미구현으로 세지 않는다.

npm/PyPI 게시·서명·SBOM·attestation, 추가 플랫폼, 범위 밖 외부 adapter, pack recognition/parameters, 혼합 표기법 등 WBS가 명시적으로 보류한 제품 범위는 이번 ‘안 한 필수 작업’에 포함하지 않는다. 설치 검증과 실제 package 게시도 구분한다.

## 권장 재개 순서

1. **확정된 제품 누락:** 5.1 vocabulary → 5.2 structural shapes → 5.10 FEP 네 방법. 각 단계에 원 요구사항별 독립 검증을 붙인다.
2. **공통 계약 결정·Reader:** default_domain/Reader 등 충돌·PROPOSED 항목의 적용 기준을 명시하고, 즉시 가능한 file-read 계측 및 조회 경로 회귀를 준비한다.
3. **전체 실행 job:** 6.2 parity와6.4 compatibility, 7.1.3 surface vector, 7.4.1 fault campaign을 구현하고 실제 결과를 수집한다.
4. **영역별 검증 종결:** 7.2의 기존 테스트·예상 결과·실행 증거를 한 case씩 연결하고, 실제 빠진 assertion만 추가한다. 39 ET·성능·평가 결과도 연결한다.
5. **환경·정식 판정 병행:** 실호스트/hosted/모델/장시간 조건을 확보할 때 해당 gate를 실행한다. 문서·CR·최종 빌드/출시 조건을 마지막으로 다시 대조한다.

이번 감사에서는 제품 코드나 원 WBS의 범위·완료 기준을 고치지 않았다. 새 감사 문서와 읽기 전용 FEP 확인 응답만 추가했다. 완료율은 산출하지 않는다. 항목 크기가 다르고 ‘부분 구현·미검증·외부 대기’를 임의 가중치로 합치면 오해를 만들기 때문이다.
