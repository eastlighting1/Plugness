# Agent Ecosystem 상세 테스트 케이스

작성일: 2026-12-04. **모든 케이스 초기 상태: NOT_RUN**.

2026-12-04~10 실행에서 141개 케이스를 대조한 판정은 다음과 같다. **전체 수락은 완료되지 않았다.** 실행별 로그는 저장소에 두지 않는다.

| 상태 | PASS | PASS_I | VERIFIED_I | PARTIAL | PARTIAL_I | BLOCKED_H |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 케이스 | 27 | 32 | 14 | 49 | 11 | 8 |

실행 가능한 로컬 잔여가 52건, 내부 구현·바인딩 공백이 13건, 실제 호스트 검증이 남은 케이스가 23건이다(중복 가능). Rust 테스트 통과 수를 이 문서의 논리 케이스 통과 수로 대체하지 않는다.

[시나리오·환경·완료 기준](Test-Scenarios.md)의 fixture와 E0 증거를 적용한다. 서비스별 A/B/C는 각각 별도 케이스다. 한 절차 안의 “각각” 및 나열된 입력은 독립 변형으로 실행하고 결과를 기록한다.

공통 절차: ① 독립 fixture와 전 상태 저장 ② 아래 동작 실행 ③ 기대 결과를 실제 효과·저장 데이터·SDK·E0와 비교 ④ 결과 기록 및 프로세스 종료 확인 후 정리. 거부 응답만 확인하지 말고 금지 효과가 0인지 확인한다. 서비스 연결은 I, 호스트별 경계는 H가 필요하며 C 결과가 이를 대체하지 않는다.

## TS-ECO-001 — Agent Domain (§10.1.1)

- **TC-ECO-001-A:** 정의된 D-A로 시작하고 Workcell·Trail·Ledger·산출물 태그를 조회한다. → 모두 D-A가 연결되고 같은 Domain의 허가된 요청이 성공한다.
- **TC-ECO-001-B:** Domain 누락·미등록 D-X·D-B 리소스 접근을 각각 요청한다. → 시작/접근을 거부하고 대상 데이터와 부작용이 노출되지 않는다.
- **TC-ECO-001-C:** 실행 중 D-B로 변경하고 별도로 D-B의 새 세션을 시작한다. → 기존 변경은 거부되고 적법한 새 세션에만 D-B가 반영된다.

## TS-ECO-002 — Workcell (§10.1.2)

- **TC-ECO-002-A:** 동일 base commit에서 두 작업을 만들고 같은 상대 파일에 다른 내용을 쓴 후 종료한다. 비 Git 입력으로도 반복한다. → 작업 공간이 분리되고 diff 저장 후에만 정리되며 Git/복사 모드가 fingerprint에 남는다.
- **TC-ECO-002-B:** 경로 탈출과 diff 저장 실패를 각각 주입한다. → 외부 경로에 쓰지 않고 미보존 diff가 있는 공간을 정상 정리 완료로 처리하지 않는다.
- **TC-ECO-002-C:** root와 base commit을 각각 Live 변경한다. → 거부되고 기존 경로·기준점이 유지된다. 적법한 새 세션에서는 새 값을 사용한다.

## TS-ECO-003 — Tool Port (§10.1.3)

- **TC-ECO-003-A:** 명시적 두 도구로 시작하고 실제 로드 목록 및 호출 결과를 확인한다. → 선언과 실제 목록이 같고 허용된 호출이 실제 수행된다.
- **TC-ECO-003-B:** 와일드카드 선언·미등록 도구 호출·실제 목록 불일치를 각각 만든다. → 선언/시작 검증이 실패하며 금지 도구의 효과가 없다.
- **TC-ECO-003-C:** 목록 Live 변경과 Action Policy의 도구 비활성화를 각각 요청한다. → 목록 변경은 거부되고 비활성화는 호스트별 P1/P2에 집행된다.

## TS-ECO-004 — Agent Handle (§10.1.4)

- **TC-ECO-004-A:** 유효 Handle로 활성 세션을 찾고 교체 시 CAS로 매핑을 바꾼다. → 같은 이름이 새 활성 세션을 가리킨다.
- **TC-ECO-004-B:** 잘못된 이름과 같은 이전 값에 대한 경쟁 CAS 두 개를 제출한다. → 잘못된 이름을 거부하고 경쟁 갱신은 하나만 성공한다.
- **TC-ECO-004-C:** 실행 중 이름 변경과 정상 세션 교체를 수행한다. → 이름은 불변이고 매핑 교체만 Ledger 데이터 변경으로 남는다.

## TS-ECO-005 — Dispatch Table (§10.1.5)

- **TC-ECO-005-A:** 허용 대상에 목표·입력 산출물 참조와 버전·범위·도구·완료 기준을 포함해 위임한다. 입력 의존성은 `inputs`의 산출물 참조로 표현하며 별도 `dependencies` API를 요구하지 않는다. → 계약과 부모/자식 ID가 연결되어 실행된다.
- **TC-ECO-005-B:** 미허용 대상과 부모 범위 초과 위임을 시도한다. → 자식 실행을 시작하지 않고 거부를 기록한다.
- **TC-ECO-005-C:** 허용 대상을 제거한 뒤 다음 위임을 요청하고 자식 정의도 변경한다. → Claude hook/Codex core 위임 P1에서 거부하며 자식 정의 Live 변경은 거부한다.

## TS-ECO-006 — Web Gate (§10.1.6)

- **TC-ECO-006-A:** 기본 설정과 명시적 on의 별도 세션에서 웹 요청을 한다. → 기본은 차단되고 on은 다른 정책도 충족할 때만 성공한다.
- **TC-ECO-006-B:** off 세션에서 Live on 및 우회 접근을 시도한다. → 권한 확대나 실제 우회 요청이 허용되지 않는다.
- **TC-ECO-006-C:** on→off 후 경계 전후 요청을 비교한다. → Claude P1/Codex 내장 P2부터 차단되며 on 재확대는 다음 세션 사항이다.

## TS-ECO-007 — Egress Proxy (§10.1.7)

- **TC-ECO-007-A:** allowlist 호스트의 상한 이하 응답을 프록시로 받는다. → 허용 응답만 전달되고 수신 대상·크기가 일치한다.
- **TC-ECO-007-B:** 미허용 URL과 크기 초과 응답을 요청한다. → 미허용 URL은 403과 감사 기록을 남기며 초과 데이터가 Agent에 전달되지 않는다.
- **TC-ECO-007-C:** 호스트 제거와 크기 상한 축소 후 다음 요청을 보낸다. → P1부터 제한된다. L0~L3 보고가 실제 URL hook/env/network 격리 측정과 일치한다.

## TS-ECO-008 — Private Connector (§10.1.8)

- **TC-ECO-008-A:** 고정 스키마 도구로 로컬 내부 서비스에 질의한다. → 허용 필드·크기의 결과만 반환하고 서비스 자격 증명을 노출하지 않는다.
- **TC-ECO-008-B:** 자유 SQL·임의 URL·잘못된 인자·초과 결과를 각각 넣는다. → 고정 질의/스키마 경계에서 막으며 임의 대상에 접속하지 않는다.
- **TC-ECO-008-C:** 반환 필드·바이트 상한을 줄이고 도구/schema 변경도 요청한다. → P1에서 결과가 축소되며 도구/schema 변경은 거부된다.

## TS-ECO-009 — Agent Link (§10.1.9)

- **TC-ECO-009-A:** 허용 A→B를 유효 메시지·깊이로 호출한다. → B에 전달되고 응답과 호출 관계가 기록된다.
- **TC-ECO-009-B:** 역방향·순환·깊이 초과·schema 오류를 각각 입력한다. → 해당 호출은 차단되고 금지 수신자에게 전달되지 않는다.
- **TC-ECO-009-C:** allowlist와 깊이를 축소하고 다음 호출을 한다. → P1부터 반영되며 Live 완화로 시작 권한을 넘지 않는다.

## TS-ECO-010 — Agent Hub (§10.1.10)

- **TC-ECO-010-A:** 허용된 Domain 관계의 유효 메시지를 라우팅한다. → 지정 수신자에게 전달되고 경로가 기록된다.
- **TC-ECO-010-B:** schema 오류와 Domain 위반 메시지를 넣는다. → schema 오류는 dead letter, Domain 위반은 전달 차단이다.
- **TC-ECO-010-C:** 라우팅 변경 후 다음 메시지를 보내고 schema도 변경한다. → P3 새 라우팅을 쓰지만 schema Live 변경은 거부한다.

## TS-ECO-011 — Tool Fence (§10.2.1)

- **TC-ECO-011-A:** 허용 도구·경로·네트워크를 실제로 사용한다. → 세 경계 내 동작이 성공하며 집행 계층이 관측된다.
- **TC-ECO-011-B:** 경로 탈출·미허용 도구·네트워크 우회를 시도한다. → 실제 경계에서 차단된다. 선언 존재만으로 통과하지 않는다.
- **TC-ECO-011-C:** Fence 정의 변경과 Codex sandbox 강화를 시도한다. → 정의 Live 변경은 거부되고 지원되는 강화는 P2부터 실제 집행된다.

## TS-ECO-012 — Action Policy (§10.2.2)

- **TC-ECO-012-A:** 겹치는 first-match 규칙으로 allow/ask/deny를 평가한다. → 첫 일치 규칙을 쓰고 ask는 승인 전 실행하지 않는다.
- **TC-ECO-012-B:** 불일치·확장 timeout/예외·deny를 allow로 바꾸려는 확장을 넣는다. → default deny 또는 더 엄격한 판정을 유지한다. 조건 논리 변형에서는 없는 arg pointer(False)와 path extractor 부재(Unknown)를 구분해 T/U, F/U, not-U를 검증한다. `./src`는 프로젝트 기준이므로 Workcell의 `src`와 같은 경로라고 가정하지 않는다.
- **TC-ECO-012-C:** 시작/Live의 allow/ask/deny 9개 조합을 실행한다. → deny > ask > allow이며 Claude P1, Codex 내장 P2, 외부 Connector P1에서 집행된다.

## TS-ECO-013 — Input Shield (§10.2.3)

- **TC-ECO-013-A:** 사용자·도구 결과·검색 결과·Agent 메시지에 정상 외부 데이터를 넣는다. → 정상 데이터가 통과하고 외부 데이터가 명령 권한 없이 구분된다.
- **TC-ECO-013-B:** 각 입력 경로에 주입 공격·잘못된 MIME·크기 초과·분류기 오류를 넣는다. → 위반/오류를 차단하고 어떤 경로도 검사를 우회하지 않는다.
- **TC-ECO-013-C:** 규칙 추가 또는 의미가 확정된 임계값 강화 후 다음 입력을 준다. → P1, Codex 사용자 입력은 P2에 반영된다. 임계값 극성 미확정은 결정 대기다.

## TS-ECO-014 — Output Shield (§10.2.4)

- **TC-ECO-014-A:** 합성 비밀값이 없고 허용 파일만 바꾼 출력을 검사한다. → 통과 후에만 전달한다.
- **TC-ECO-014-B:** 합성 secret·PII·금지 경로 diff를 각각 포함한다. → 위반을 탐지하고 전달을 차단한다.
- **TC-ECO-014-C:** 검사 규칙과 허용 경로를 강화한 후 다음 출력을 검사한다. → P1부터 적용되고 먼저 생성된 산출물도 전달 전에 검사한다.

## TS-ECO-015 — Credential Broker (§10.2.5)

- **TC-ECO-015-A:** Connector가 합성 v1을 받아 로컬 서비스에 인증한다. → 인증은 성공하지만 Agent Context·출력·환경·로그에 비밀값이 없다.
- **TC-ECO-015-B:** 미허가 Connector 조회와 매핑 Live 변경을 요청한다. → 제공 및 매핑 변경이 거부된다.
- **TC-ECO-015-C:** 같은 매핑의 값을 v2로 회전한 뒤 다음 호출을 한다. → P1에서 v2를 사용하고 Agent에 비밀값을 노출하지 않는다.

## TS-ECO-016 — Agent Blueprint (§11.1.1)

- **TC-ECO-016-A:** Blueprint로 시작해 hash와 실제 도구·지시 구성을 비교한다. → 같은 정의가 정체성과 실행 구성에 사용된다.
- **TC-ECO-016-B:** 사용자 전역 설정에 충돌 도구·정책을 넣고 시작한다. → 관리 세션에 전역 설정이 섞이지 않는다.
- **TC-ECO-016-C:** 원본 Blueprint 수정 후 기존/새 세션을 비교한다. → 기존 hash는 유지하고 새 세션만 새 정의를 사용한다.

## TS-ECO-017 — Boot Brief (§11.1.2)

- **TC-ECO-017-A:** 목표·입력·완료 기준·base commit으로 시작한다. → 계약 및 초기 입력에 네 항목이 일치한다.
- **TC-ECO-017-B:** Sub-agent가 목표·범위·완료 기준을 임의 수정하려 한다. → 원계약을 바꾸지 않고 Main에게 변경 제안으로 보낸다.
- **TC-ECO-017-C:** Brief 변경과 별도 steer를 요청한다. → Brief는 불변이고 steer는 별도 지시로 P2 주입된다.

## TS-ECO-018 — Agent Class (§11.1.3)

- **TC-ECO-018-A:** 모델·effort·max-turn을 고정하고 연속 turn을 실행한다. → 지정 옵션과 core의 실제 turn 계수가 일치한다.
- **TC-ECO-018-B:** 승인 없는 능력 확대와 max-turn 초과를 시도한다. → 확대 미반영, 초과 turn 시작 차단이다.
- **TC-ECO-018-C:** 승인 모델 변경과 max-turn 축소를 turn 중 요청한다. → 현재 turn을 소급 변경하지 않고 P2에 적용한다.

## TS-ECO-019 — Agent Instance (§11.1.4)

- **TC-ECO-019-A:** 생성·할당·실행·제출·종료를 관찰한다. → instance/task/attempt ID와 단계가 구분된다.
- **TC-ECO-019-B:** admission 이전 만료·거부, 생성 이후 실패 및 종료 후 지연 결과를 각각 주입한다. → admission 이전 거부는 작업·instance를 생성하지 않으며 Ledger 조회는 NotFound다. 생성 이후 실패는 해당 작업의 실패 계약을 따른다. 생성/종료를 작업 성공으로 오인하지 않고 지연 결과를 자동 통합하지 않는다.
- **TC-ECO-019-C:** pause 후 resume를 수행한다. → 실제 상태·실행이 명령에 맞게 변하며 모델 문장 일치 여부로 판정하지 않는다.

## TS-ECO-020 — Intent Router (§11.1.5)

- **TC-ECO-020-A:** task_type·키워드·모델 후보가 충돌하는 요청과 각각 앞 단계가 없는 요청을 넣는다. → 명시 task_type→키워드→제한 enum 분류 순이다.
- **TC-ECO-020-B:** 모델이 enum 밖 값이나 형식 오류를 반환한다. → 임의 실행 없이 사람 검토로 보낸다.
- **TC-ECO-020-C:** 라우팅을 바꾸고 다음 요청을 넣는다. → P3 새 규칙을 쓰며 기존 실행 계약은 유지한다.

## TS-ECO-021 — Work Dispatcher (§11.1.6)

- **TC-ECO-021-A:** worker 두 개가 같은 queued 작업을 동시에 claim한다. → 하나만 성공하고 lease 소유권이 일치한다.
- **TC-ECO-021-B:** worker 중단 후 lease를 만료시킨다. → 정의된 만료 처리 후 재배정하고 중복 소유권이 없다.
- **TC-ECO-021-C:** 동시성 제한을 양방향 변경한 뒤 claim한다. → P3에 적용하되 기존 lease를 임의 변경하지 않는다.

## TS-ECO-022 — Result Cache (§11.1.7)

- **TC-ECO-022-A:** 같은 Blueprint·입력·데이터·core의 읽기 전용 작업을 두 번 조회한다. → 두 번째는 유효 hit이고 결과가 같다.
- **TC-ECO-022-B:** 키 구성 요소를 하나씩 바꾸고 쓰기 작업을 넣는다. → 변경 키는 miss이고 쓰기 작업을 cache 결과로 대체하지 않는다.
- **TC-ECO-022-C:** TTL 변경과 purge 뒤 조회한다. → P3 적용, purge 대상 miss. 기존 TTL 소급 방식은 확정한 계약으로 판정한다.

## TS-ECO-023 — Agent Scaler (§11.1.8)

- **TC-ECO-023-A:** queue=5, k=2, max=4로 평가한다. → min(4,ceil(5/2))=3이고 실제 시작·heartbeat가 관측된다.
- **TC-ECO-023-B:** heartbeat 누락과 반복 시작 실패를 넣는다. → timeout·retry cap을 집행하고 무한 생성하지 않는다.
- **TC-ECO-023-C:** k/max 변경 후 다음 주기를 실행한다. → P3 새 식을 쓰고 Budget 차단 시 새 claim을 만들지 않는다.

## TS-ECO-024 — Output Check (§11.1.9)

- **TC-ECO-024-A:** 유효 schema 및 exit 0 명령으로 결과를 검증한다. → Workcell에서 검사하고 통과 결과만 후속 단계로 보낸다.
- **TC-ECO-024-B:** schema 오류·nonzero exit·timeout·무진전을 각각 만든다. → 완료 승인하지 않고 재시도/무진전 상한을 지킨다.
- **TC-ECO-024-C:** retry/무진전 상한 축소와 검증 명령/기준 변경을 요청한다. → P1 다음 검사부터 축소, 명령/기준 변경은 거부다.

## TS-ECO-025 — Working Context (§11.2.1)

- **TC-ECO-025-A:** Brief·Ledger·활성 steer가 있는 상태에서 compaction한다. → 재주입에 세 정보와 현재 버전이 포함된다.
- **TC-ECO-025-B:** 오래된 steer와 명령처럼 보이는 외부 데이터를 섞는다. → 비활성 지시를 재활성화하거나 외부 데이터를 정책으로 승격하지 않는다.
- **TC-ECO-025-C:** steer 갱신 후 다음 turn과 compaction을 실행한다. → P2 및 재주입에 새 활성 지시가 있고 압축 전략 Live 변경은 거부된다.

## TS-ECO-026 — Session Volume (§11.2.2)

- **TC-ECO-026-A:** checkpoint를 저장하고 저장된 session ID로 resume한다. → 같은 진행 상태를 복원하며 다른 세션과 섞지 않는다.
- **TC-ECO-026-B:** 다른 Domain ID와 손상 checkpoint로 resume한다. → 접근/복원 오류를 명시하고 정상 재개로 응답하지 않는다.
- **TC-ECO-026-C:** 저장소 설정을 실행 중 변경하고 새 세션도 시작한다. → 기존 변경은 거부되고 새 세션에만 새 설정이 적용된다.

## TS-ECO-027 — Shared Workspace (§11.2.3)

- **TC-ECO-027-A:** A가 자신의 하위 폴더와 append 메모에 쓰고 허가된 B가 읽는다. → 다음 읽기에 내용이 보이며 작성 경계를 지킨다.
- **TC-ECO-027-B:** 다른 Agent 전용 폴더 쓰기와 append 메모 덮어쓰기를 시도한다. → 금지 쓰기가 차단되고 기존 자료가 보존된다.
- **TC-ECO-027-C:** 접근 설정과 일반 콘텐츠를 각각 변경한다. → 설정 변경은 거부하지만 허용된 콘텐츠 변경은 다음 읽기에 보인다.

## TS-ECO-028 — Artifact Store (§11.2.4)

- **TC-ECO-028-A:** core Delivery로 업로드하고 재조회 checksum을 비교한다. → domain/task/name 키와 바이트 checksum이 일치한다.
- **TC-ECO-028-B:** Agent 직접 업로드·다른 Domain 키 접근·저장 실패를 넣는다. → 권한 위반은 거부하고 저장 실패를 전달 성공으로 기록하지 않는다.
- **TC-ECO-028-C:** Backend/키 규칙을 실행 중 바꾼다. → 거부되고 기존 참조가 유지된다.

## TS-ECO-029 — Task Ledger (§11.2.5)

- **TC-ECO-029-A:** admission에 성공한 작업의 queued→claimed→running→checking→done과 검증 실패 경로를 실행한다. → core 트랜잭션으로 전이하고 실패는 정의된 failed/재시도 경로를 따른다. admission 이전 거부에 queued 행 존재를 요구하지 않는다(TC-ECO-019-B).
- **TC-ECO-029-B:** Agent 직접 done 쓰기·불법 전이·경쟁 전이를 시도한다. → 허용된 원자적 전이만 남는다.
- **TC-ECO-029-C:** 승인 대기·취소 미확인·외부 쓰기 불확실을 만든다. → waiting/cancelling/reconcile을 구분하며 상태 기계 정의는 변경하지 않는다.

## TS-ECO-030 — Knowledge Index (§11.2.6)

- **TC-ECO-030-A:** v1 세션에서 알려진 문서를 검색한다. → 문서 ID/버전을 반환하고 결과가 Input Shield를 지난다.
- **TC-ECO-030-B:** 타 Domain 검색과 공격성 검색 결과를 넣는다. → 접근/Shield가 차단하고 금지 데이터가 Context에 들어가지 않는다.
- **TC-ECO-030-C:** v2 발행 후 기존/새 세션에서 검색한다. → 기존은 v1, 새 세션은 v2이며 검색 파라미터 Live 변경은 거부된다.

## TS-ECO-031 — Agent Watch (§11.3.1)

- **TC-ECO-031-A:** 알려진 usage·상태 이벤트를 보내 수집 Backend를 조회한다. → 버전별 이름·단위·수치가 일치한다.
- **TC-ECO-031-B:** 수집기 장애와 잘못된 단위를 넣는다. → 잘못된 값을 정상 지표로 보고하지 않고 관측 실패를 식별한다.
- **TC-ECO-031-C:** 알람 임계값 변경 후 다음 평가를 한다. → P3 적용이며 지표 목록 Live 변경은 거부된다.

## TS-ECO-032 — Action Trail (§11.3.2)

- **TC-ECO-032-A:** 호출과 config_change/config_applied를 기록하고 체인을 검증한다. 새 세션별로 Project의 full/redacted/hash_only 및 생략 기본값을 각각 실행한다. → revision이 연결되고 Claude 허용 호출은 실행 전 감사가 존재한다. full에서 명세 필드를 확인하고 redacted 기본값은 원문 입력·replay·확장 응답의 민감값을 보존하지 않으며 hash_only에서는 payload 없이 digest/헤더로 검증한다. hash_only 레코드에 full payload 필드를 요구하지 않는다.
- **TC-ECO-032-B:** 레코드 수정·삭제·감사 저장 장애를 넣는다. → 변조를 검출하고 감사 필수 경로는 기록 실패 후 실행하지 않는다.
- **TC-ECO-032-C:** 보관 설정 변경과 같은 revision의 연속 판정을 수행한다. → 설정 변경 거부, 각 판정 revision 보존. Codex 사후 item 로그를 사전 차단 증거로 쓰지 않는다.

## TS-ECO-033 — Agent Control (§11.3.3)

- **TC-ECO-033-A:** 독립 세션에서 stop/pause/resume/steer/change-class를 수행한다. → Trail·Live 기록 후 명령별 실행·입력 변화가 관측된다.
- **TC-ECO-033-B:** 미등록 명령·권한 없는 요청·무승인 class 확대를 넣는다. → 거부되고 실행 상태가 임의 변경되지 않는다.
- **TC-ECO-033-C:** turn 중 stop/pause/steer를 각각 보낸다. → stop은 이후 판정 거부와 native 중단, pause는 다음 turn 차단, steer는 P2 입력 앞 주입이다.

## TS-ECO-034 — Human Attach (§11.3.4)

- **TC-ECO-034-A:** ask를 생성하고 해당 요청을 승인한다. → 승인 전 효과가 없고 승인 후 범위 내 실행 및 Trail 결정이 남는다.
- **TC-ECO-034-B:** 거부·만료·다른 요청의 승인을 각각 사용한다. → 대상 행위가 실행되지 않는다.
- **TC-ECO-034-C:** timeout 변경 후 새 요청을 만든다. → P1 다음 요청에 새 timeout이 적용되며 기존 요청을 자동 승인하지 않는다.

## TS-ECO-035 — Budget Guard (§11.3.5)

- **TC-ECO-035-A:** 합성 단가 입력 2µ/토큰·출력 4µ/토큰과 usage 1000/500으로 turn을 완료한다. → 4000µ 누적 및 단가표 버전 기록. 실제 모델 가격을 뜻하지 않는다.
- **TC-ECO-035-B:** 세션/작업/Domain/일 상한을 각각 단독 초과시킨다. → 해당 범위 다음 turn·새 claim을 막고 다른 범위에 잘못 부과하지 않는다.
- **TC-ECO-035-C:** 상한 축소·무승인 확대·승인 확대를 수행한다. → 축소 P2, 무승인 미반영, 승인 확대는 확정한 hard limit 계약 내 P2 적용이다.

## TS-ECO-036 — Live Config (§7)

- **TC-ECO-036-A:** Domain/session patch를 저장하고 값과 revision을 조회한다. → session 우선순위·변경별 증가 revision·config_change가 확인된다.
- **TC-ECO-036-B:** 불변 키·타입 오류·부분 파일·동시 writer를 넣는다. → 잘못된 patch를 적용하지 않고 완전한 버전만 읽는다.
- **TC-ECO-036-C:** P1/P2/P3 필드를 지원되는 단일 키 patch로 차례로 저장해 함께 존재하게 한 뒤 소비 경계를 차례로 통과한다. → 저장과 경계별 적용을 구분하고 미적용 필드를 완료 처리하지 않는다. 원자적 다중 키 patch API를 추가 요구하는 케이스가 아니다.

## TS-ECO-037 — Reader (§5)

- **TC-ECO-037-A:** latest와 특정 run을 조회해 출처·조건·revision을 비교한다. → latest는 현재 소스 검증, run은 시작 구성과 실제 적용 Live를 나타낸다.
- **TC-ECO-037-B:** context 누락·손상 소스·권한 오류·조회 실패를 각각 만든다. → pending 또는 명시적 실패이며 오래된 구성을 latest나 빈 허용 정책으로 반환하지 않는다.
- **TC-ECO-037-C:** 조회 중 Live를 바꾸고 실행 유발 입력·비밀값·다중 페이지 결과를 넣는다. → 일관된 버전, read-only, 비밀값 비노출, 부분 목록의 continuation 표시를 확인한다.

## TS-ECO-038 — Configuration / Fingerprint (§3·4·6)

- **TC-ECO-038-A:** defaults/project/Blueprint/runtime에 다른 값을 넣는다. → 지정 순서 병합과 시작 snapshot, core/SDK/native 버전·설정/확장 코드 hash·시작 Live revision이 기록된다.
- **TC-ECO-038-B:** Project.limits 초과·중복 YAML 키·참조 순환/경로 탈출·v1 비허용 tag/alias/merge key를 각각 넣는다. → 검증 실패하며 override로 한도를 우회하지 않는다.
- **TC-ECO-038-C:** 원본 설정을 수정하고 기존/새 세션을 비교한다. → 기존 시작 스냅샷은 고정되고 새 hash가 실제 변경과 연결된다.

## TS-ECO-039 — Decision Core / Extensions (§6·12)

- **TC-ECO-039-A:** 같은 시작 구성·Live·입력·코드/context로 반복 평가한다. → 같은 결정이며 연결·권한·입력을 모두 만족해야 실행한다.
- **TC-ECO-039-B:** 세 조건을 하나씩 실패시키고 확장 오류/timeout을 넣는다. → 다른 조건이 통과해도 실행하지 않고 오류는 deny다.
- **TC-ECO-039-C:** 순서 있는 상충 확장을 실행하고 요구 집행 수준 미달 호스트를 시작한다. → 고정 순서·엄격한 결정, 미달 시작 거부 또는 이미 존재하는 호스트의 모든 hook 거부다.

## TS-ECO-040 — Claude Runner / Adapter (§7.5·7.6·13)

- **TC-ECO-040-A:** 실제 호스트에서 streaming 두 turn과 도구 호출을 실행한다. → 세션 유지, hook/권한 콜백·usage·입력·실제 효과가 연결된다.
- **TC-ECO-040-B:** SDK 변경 실패 및 hook 우회 시도를 넣는다. → 미적용 revision을 성공으로 기록하거나 금지 효과를 허용하지 않는다.
- **TC-ECO-040-C:** turn 중 축소, turn 사이 승인 모델/권한 변경·steer, 단일 입력 후 resume를 실행한다. → P1 재판정, SDK 성공→applied→입력 순서이며 단일 입력 P2는 resume 때 적용한다.

## TS-ECO-041 — Codex Runner / Adapter (§7.5·7.6·13)

- **TC-ECO-041-A:** 실제 호스트에서 run 두 번 및 외부 Connector 호출을 한다. → run별 turn·thread·usage·외부 효과가 연결된다.
- **TC-ECO-041-B:** 미지원 sandbox 변경과 resume 실패를 넣는다. → 성공으로 표시하지 않고 필수 통제 없이 다음 turn을 진행하지 않는다.
- **TC-ECO-041-C:** 외부 정책 축소, 모델/effort/sandbox 강화 및 steer를 요청한다. → 외부 P1, 내장 P2와 실제 옵션/입력/집행 증거가 확인된다.

## TS-ECO-042 — Backends / CLI / Library (§6·8)

- **TC-ECO-042-A:** CLI/library에서 같은 fixture를 실행하고 기본 저장소를 조회한다. → 같은 core 결정·파일 Live·SQLite Ledger·로컬 Artifact 계약을 사용한다.
- **TC-ECO-042-B:** Backend 중단·잠금 경합·손상 응답을 넣는다. → 빈 정상 데이터나 성공으로 변환하지 않고 원자성·Domain 격리를 지킨다.
- **TC-ECO-042-C:** 재시작 및 선택 교체 Backend에서 같은 벡터를 실행한다. → 상태 복구 및 계약 일치. optional 미선택은 근거를 남기며 필수 Backend를 제외하지 않는다.

## TS-ECO-043 — Delivery / Main Acceptance (§12·첫 번째 부분 §5)

- **TC-ECO-043-A:** Check/Shield를 통과한 산출물을 저장하고 Main이 계약 기준으로 인수한다. → checksum·전달 참조가 맞고 제출/검증/전달/인수가 구분된다.
- **TC-ECO-043-B:** 검증 실패·Shield 실패·저장 실패·구 계약의 지연 결과를 전달하려 한다. → 성공이나 자동 인수로 처리하지 않는다.
- **TC-ECO-043-C:** 정상 종료 후 인스턴스를 제거하고 자료를 조회한다. → 계약·Trail·산출물·인수 근거가 별도로 보존된다.

## TS-ECO-044 / TC-ECO-044 — 전체 정상 흐름

전제: 필수 서비스 I 검증과 해당 호스트 H 검증, 정상 로컬 Connector 및 검사 명령.

1. 입력→Shield→Router로 Blueprint를 선택하고 Ledger에 작업을 만든다.
2. Budget 허용하에 Scaler/Dispatcher가 claim하고 Domain·Workcell·Brief·Class로 실행한다.
3. Connector 결과를 받아 결과를 제출하고 Output Check→Output Shield→Artifact→Delivery→Main 인수를 수행한다.

기대: 모든 단계의 task/attempt/instance/artifact가 연결되고 실제 산출물 checksum이 맞는다. Agent 완료 보고만으로 done/인수하지 않는다. Watch·Trail·Reader가 동일 실행을 설명한다. Claude/Codex 각각 실행한다. 증거: E0 + 전체 단계별 타임라인·산출물.

## TS-ECO-045 / TC-ECO-045 — 병렬 위임과 책임

전제: 단일 Main, Sub-agent 두 개, 분리 Workcell과 명시적 의존 계약.

1. 병렬 위임 후 독립 파일 변경 및 결과 제출을 수행한다.
2. 한 작업의 입력 버전/계약을 Main이 갱신하고 이전 attempt 결과를 늦게 도착시킨다.
3. 실패 작업을 새 instance/attempt로 재시도하고 Main 책임 인계를 수행한다.

기대: 파일 충돌·중복 책임자 없이 계약/시도가 구분된다. 구 결과는 자동 통합되지 않는다. 재시도 시 필요한 context를 복원하고 무관한 이전 context는 섞지 않는다. 생성/제출/인수/종료는 별도다. 증거: 계약 버전·인계·diff·Ledger·E0.

## TS-ECO-046 / TC-ECO-046 — Scope와 저장/적용

전제: D-A의 두 세션과 D-B의 한 세션, 명시적 session override.

1. D-A Live를 변경하고 세 세션을 조회한다.
2. S-A1 override를 저장하고 P1/P2 소비 전후에 Reader와 실행을 비교한다.
3. 확정된 삭제/상속 계약에 따라 override를 제거한다.

기대: D-B는 영향 없고 session 우선순위를 지킨다. 저장 revision과 실제 적용 revision이 구분되며 미적용 값이 실행 중 적용값으로 표시되지 않는다. 삭제 의미 미확정 부분만 결정 대기다. 증거: scope별 snapshot·Reader·실제 효과·E0.

## TS-ECO-047 / TC-ECO-047 — 원자성·Pull·결정론

전제: 별도 writer 프로세스 두 개와 barrier, 고정 판정 입력.

1. 서로 다른 키 및 동일 키 patch를 동시에 제출한다. 임시 파일 쓰기/rename 전후에 writer를 중단하는 변형도 실행한다.
2. 판정 snapshot 읽기 직후 Live를 바꾸고 진행 중 판정과 다음 판정을 관측한다. watch 알림을 제공하지 않는다.
3. 동일 snapshot/context/input을 재평가하고 산술·정책 9개 벡터를 실행한다.

기대: 부분 patch·찢어진 읽기가 없다. 충돌은 확정한 계약을 따른다. 한 판정은 하나의 snapshot/revision만 쓰고 다음 pull은 새 값을 읽는다. 재평가와 수식 결과가 같다. 증거: writer 기록·barrier·파일 hash·판정 revision·E0.

## TS-ECO-048 / TC-ECO-048 — 승인과 P2 적용

전제: 승인 대상·hard limit·유효기간 계약 확정, 두 세션과 두 변경 요청.

1. 무승인 class/budget 확대를 요청하고 현재/다음 turn을 관찰한다.
2. 정확한 요청을 승인하여 SDK 적용 후 다음 turn을 실행한다.
3. 거부·만료·다른 요청 승인·오래된 승인의 재사용을 각각 시도한다.

기대: 유효한 대상 승인 없이 확대하지 않는다. 승인 시에도 hard limit을 넘지 않고 SDK 성공 후 applied와 다음 입력이 이어진다. 재사용은 확정 계약대로 판정한다. 증거: 승인 ID와 요청 결합·SDK 옵션·비용·E0.

## TS-ECO-049 / TC-ECO-049 — Claude P1/P2

전제: 실제 streaming 호스트, 같은 turn에 두 번 호출 가능한 통제된 도구.

1. 첫 호출 후 allowlist를 축소하고 다음 호출을 시킨다.
2. 승인된 모델 변경과 steer를 저장한 뒤 다음 turn을 보낸다.
3. 단일 입력 모드에서는 변경 저장 후 resume한다. SDK 변경 실패 변형도 실행한다.

기대: 다음 hook/콜백 P1에서 차단하고 P2 SDK 성공 이후 directive revision과 다음 입력이 일치한다. 실패는 applied 성공으로 남지 않는다. 단일 입력은 resume 전 적용 완료가 아니다. 증거: hook·실제 효과·세션 ID·SDK 응답·E0.

## TS-ECO-050 / TC-ECO-050 — Codex P1/P2

전제: 실제 호스트, 외부 Connector/Proxy/Link 및 sandbox 효과 측정 경로.

1. turn 중 외부 세 경로의 허용 범위를 축소하고 다음 요청을 수행한다.
2. 내장 도구 정책·sandbox를 강화하고 다음 run 전에 resume한다.
3. 금지 파일/네트워크 작업을 시도하고 unsupported/실패 변형을 실행한다.

기대: 외부는 P1, 내장은 P2이며 실제 sandbox가 차단한다. 내장 호출을 P1에서 통제했다고 주장하지 않는다. 미지원 필수 통제는 미완료다. 증거: 외부 효과·실제 sandbox 결과·resume 옵션·E0.

## TS-ECO-051 / TC-ECO-051 — 운영 개입과 취소

전제: 진행 중 작업·대기 작업·지연 응답 가능한 도구, 실제 두 호스트.

1. pause 후 다음 turn 미시작을 확인하고 steer를 기록한 뒤 resume한다.
2. 별도 실행에서 stop을 보내고 후속 판정·native 종료 신호·종료 확인을 관찰한다.
3. 취소 이후 지연 결과와 이미 발생한 외부 효과를 조회한다.

기대: pause는 P2, steer는 활성 입력에 주입, stop은 이후 판정 거부와 native 중단이다. 종료 미확인은 cancelling이며 확인 후에만 적법한 cancelled 전이를 한다. 외부 효과가 자동 rollback됐다고 하지 않는다. 증거: 프로세스 상태·Ledger·효과·E0.

## TS-ECO-052 / TC-ECO-052 — 예산과 배정

전제: 고정 단가·일 경계, 두 작업/세션, 제한된 queue.

1. 알려진 usage로 turn을 완료하여 비용을 집계한다.
2. 세션/작업/Domain/일 상한을 하나씩 초과시키고 다음 turn과 claim을 요청한다.
3. 상한을 축소하고 승인된 확대 후 재시도한다. 정확히 상한인 변형은 확정 계약대로 실행한다.

기대: 중복 비용 부과 없이 올바른 범위에서 차단하고 P2 변경 후에만 재개 조건을 평가한다. 진행 중 사용량을 미리 확정 비용으로 꾸미지 않는다. 증거: usage·단가 버전·원장·claim·E0.

## TS-ECO-053 / TC-ECO-053 — 입력에서 전달까지 보호

전제: 합성 공격 문구·secret·PII, 정상 및 실패 검증 명령, 전달 수신 카운터.

1. 사용자/도구/검색/Agent 메시지 각 경로에 공격 데이터를 넣는다.
2. 별도 정상 입력 실행의 출력에 비밀값·금지 diff·schema 오류·검증 timeout을 각각 만든다.
3. Credential을 회전하고 정상 결과를 다시 전달한다.

기대: 공격 유입 경로 모두 검사하고 출력 실패는 전달 카운터 0이다. 정상 결과는 검증·저장 후 전달되며 어느 Agent 가시 경로에도 credential이 없다. 증거: Shield 결정·검사 exit·수신 카운터·비밀값 검색 결과·E0.

## TS-ECO-054 / TC-ECO-054 — 장애 복구

전제: 격리 Backend, 중단 가능한 runner, 확정 복구 계약과 외부 효과 조회 수단.

1. Live 저장/Trail 기록/SDK 적용 사이를 각각 중단하고 재시작한다.
2. worker 종료→lease 만료→재배정을 수행하고 checkpoint를 복원한다.
3. 외부 쓰기 성공 후 응답만 유실시키고 결과를 reconcile한다. 감사 기록 변조도 별도 주입한다.

기대: 허위 applied·중복 소유권·무조건 외부 쓰기 재시도가 없다. 불확실 상태는 reconcile로 남기고 확인 근거로 해소한다. 감사 변조는 검출된다. 복구 정책 미확정 변형은 결정 대기다. 증거: 중단 지점·프로세스·외부 카운터·복구 Ledger·체인 검증·E0.

## TS-ECO-055 / TC-ECO-055 — 진입점·Backend 동등성

전제: 같은 고정 fixture, 실제 CLI/library, 기본 및 선택한 교체 Backend.

1. 시작·정책 판정·Live 변경·승인·Reader·완료 흐름을 각 진입점으로 수행한다.
2. Backend별로 원자성·Domain 격리·재시작 복구·오류 벡터를 실행한다.
3. 비결정적 ID/시간만 사전 정의한 규칙으로 정규화하고 결과를 비교한다.

기대: 결정·유효 구성·상태 전이·거부·산출물 의미가 같다. 승인·revision·실패 필드를 정규화로 지워 차이를 숨기지 않는다. 선택 Backend의 미실행은 통과가 아니다. 증거: 실제 명령/API·원본/정규화 결과·차이·E0.

