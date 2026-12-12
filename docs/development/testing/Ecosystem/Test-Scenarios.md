# Agent Ecosystem 테스트 시나리오

작성일: 2026-12-04. 상태: 전체 수락 미완료. 판정 요약은 [테스트 케이스](Test-Cases.md)에 있다.

## 1. 목적과 기준

[agent-ecosystem.md](../../../reference/agent-ecosystem.md)의 **모든 서비스가 개별적으로 정상 작동하며 서로 연결해서도 정상 작동하는지** 확인한다. 배포 폴더 안의 [기준 문서 스냅샷](../../../reference/README.md)을 사용한다. 첨부한 실행 중 구성 변경 모델을 집중 검증하되 Live Config만으로 범위를 제한하지 않는다. 아래 §번호는 별도 표시가 없으면 두 번째 부분인 Plug-and-Play Harness 절이다.

범위는 §10~11의 구성 요소 **35개 전부**, 공통 실행 경로 **8개**, 통합 시나리오 **12개**다. 총 **55개 시나리오, 141개 논리 케이스**이며 상세는 [Test-Cases.md](Test-Cases.md)에 있다. 서비스별 A/B/C는 각각 독립 케이스다. 케이스 안에 열거한 입력·환경 변형도 각각 실행 결과를 남긴다. 이 개수를 모든 가능한 입력 조합 또는 전체 WBS 요구조건에 대한 완전성 증명으로 사용하지 않는다.

본 문서는 실행 계획이다. 현재 구현 여부, 실제 SDK 기능 지원 또는 테스트 통과를 선언하지 않는다. 원문의 개념 예시 명령/API는 현재 제품에서 실행 가능한 명령으로 가정하지 않는다. 기존 WBS 테스트 목록과 이 캠페인의 결과는 별도로 관리한다.

## 2. 전체 완료 조건

- 35개 구성 요소와 8개 공통 경로의 정상·실패·변경 케이스, 통합 12개가 적용 환경에서 모두 PASS여야 한다.
- 정상 판정에는 실제 입력→서비스 처리→저장 결과/외부 효과를 확인하는 증거가 필요하다. 기동 성공, mock 응답, Reader 표시, 로그 한 줄만으로 정상 판정하지 않는다.
- 코어 테스트는 실제 서비스 연결을 대체하지 않는다. 실제 Claude와 Codex의 SDK/native 실행을 각각 검증한다.
- 필수 기능이 미구현 또는 잘못 작동하면 FAIL, 계정·인증·설치 등 실행 전제가 없어 실행하지 못하면 BLOCKED다. 둘 다 전체 완료가 아니다.
- N/A는 선택하지 않은 교체 Backend 등 선택 기능에만 근거와 함께 사용한다. 필수 서비스를 N/A로 제외하지 않는다.
- 판정 기준 미확정은 해당 변형을 BLOCKED-DECISION으로 남긴다. 기준을 임의로 완화해 PASS로 만들지 않는다.
- 요구 문서에 없는 성능 SLA를 임의로 합격선으로 삼지 않는다. 설정한 timeout·크기·횟수 제한은 고정 fixture로 확인한다.

## 3. 환경·실행 바인딩

| 항목 | 준비 및 기록 |
| --- | --- |
| 실제 진입점 | core commit/hash, CLI 명령과 인자, library 함수, Live 키/스키마, 서비스 endpoint를 기록한다. 논리 절차를 실제 호출에 매핑한다. |
| 실행 환경 | OS, SDK/native 버전·바이너리 hash, 모델, sandbox, 지원 기능, Backend와 요구 집행 수준을 고정한다. |
| Domain/ID | D-A와 D-B, D-A의 S-A1/S-A2 및 D-B의 S-B1. task/instance/attempt/artifact ID를 구분한다. |
| 기준 상태 | 시작 스냅샷 S0, Blueprint, Brief, base commit, 인덱스 v1, 합성 credential v1/v2, 고정 단가표. |
| 로컬 서비스 | HTTP/MCP/메시지 수신기와 효과 카운터. 실제 수신 대상·횟수·바이트·인증 버전으로 허용/차단을 확인한다. |
| 경계 제어 | 판정 읽기 전/후, SDK 적용 전/성공 후, 다음 입력 전, 다음 주기 전에 barrier를 둔다. sleep만으로 경합 시점을 추측하지 않는다. |
| 실패 주입 | 격리된 Backend 장애·파일 손상·잠금 경합·SDK 오류·합성 timeout. 각 변형 후 초기 상태로 복원한다. |
| 공통 증거 E0 | 입력, S0 hash, 저장 revision, 경계별 적용 revision, 판정 사용 revision, Trail 순서, SDK 확인, 실제 효과, Ledger 전후 상태. |

실행 수준을 구분한다.

- **C**: 순수 코어와 결정론적 test double. 산술·상태 전이·fault 재현에 사용한다.
- **I**: 실제 로컬 프로세스·파일·DB·Connector·Proxy 등의 연결. 서비스별 기능 검증에 필요하다.
- **H**: 실제 고정 버전 Claude/Codex 호스트. 도구 목록, hook, sandbox, resume, 입력 주입, usage 등의 통합 검증에 필요하다.

C/I/H는 서로 다른 결과다. 서비스의 실제 연결은 I, 호스트 경계는 H까지 통과해야 한다. CLI/library는 같은 fixture로 공통 계약을 비교한다. 납품 대상으로 선택한 교체 Backend도 동일 계약을 실행한다. 기본 파일 Live·SQLite Ledger·로컬 Artifact는 필수다. 호스트와 무관한 순수 기능을 양쪽 호스트에서 불필요하게 중복 실행할 필요는 없지만, 연결 경로의 증거는 각각 필요하다.

실제 외부 서비스 주소·인증·모델 사용 비용이 필요한 실행은 별도 실행 환경을 준비한 뒤 수행한다. 로컬 모의 서버의 통과를 운영 서비스 연동 통과로 표시하지 않는다.

## 4. Live Config 공통 판정

| 등급/경계 | 필수 확인 |
| --- | --- |
| 불변 / P4 | 실행 중 거부, 기존 정체성 유지, 적법한 새 세션에서 변경 반영 |
| 축소만 | 집합은 시작∩Live, 상한 min, 하한 max, 정책은 deny > ask > allow |
| 자유 | 보안 경계를 바꾸지 않는 값만 양방향 변경 |
| 승인 | 확대 전에 해당 대상과 변경에 대한 유효 승인 증거 필요 |
| P1 | 다음 판정/요청/검사부터 반영. 이미 진행 중인 판정에는 snapshot 혼합 금지 |
| P2 | SDK 적용 성공 → config_applied → 다음 입력/turn 순서 |
| P3 | 다음 메시지/claim/조회/평가에 반영. 기존 lease와 새 배정 구분 |
| 저장/적용 | config_change는 저장 증거다. 적용에는 경계별 확인과 실제 효과가 필요하다. |

산술 벡터: 시작 {a,b}, Live {b,c} → {b}; 상한 100/60→60, 100/140→100; 하한 5/8→8, 5/2→5. 정책은 allow/ask/deny 3×3 조합 전부 실행한다. 같은 판정 재현에는 Live revision뿐 아니라 시작 스냅샷·코드·입력·평가 context도 같아야 한다.

Claude는 hook/권한 콜백에서 P1을 확인한다. Codex 내장 도구는 원문 계약상 P2이며 외부 Connector/Proxy/Link는 P1이다. 실제 고정 버전이 필요한 기능을 제공하지 않으면 지원 공백을 기록하고 해당 필수 검증을 완료로 처리하지 않는다.

## 5. 서비스별 시나리오·추적표

각 TS-ECO-nnn은 TC-ECO-nnn-A(정상), B(실패·경계), C(변경·수명주기)에 연결된다.

| 번호 | 서비스 | 근거 |
| --- | --- | --- |
| 001 | Agent Domain | §10.1.1 |
| 002 | Workcell | §10.1.2 |
| 003 | Tool Port | §10.1.3 |
| 004 | Agent Handle | §10.1.4 |
| 005 | Dispatch Table | §10.1.5 |
| 006 | Web Gate | §10.1.6 |
| 007 | Egress Proxy | §10.1.7 |
| 008 | Private Connector | §10.1.8 |
| 009 | Agent Link | §10.1.9 |
| 010 | Agent Hub | §10.1.10 |
| 011 | Tool Fence | §10.2.1 |
| 012 | Action Policy | §10.2.2 |
| 013 | Input Shield | §10.2.3 |
| 014 | Output Shield | §10.2.4 |
| 015 | Credential Broker | §10.2.5 |
| 016 | Agent Blueprint | §11.1.1 |
| 017 | Boot Brief | §11.1.2 |
| 018 | Agent Class | §11.1.3 |
| 019 | Agent Instance | §11.1.4 |
| 020 | Intent Router | §11.1.5 |
| 021 | Work Dispatcher | §11.1.6 |
| 022 | Result Cache | §11.1.7 |
| 023 | Agent Scaler | §11.1.8 |
| 024 | Output Check | §11.1.9 |
| 025 | Working Context | §11.2.1 |
| 026 | Session Volume | §11.2.2 |
| 027 | Shared Workspace | §11.2.3 |
| 028 | Artifact Store | §11.2.4 |
| 029 | Task Ledger | §11.2.5 |
| 030 | Knowledge Index | §11.2.6 |
| 031 | Agent Watch | §11.3.1 |
| 032 | Action Trail | §11.3.2 |
| 033 | Agent Control | §11.3.3 |
| 034 | Human Attach | §11.3.4 |
| 035 | Budget Guard | §11.3.5 |
| 036 | Live Config | §7 |
| 037 | Reader | §5 |
| 038 | Configuration / Fingerprint | §3·4·6 D7/D8 |
| 039 | Decision Core / Extensions | §6 D1~D11·12 |
| 040 | Claude Runner / Adapter | §7.5·7.6·13 |
| 041 | Codex Runner / Adapter | §7.5·7.6·13 |
| 042 | Backends / CLI / Library | §6 D10·8 |
| 043 | Delivery / Main Acceptance | §12·첫 번째 부분 §5 |

## 6. 통합 시나리오

각 행은 동일 번호의 TC-ECO-nnn 하나에 연결된다.

| 시나리오 | 연결 범위와 목적 |
| --- | --- |
| TS-ECO-044 | 요청→Router→Ledger→Dispatcher/Scaler→Agent→검증→전달→Main 인수 |
| TS-ECO-045 | 여러 Sub-agent 병렬 작업, 단일 Main 책임, 변경된 계약의 지연 결과 |
| TS-ECO-046 | Domain/session Live 우선순위와 저장·적용·Reader 일치 |
| TS-ECO-047 | 동시 writer·원자적 파일 교체·단일 판정 snapshot |
| TS-ECO-048 | 승인→class/budget 확대→P2 SDK 적용 및 거부·만료 |
| TS-ECO-049 | Claude 동일 turn 내 정책 축소와 다음 turn 변경 |
| TS-ECO-050 | Codex 외부 P1·내장 P2와 sandbox 실제 집행 |
| TS-ECO-051 | pause/steer/stop과 종료 확인·지연 응답·취소 상태 |
| TS-ECO-052 | 사용량→비용→상한 초과→turn/claim 차단 |
| TS-ECO-053 | 입력 오염·비밀값·출력 검증 실패의 전달 차단 |
| TS-ECO-054 | 장애/재시작, lease, 불확실 외부 쓰기, 복구 및 감사 |
| TS-ECO-055 | CLI/library 및 선택 Backend 간 같은 계약·결과 |

§9·12의 14개 Harness 영역은 모두 위 구성 요소에 연결된다. Instruction(016/017/025), Context(017/025/026), Memory(026/027/029), Retrieval(022/028/030), Runtime(018/019/040/041), Tooling(003/006/008), Orchestration(005/009/010/020/021/023/029), Guardrails(006/007/013/014), Validation(013/024), Access Control(001/008/011/012/015), Resource Control(002/018/022/023/035), Observability(031/032), I/O & Delivery(003/004/028/043), Configuration & Control Plane(016/033/034/036/038)를 포함한다.

## 7. 실행 전에 확정할 판정 사항

| 쟁점 | 확정할 내용 / 확정 전에도 검사할 불변 조건 |
| --- | --- |
| revision 범위 | Domain/session별 번호 또는 합성 revision 표현. 서로 다른 scope 숫자를 단순 비교하지 않는다. |
| 축소 후 재확대 | 시작∩Live 수식과 “더 엄격하게만” 문구 사이에서 과거 축소를 고정하는지 확정. 시작 권한 초과 금지는 항상 검사한다. |
| 승인 확대 | 시작 상한과 승인 예외의 관계, hard Project.limits, 승인 대상·유효기간·재사용 범위. 무승인 확대 금지는 항상 검사한다. |
| 임계값 극성 | 어떤 값이 실제로 더 엄격한지 결정한다. 분류 점수의 숫자 증가를 무조건 강화로 보지 않는다. |
| 동일 키 경합/삭제 | 충돌 해결·CAS 계약 및 session override 삭제 시 상속 규칙. 부분 patch 노출 금지는 항상 검사한다. |
| SDK 부분 적용 실패 | rollback/재시도/중단 규칙. 미완료 변경을 applied 성공으로 기록하지 않는다. |
| Live/Trail crash 경계 | 저장과 감사 중간 중단 시 복구 규칙. 감사 없는 적용을 정상 성공으로 처리하지 않는다. |
| Budget 경계 | 상한과 정확히 같을 때, 반올림·단가 변경·일 경계 시간대. 명백한 초과 차단은 검사한다. |
| Cache TTL | 기존 항목에 TTL 변경을 소급하는지 결정. purge 후 hit 금지는 검사한다. |
| stop 후 resume | 중단 세션 재개 허용 조건. pause/resume와 혼동하거나 완료되지 않은 종료를 확정 종료로 표시하지 않는다. |
| native 지원 | 고정 SDK의 실제 메서드·도구 목록 조회·sandbox 기능. 없으면 필요한 통합 결과는 미완료다. |

## 8. 실행 순서와 자원 관리

1. 바인딩표·fixture·판정 쟁점을 확인하고 서비스 목록의 누락을 점검한다.
2. C 수준에서 산술·상태 전이·거부·오류 경로를 실행한다.
3. I 수준에서 43개 서비스/공통 경로 A/B/C를 실행한다.
4. 실제 Claude·Codex에서 각 경계 및 호스트 관련 케이스를 실행한다.
5. 통합 044~055를 실행하고 실패 원인을 서비스별 결과와 연결한다.
6. 요구사항→케이스→환경별 실행 증거를 대조하여 전체 완료를 판정한다.

실행에서는 기존 바이너리를 우선 사용하고 필요한 변경이 있을 때만 빌드한다. 행렬은 케이스별 제한 시간을 적용하고 중간 결과를 보존한다. 첫 실패가 나머지 케이스의 실행을 막지 않도록 고유 케이스 ID별 결과를 집계한다.

### 별도 실행 테스트와 fixture 전제

- `#[ignore]`는 합격 또는 불필요함을 뜻하지 않는다. 부모가 환경을 준비해 호출하는 subprocess helper는 부모 증거에 연결하고 단독 실행 대상에서 제외한다. 물리 IPC, loopback, junction, 네트워크 격리, bundle 데모, golden 복원, 성능 측정은 전제를 준비한 뒤 명시적으로 실행한다.
- Windows private Home은 보호된 일반 절대 경로를 사용한다. fixture의 `\\?\` 경로 표기를 일반 드라이브 경로로 변환하더라도 제품의 ACL·reparse 검증은 우회하지 않는다. 합성 clock을 사용하는 SDK 검증은 해당 clock이 있는 Home의 실제 daemon에 연결한다.
- `PLUGNESS_TEST_CODEX_EXE`는 실제 Codex 설치 경로가 아니라 Cargo가 출력한 `plugness-test-codex` fixture 실행 파일이어야 한다. 실행할 테스트 파일도 Cargo의 `compiler-artifact.executable`로 찾는다. feature 변경 전의 hash 이름을 재사용하지 않는다. 실제 공급사 검증은 별도의 H 경로로 기록한다.
- 동시 hook fixture 서버는 여러 실제 IPC 연결을 처리해야 한다. 인증·Session·dispatch를 대체하는 가짜 성공 응답으로 동시성 검증을 통과시키지 않는다.
- 네트워크 격리는 동일 endpoint가 격리 전후 대조군에서 연결되고 격리된 실제 frontend에서는 차단되는지 확인한다. 서버 미기동이나 연결 거부만으로 격리 성공을 판정하지 않는다.
- 성능 sampler는 16-client 측정 뒤 여분 연결을 닫고 one-shot을 측정한다. 최대 16개 연결을 유지한 채 17번째 연결을 요구하는 것은 잘못된 측정 조건이다. 측정 함수의 종료 성공, timeout 수, 지연 목표 충족은 각각 기록하며 로컬 pilot을 release 성능 인증으로 승격하지 않는다.

임시 데이터는 `Implement/Test/.runs/<run-id>/`에 모은다. 실행 전 가용 디스크와 예상 생성량·상한을 기록하고 상한을 넘으면 중단한다. `.we-*`, `.wg-*`, `.fault-*` 등을 프로젝트 루트에 흩어놓지 않는다. 실패 증거는 선별 보존하고, 프로세스 종료 확인 후 임시 Workcell·캐시를 정리한다. 기록·산출물 보존 검증 전에 이를 지우지 않는다.

## 9. 결과 기록 형식

```text
run_id / case_id / variant_id:
status: NOT_RUN | PASS | FAIL | BLOCKED | BLOCKED-DECISION | N/A
level / OS / host / SDK / core / Backend:
actual command or API / fixture / preconditions:
start snapshot / stored revision / applied revision / decision revision:
expected / actual:
effect counter / Ledger / SDK acknowledgment / Trail / artifact checksum:
evidence paths / defect ID / missing prerequisite or decision:
cleanup result / retained evidence / disk usage:
```

전체 보고서는 35개 구성 요소와 8개 공통 경로별 A/B/C 상태, 두 호스트 결과, 12개 통합 결과를 보여준다. 미실행·실패·차단이 하나라도 필수 범위에 남으면 “모든 서비스 정상 작동”이라고 결론 내리지 않는다.
