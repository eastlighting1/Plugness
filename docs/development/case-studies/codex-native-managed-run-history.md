# Codex Native factory로 HC01 하네스 실행하기

2026-12-11 기준 구현·관측 기록이다. **Native factory와 인증 gateway를 연결했고, 현재 Codex의 시작 자격 확인 및 실제 Core Check는 통과했다. 전체 관리 실행의 최종 성공 판정은 아직 대기 중이다.** 이 문서의 단계별 통과를 전체 하네스 성공으로 합산하지 않는다.

## 만들려는 하네스

[HC01](hc01-code-harness.md)의 개발자는 Codex에게 `src/totals.py`의 배송비 계산 결함을 고치게 하려 한다. 배송비는 상품 수량만큼 반복해서 더하면 안 된다. 프로젝트 원본에서 곧바로 작업하지 않고 `app` Domain의 Workcell에서 수행하며, 기존 회귀 검사 3개로 결과를 판정한다.

프로젝트는 `gpt-6.2-sol`, effort `low`, 최대 6 turn을 선언한다. Blueprint의 저작 도구는 `Read`와 `apply_patch`, Fence는 `fs: workcell`, `shell: off`, `net: off`다. 모델이 셸로 검사를 실행하는 방식이 아니라 Core가 등록된 Check를 별도 실행한다. 테스트나 Fence를 완화하여 성공시키는 실험이 아니다.

## 연결한 실행 경로

1. 공개 `run`이 프로젝트·Brief·Blueprint를 읽고 설치된 Codex의 실행 파일과 manifest identity를 확인한다. 특정 Codex 버전 하나를 영구 허용 목록으로 고정하지 않는다.
2. [Native factory](../../../crates/plugness-core/src/codex_native_factory.rs)가 이번 구성의 요구 수준과 지원 도구를 대조한다. 검증하지 않은 양의 집행 수준은 manifest 선언만으로 인정하지 않는다.
3. [임시 홈](../../../crates/plugness-core/src/codex_native_home.rs)은 시스템 임시 디렉터리 아래에 무작위 이름의 소유자 전용 디렉터리를 만든다. 기존 계정 인증의 한 snapshot을 복사하며 원래 인증·설정을 수정하지 않는다.
4. [인증 gateway](../../../crates/plugness-core/src/codex_native_gateway.rs)는 loopback에서 해당 인증을 확인한다. 모델 요청을 전달하지 않는 시작 단계에서 Codex가 실제 제출한 model·effort·도구 정의를 관측한다. 필요한 서비스 metadata 요청과 모델 요청의 전달 횟수는 별도로 기록한다.
5. [runtime](../../../crates/plugness-core/src/codex_native_runtime.rs)이 실제 `initialize`, `thread/start`, 도구 목록을 검증한다. 저작 도구 `Read`와 `apply_patch`만 Core 권한 경로로 연결한다. `request_user_input`은 Codex 프로토콜 제어이며 파일·서비스 권한이 아니다. 이 항목도 transport inventory hash에는 포함하고, 지원하지 않는 제어 요청은 거부한다.
6. factory가 구성 적용을 완료하면 새 홈·gateway를 가진 실제 세션을 시작한다. [Core 서비스 adapter](../../../crates/plugness-core/src/codex_service_tools.rs)는 기존 MCP의 스키마·역할·세션 인증 Gate를 재사용하며 서비스를 Codex dynamic tools로 등록한다. Codex에 MCP 서버를 등록하면 자동 추가되는 리소스 보조 도구는 노출하지 않는다. 파일 도구와 서비스 도구를 포함한 전체 inventory가 정확히 일치해야 gateway를 활성화한다. 시작 단계의 부분 inventory를 실제 세션 전체 목록으로 재사용하지 않는다.
7. 모델의 파일 요청은 Core의 파일 도구와 정책 판정을 통과해야 한다. 후속 Check, Artifact, Ledger, Trail 및 정리까지 확인해야 전체 관리 실행 성공으로 판정한다.

## 실제로 확인한 상태

| 항목 | 확인 결과 | 판정 범위 |
|---|---|---|
| 현재 실행 파일 | Codex `0.175.0`, SHA-256 `69d0b85808aac67e80670ac1ef90f608957f8fb0460ecbb3c88c16d100c39403` | 이번 실행의 identity 기록이며 영구 버전 제한이 아님 |
| Native qualification | `ok: true`, model `gpt-6.2-sol` | 실제 시작 프로토콜과 관측값 검사 통과 |
| 관측된 요청 도구 | `Read`, `apply_patch`, `request_user_input` | 시작 확인용 구성; 실제 MCP 포함 세션 목록과 구별 |
| gateway | metadata 전달 3회, 마지막 upstream HTTP `200`, 모델 전달 0회 | HTTP 200은 모델 수행 성공을 뜻하지 않음 |
| EGR probe | 인증된 금지 CONNECT 요청 거부, 외부 효과·모델 전달 없음 | application broker의 L1 측정; OS 전체 네트워크 격리/L2 증명이 아님 |
| 실제 Core Check | 현재 Windows 실행 환경에서 통과 | Check 실행 경계 검증이며 모델 수정 완료 판정과 별개 |
| Windows snapshot 게시 | 외부 임시 홈을 유지한 최초 게시·재게시 회귀 2개 통과 | 실제 Windows 권한 환경에서 확인; 보호 설정 완화 없음 |
| 전체 관리 실행 | **최종 검증 대기** | 모델 작업, 결과 검사·납품·감사 및 정리를 모두 확인한 뒤 갱신 |

qualification 원본은 로컬 산출물이라 저장소에 두지 않는다. gateway 증거에는 고정 오류 코드와 횟수·상태만 기록하며 인증 토큰이나 요청 원문을 기록하지 않는다. `last_gateway_failure`는 probe 등 과거 요청의 마지막 거부 기록이 남을 수 있으므로 `ok`와 요청 종류·횟수를 함께 읽는다.

## 실제 차단 원인과 수정

**폐기된 승인 정책.** Codex `0.174.0-alpha.17`에서 생성한 `approval_policy="untrusted"`를 읽자마자 종료했다. 무인증·모델 전달 없는 재현에서 실제 오류를 확인했다. Native dynamic broker 경로를 지원되는 `never`로 맞추고 요청과 ACK가 정확히 일치하는지 검사한다. Host는 계속 read-only이고 native shell·executor는 비활성화한다. `never`는 Core의 Policy/Ask/Deny 판정을 생략한다는 뜻이 아니다. 다른 경로의 승인 정책을 일괄 완화하지 않았다.

**Windows 공유 위반.** 인증 홈을 프로젝트 `.plugness/state` 아래에 둔 채 ancestry handle을 유지하면 `active.json`의 원자적 교체가 Windows 오류 32로 실패했다. 최초 게시·동일 snapshot 재게시의 독립 회귀로 확인했다. 홈과 gateway 작업 위치를 프로젝트 밖으로 이동하고, 증거 파일만 프로젝트 state에 남겼다. DirectoryBinding 보호를 느슨하게 하거나 중복 게시를 무조건 생략하는 방식으로 숨기지 않았다. 프로세스를 정리한 뒤 검증된 무작위 임시 홈만 삭제한다.

**집행 수준과 실행 자격의 구분.** L0는 해당 컴포넌트의 양의 집행 보장을 주장하지 않는다는 뜻이다. L0 요구를 만족해도 실제 실행 파일·설정 격리·연결·도구 inventory 확인은 필요하다. EGR L1은 실제 broker 거부 probe로 별도 측정하며, FNC/POL 등 확인하지 않은 수준으로 확장하지 않는다. 요구 수준을 낮춰 admission을 통과시키지 않는다. 근거 구현은 [host_probe](../../../crates/plugness-core/src/host_probe.rs)에 있다.

## 수용 실행 명령

당시에는 로컬 acceptance bundle과 수정 전 HC01 복사본으로 실행했다. 현재의 실행 명령은 [성공한 실행 기록](codex-native-managed-run.md#재현과-판정-범위)에 있다.

이 명령의 최종 결과는 아직 성공으로 확정하지 않았다. 최종 기록에는 실제 수정 diff, 기존 회귀 3개 결과, Core 완료 상태, gateway의 실제 모델 전달 결과, Artifact/Ledger/Trail 및 임시 홈 정리 결과가 필요하다. 초기 조사 이력은 [시작 차단 분석](codex-startup-resolution.md)에 보존한다.

## 2026-12-11 작업 종료 기록

사용자 요청으로 오늘 작업을 중단했다. **전체 관리 실행은 아직 완료하지 못했다.** 마지막 재시도는 중단했으며 이번 acceptance bundle의 plugness/Codex 프로세스는 남아 있지 않았다. 임시 `.codex-home-*` 디렉터리도 종료 확인 시 없었다. 기존 Codex 데스크톱 프로세스는 유지했다.

### 확인된 결과

- Native factory → 인증 gateway → 실제 Codex 0.175.0 시작 자격 확인 통과.
- 실제 관리 세션에서 `Read`, `apply_patch`, `plugness_hub_send`, `plugness_read`, `plugness_status`, `request_user_input` 전체 inventory를 관측·승인했고 gateway 활성화까지 통과했다.
- 해당 실제 실행의 metadata 전달은 4회, 마지막 HTTP 200, 모델 전달은 **0회**였다. 요청 경로 거부 11회 이후 `run_host_lost`로 종료하고 작업은 `queued`로 돌아갔다. 모델 수정·Check·납품 성공으로 해석하면 안 된다.
- Core Python Check의 독립 실제 실행은 통과했다. 원래 결함은 실패, 임시 수정본은 성공했고 원본 테스트를 변경하지 않았다. 관리 세션 모델 수정에 이어 수행된 결과와는 구별한다.
- Windows thread ACK 경로 표기 차이를 동일 디렉터리 binding으로 검증하도록 수정했다.
- `running` 전환 후 runtime binding 실패가 작업을 방치하던 문제는 기존 T13 실패 전이로 수정했다. owner/attempt/session 확인, 감사 실패 롤백, attempt 종료·lease 해제 회귀 **1개 통과**. claimed 전용 T19는 유지했다.

### 마지막 검증 결과와 미해결 사항

- 최신 Codex 관련 라이브러리 회귀: **49개 중 48개 통과, 1개 실패**.
- 실패 테스트: `codex_native_gateway::tests::actual_active_model_or_effort_drift_closes_gate_without_forwarding`.
- 첫 변경 모델 요청은 예상대로 HTTP 403으로 거부됐지만, 기존 inventory guard가 먼저 반환한 `inventory_model_changed`와 새 테스트 기대값 `codex_gateway_model_changed`가 달라 assertion이 실패했다. 이 지점에서 테스트가 중단됐으므로 effort 변경·누락과 재시도 차단까지 모두 통과했다고 주장하지 않는다. 다음에 guard별 오류 의미를 확인하고 기대값 또는 구현을 정확히 맞춰 재실행한다.
- gateway에 활성화 전/후 거부 경로의 고정 분류·횟수 진단과 매 요청 model/effort 확인을 추가했다. 재시도는 사용자 중단으로 끝났으므로 새 경로 진단을 포함한 실제 실행 결과는 아직 없다.
- WebSocket handshake 경로가 후보 원인이지만 **실제 원인으로 확정하지 않았다**. 정확한 인증된 Responses WebSocket 요청이 확인되면 Codex가 지원하는 HTTP fallback 응답을 검토한다. 임의 경로 허용·도구 제거·보호 조건 완화로 통과시키지 않는다.

### 다음 작업 순서

1. 위 실패 회귀의 guard 오류 코드 기대를 정리하고 model/effort 변경·누락·재시도 차단을 모두 확인한다.
2. 최신 실행 파일에 고정 경로 분류 진단이 포함됐는지 확인하고 동일 HC01 관리 실행을 재개한다. 현재 예제 `project-final`의 `invoice-fix-1`은 queued이며 이전 Workcell이 보존되어 있다.
3. gateway 활성화 후 거부되는 실제 요청 유형을 확인하고 해당 transport 연결 문제를 수정한다.
4. 실제 모델 요청 전달 → `src/totals.py` 수정 → 기존 테스트 3개 Core Check → Artifact → Ledger `done` → Trail·인증 홈 정리를 확인한다. tests/Fence/model을 임의로 바꾸지 않는다.
5. 이전 `project-fresh`의 `invoice-fix-5`는 공개 취소 API로 cancelling에 들어갔다. 취소 완료와 잔류 Workcell 정리는 제품의 수명주기 경로로 마무리한다. SQLite 직접 변경으로 종료하지 않는다.
6. 성공한 최종 실행의 증거를 이 문서에 반영하고 자체 생성한 실패 실험 산출물의 정리 범위를 확인한다. 추가 빌드 target이나 전체 테스트로 디스크를 불필요하게 늘리지 않는다.
