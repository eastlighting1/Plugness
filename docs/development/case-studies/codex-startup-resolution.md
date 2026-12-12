# Codex 관리 실행이 시작되지 않는 이유와 해결 설계

> 2026-12-11 정정: desktop의 package identity 오류는 실행 파일의 고유 제약이 아니라 단독 실험 runner가 부모 Codex 내부 환경변수를 상속한 문제였다. 상속을 제거한 뒤 설치된 0.174.0-alpha.17과 standalone 0.175.0 모두 실제 코드 수정·검사에 성공했다. 아래 공개 Plugness admission 연결 문제와 구분한다.

## 직접 원인

현재 공개 CLI에서 Codex를 실행하는 제품 연결이 완성되지 않았다. 설치나 로그인만 고치면 해결되는 문제가 아니다.

1. `native_launcher::with_admission`은 설정과 호스트를 준비한 뒤 등록된 factory가 없으면 `native_builtin::admit`를 호출한다.
2. `native_builtin.rs`는 `host == "codex"`이면 **조건 없이** `codex_native_loaded_inventory_protocol_unavailable`을 반환한다. 모델을 시작하지 않는다.
3. `CodexDriver` 자체는 있지만, `loaded_tools()`에 실제 `InventoryObserver`가 공급되지 않으면 `codex_loaded_tool_observer_unavailable`로 거부한다.
4. `session_lifecycle`은 Blueprint에서 계산한 예상 도구와 실제 관측 도구가 정확히 같아야 세션을 수용한다. 예상 도구 목록을 actual로 복사하면 검증의 의미가 사라진다.

즉 **driver와 로컬 테스트가 존재하는 것**과 **공개 run이 실제 Codex를 수용하는 것** 사이에 구현 공백이 있다. 이전 보고에서 이를 단순 환경 전제처럼 표현하면 부정확하다.

관련 코드: [기본 admission](../../../crates/plugness-core/src/native_builtin.rs), [native launcher](../../../crates/plugness-core/src/native_launcher.rs), [Codex driver](../../../crates/plugness-core/src/codex_driver.rs), [세션 수용 검사](../../../crates/plugness-core/src/session_lifecycle.rs). 실행 결과는 [관리 실행 요약](workload-experiments.md#실제로-되는가)에 있다.

## 왜 MCP 조회만 붙이면 끝나지 않는가

2026-12-10 설치된 **0.118.0과 desktop 0.174.0-alpha.17 양쪽**에서 모델 호출 없이 experimental JSON Schema를 직접 내보냈다. 두 schema 모두 `mcpServerStatus/list`는 있지만, 전체 내장+MCP 도구 registry를 반환하는 별도 tools/inventory 조회 메서드는 확인되지 않았다. 0.118.0의 MCP 조회 인자는 cursor/limit이며 thread scope도 없다. schema에서 찾지 못한 것을 모든 미래 버전의 불가능성으로 일반화하지 않는다.

공식 [app-server 문서](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md)는 MCP 상태/도구 조회와 최신 thread-scoped 조회를 설명한다. 이것은 MCP 연결의 관측이지 내장 도구를 포함한 전체 목록의 보증은 아니다. 최신 main의 기능이 0.118.0에도 있다고 가정하면 안 된다.

현재 manifest의 `PowerShell`, `cmd`, `Read`, `apply_patch`는 저작용 이름이다. 실제 런타임 도구 이름·스키마·허용 동작과의 adapter 매핑도 필요하다. MCP 목록을 그대로 이 네 이름과 비교하거나 빈 Blueprint 목록으로 우회하면 안 된다.

예를 들어 범용 shell 실행 도구를 이름만 `Read`로 바꾸면 읽기 전용 능력이 되지 않는다. 매핑은 실제 허용 동작의 범위까지 보존해야 하며, 좁은 권한을 집행할 수 없다면 해당 Tool Port 구성을 거부하거나 통제 가능한 Connector로 구성해야 한다. 메서드 목록은 설치된 버전에서 app-server JSON Schema를 내보내 다시 확인할 수 있다.

## 권장 해결 순서

### R1. 업데이트를 수용하는 capability 기반 호환 계층을 만든다

단일 Codex 버전을 제품의 영구 전제로 삼지 않는다. 사용자가 설치한 업데이트를 받아들이되, **이번 실행이 필요한 기능과 집행 계약을 실제로 제공하는지** 판정하는 호환 계층을 만든다. 아래는 새 구현 설계이며 현재 자동 호환 기능이 완성됐다는 뜻이 아니다.

| 단계 | 처리 | 업데이트 때의 동작 |
|---|---|---|
| 실행 환경 발견 | 선택한 설치 경로·배포 채널·실행 방식·binary identity 기록 | npm과 desktop 실행 환경을 몰래 바꾸지 않고 각각 판정 |
| 프로토콜 탐색 | initialize와 사용 가능한 schema/응답에서 기능 확인 | 버전 문자열만으로 호환/비호환을 결정하지 않음 |
| adapter 선택 | 지원하는 프로토콜 형태를 내부 공통 계약으로 변환 | 선택적 필드 추가는 허용 가능한 범위에서 수용, 의미 변경은 새 adapter 필요 |
| 요구 능력 대조 | 이 Blueprint가 요구하는 도구 관측·sandbox·승인·제어·재개 능력을 확인 | 무관한 선택 기능 부재는 전체 차단하지 않음. 필수 능력 부재는 해당 구성 차단 |
| 실행 전 확인 | 실제 registry·설정·실행 환경을 해당 세션에 결합 | 업데이트 전의 admission 증거를 새 바이너리에 그대로 사용하지 않음 |
| 결과 기록 | 관측한 버전/hash/schema/adapter/model/provider를 기록 | 재현·장애 분석의 기준으로 사용하며 영구 버전 제한으로 쓰지 않음 |

호환성 판정 결과는 `지원`, `선택 기능 제한`, `필수 기능 부족`으로 구분한다. 제한된 모드도 사용자가 선언한 최소 보장 수준을 만족할 때만 허용한다. 예를 들어 전체 도구 목록 확인을 필수로 요구한 하네스는 그 기능이 없는 버전을 “최신이니까” 수용할 수 없다. 반대로 사용하지 않는 선택 기능이 바뀌었다고 모든 실행을 막아서도 안 된다.

호환성 확인 비용을 줄이기 위해 binary identity·프로토콜 지문·adapter revision·OS/실행 방식에 결합된 탐색 결과는 캐시할 수 있다. 단, 캐시는 세션별 실제 도구·설정 검증을 대체하지 않는다. 바이너리 변경 시 관련 캐시를 무효화하며, hash가 같다는 이유만으로 신뢰를 새로 부여하지 않는다. 실행 파일 출처에 대한 신뢰 정책과 호환성 판정은 별개다.

업데이트는 다음 프로세스/세션의 환경 선택에 반영한다. 진행 중인 세션의 실행 환경을 조용히 교체하지 않는다. 프로세스 재시작·resume 시 새 환경을 다시 검사하고, 호환되지 않으면 원인을 보고한다. 이전 버전 설치를 자동 강제하거나 보안 경계를 낮추지 않는다. CI에는 현재 지원 채널의 최신판과 직전 지원판, 별도 사전 시험 채널을 두고 adapter 회귀·실제 허용/거부 동작을 확인한다. 새 버전 번호를 수동 allowlist에 넣는 것만으로 지원을 선언하지 않는다.

desktop의 package identity 오류는 부모 내부 환경변수 상속을 제거하여 해결했다. 이전 npm의 모델 접근 실패도 당시 실행 환경의 관측으로 남기며 최신판 전체의 제약으로 일반화하지 않는다. capability 탐색 성공만으로 실제 파일 작업이나 모델 접근까지 성공했다고 판정하지 않는다. 명시적인 수용 실험에서 모델 한 turn과 허용·금지 파일 작업을 확인하되, 일반 탐색 단계가 사용자 몰래 유료 모델 호출을 수행하지 않도록 분리한다.

### R2. 실제 도구 노출 증거를 제공한다

**우선안:** app-server의 실제 기능을 탐색하고 세션의 최종 tool registry를 제공하는 upstream 경로가 충분하면 adapter를 통해 사용한다. 조사한 설치 버전에서는 필요한 전체 관측 경로를 확인하지 못했다. capability 협상만 추가해도 없는 관측 기능이 생기지는 않는다.

이 공백은 upstream 관측 API 제안·구현을 우선 추진한다. 당장 전체 registry 보장이 필요하다면 upstream 업데이트를 추적하는 작은 관측 확장 빌드를 과도기 선택지로 둘 수 있다. 특정 구버전 fork를 영구 필수품으로 만드는 방식은 권장하지 않는다. 확장 빌드도 R1의 호환성 검사와 유지보수가 필요하며, upstream이 충분한 기능을 제공하면 제거한다. 이 관측 API는 **새로 구현해야 하는 기능**이고 현재 존재한다고 주장하지 않는다.

응답은 선언 파일을 되돌려 주는 것이 아니라 모델 요청을 구성하는 실제 registry에서 만들어야 한다. 내장·MCP·dynamic tool을 포함하고, 이름/입력 schema hash/활성 상태와 thread·설정 hash·registry generation을 결합한다. Plugness는 신뢰한 실행 파일 hash와 초기화 연결, nonce/세션, 완전성 및 pagination 완료를 검사한다. 스키마 불명확·MCP 초기화 실패·도구 추가·generation 변경은 첫 입력 또는 다음 입력 전에 다시 검증하거나 중단한다.

`InventoryObserver`가 이 증거를 읽고, manifest의 명시적인 이름 매핑을 거쳐 Blueprint와 대조하도록 연결한다. 현재처럼 임의 JSON·환경변수·사용자 파일을 관측 증거로 인정하지 않는 경계는 유지한다.

**대안:** 관리 빌드를 배포하지 않으려면 “모든 내장 도구의 정확한 목록” 요구를 “고정 native capability 프로필 + 관측 가능한 MCP 도구 집합”으로 바꾸는 별도 계약 변경이 필요하다. 제품 의미가 달라지므로 현재 Tool Port 요구를 충족한 구현으로 몰래 대체할 수 없다. 단순 설정 변경으로 즉시 해결하는 방법은 아니다.

### R3. 시작을 두 단계로 나누고 공개 factory를 연결한다

```text
설정 검증·snapshot 후보·실행 환경 발견·capability/adapter 확인
  → 격리된 managed 설정/작업 공간 준비
  → 실제 Codex initialize + 필요하면 입력 없는 thread 준비
  → 최종 도구 registry + sandbox/approval/환경 격리 측정
  → HostEvidence를 executable/config/snapshot/thread에 결합
  → snapshot 게시·Ledger 시작·Fingerprint 확정
  → 첫 사용자 입력/turn 허용
```

현재 driver는 inventory 전 `thread/start`도 금지한다. 관측 API가 thread scope라면 이 순서 자체를 바꿔야 한다. **입력 없는 준비 thread**와 **모델 추론 시작**을 구분하고, 준비 실패 시 프로세스·임시 Workcell을 정리한다. registry 준비 중 model 요청·업무 도구 효과가 발생하지 않는지도 검증한다.

Codex용 `HostEvidence` 수집과 `CodexDriver + InventoryObserver`를 구성하는 native factory를 구현한 뒤에만 unconditional reject를 대체한다. 파일 시스템/네트워크/approval의 실제 측정이 빠진 채 inventory 하나만으로 admission을 발급하지 않는다.

### R4. 첫 실행 bootstrap 결함을 함께 고친다

`host_executable::find`는 제외할 shim 경로 `.plugness/generated/bin`이 아직 없으면 PATH의 실제 host를 찾기 전에 NotFound를 반환한다. 그런데 그 디렉터리를 생성하는 apply는 측정 증거 부족으로 거부된다.

해결은 discovery가 존재하지 않는 **제외 대상 경로**를 처리하도록 바꾸는 것이다. 존재하는 가장 가까운 부모를 canonicalize하고 아직 없는 경로 부분을 정규화해 비교한다. 실제 candidate는 canonicalize하고 symlink/reparse 우회 및 generated shim 안의 host는 계속 거부한다. 대안으로 준비 단계가 private generated/bin을 안전하게 만들 수 있지만, 파일 생성이 불필요한 discovery 수정을 우선한다. 빈 폴더를 사용자가 미리 만드는 방법은 임시 진단 우회일 뿐 제품 해결이 아니다.

### R5. 실제 프로젝트 하네스로 수용 검증한다

| 검증 | 성공 조건 |
|---|---|
| 깨끗한 프로젝트 최초 실행 | 수동 generated/bin 생성 없이 실제 host 발견 |
| 호환 가능한 Codex 업데이트 | 단일 버전 allowlist 수정 없이 adapter 선택·새 증거 발급 후 실행 |
| 업데이트로 필수 기능 변경/제거 | 필요한 capability와 변경 지점을 보고하고 첫 입력 전에 거부 |
| 선택 기능만 없는 업데이트 | 해당 하네스의 최소 보장을 만족할 때만 제한을 명시하고 실행 |
| 실행 중 업데이트·재시작·resume | 기존 세션 환경 유지, 새 프로세스는 재검증, 오래된 증거 재사용 없음 |
| 도구 하나 추가/누락/변경 | 첫 model 입력 0, 명확한 mismatch와 정리 |
| 잘못된 identity/hash·불완전 inventory | admission 거부 |
| 정상 고정 도구 구성 | 실제 Codex 파일 읽기 또는 수정 1건 수행 |
| 금지 경로·도구·네트워크 | 실제 효과 0, 허용 대조는 성공 |
| 모델/effort·sandbox 변경 | 새 registry/설정 재검증, P2 감사·요청 결합 |
| 끝까지 실행 | Output Check·Shield→Artifact→Ledger done→Trail 검증 |

## 별개로 남겨야 하는 오류

- `model_not_in_accessible_catalog`: 해당 runtime/provider/model 조합의 문제다. admission을 구현한 뒤에도 별도 해결해야 한다.
- `registered Core process has no package identity`: 재진단 결과 runner의 부모 내부 환경변수 상속 문제였다. `CODEX_HOME` 외 내부 `CODEX_*` 변수를 제거하여 해결했으며 Codex sandbox는 유지했다.
- Agent Link의 실제 직접 호출/응답·schema 경로: Codex admission을 해결해도 자동 완성되지 않는다. 멀티에이전트 구성 사례에서 별도 지원 공백으로 표시한다.

초기 조사에서는 production 코드를 수정하지 않았다. 2026-12-11 후속 작업에서는 최초 host 탐색, MCP 실행 파일/세션 환경 전달, 시작 중 inventory 전용 인증을 수정하고 회귀를 실행했다. 전체 native admission 연결은 진행 중이며, 해결 완료 주장은 실제 R5 결과가 있을 때만 가능하다.
