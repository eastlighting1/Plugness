# Codex 관리 실행 차단: 원인과 해결 설계

## 결론

직접 원인은 Plugness의 미완성 Codex admission 연결부다. `native_builtin.rs`의 `admit()`는 host가 codex이면 실제 관측을 시도하지 않고 `codex_native_loaded_inventory_protocol_unavailable`를 반환한다. 코드가 이 상태인 한 계정·모델·YAML을 바꿔도 이 분기를 통과하지 못한다.

이 문서는 해결 설계다. 제품 코드를 수정해 실행을 복구했다는 보고가 아니다.

## 확인한 호출 경로

```text
공개 run
  → native_launcher: 문서/manifest/실행 파일 준비
  → 등록된 factory가 없으면 native_builtin::admit
  → host == codex: 무조건 Err, exit 4, model_started=false
  × HostAdmission 반환
  × session preflight / Workcell / 실제 turn / 검사 / 납품
```

근거:

- [기본 admission 구현](../../../crates/plugness-core/src/native_builtin.rs) 대신 실제 소스는 `Implement/crates/plugness-core/src/native_builtin.rs:8`에 있다.
- `native_launcher.rs:164`는 기본 factory로 이 함수를 선택한다.
- `codex_driver.rs`에는 실제 app-server 드라이버와 `InventoryObserver` 연결점이 있으나 생성 시 observer는 `None`이다. 연결되지 않으면 `loaded_tools()`도 거부한다.
- 2026-12-10의 실제 CLI 출력에서도 같은 오류와 `model_started=false`를 확인했다.

단위·통합 테스트가 성공했던 이유는 테스트가 별도의 inventory observer/fixture를 제공했기 때문이다. 그 성공은 기본 공개 CLI의 admission이 완성됐다는 뜻이 아니었다.

## 왜 이 연결부가 비어 있는가

Tool Port 계약은 **선언한 목록과 실제 세션에서 노출되는 목록의 일치**를 요구한다. 저장된 0.118.0 프로토콜 검토에서는 전체 내장·dynamic·MCP 도구를 한 번에 입증하는 관측 경로를 확보하지 못했다. 그래서 기본 경로를 거부하도록 남긴 상태다.

다음은 서로 다른 증거다.

| 자료 | 알 수 있는 것 | 이것만으로 알 수 없는 것 |
|---|---|---|
| Blueprint/manifest | 사용하려는 도구 | 실제 로드·모델 노출 도구 |
| JSON-RPC schema | 서버가 이해하는 메시지 형식 | 현재 세션의 도구 목록 |
| MCP status/tools discovery | 해당 MCP 연결이 보고한 도구 | 내장·dynamic까지 포함한 전체 모델 노출 목록 |
| 모델의 답변·한 번의 도구 호출 | 실제 사용한 일부 도구 | 사용하지 않은 추가 도구가 없는지 |

공식 [app-server 문서](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md#mcp-server-status)도 MCP status를 MCP 연결·카탈로그의 관측으로 설명한다. 이를 내장 도구까지 포함한 전수 증거로 확대 해석하지 않는다. 최신 버전 전체에 기능이 영원히 없다고 단정하는 것도 아니다. 실제 지원 대상으로 선택한 바이너리에서 확인해야 한다.

## 권장 해결 순서

### R1. 새 프로젝트에서 실행 파일을 찾을 수 있게 한다

`host_executable::find()`는 제외할 shim 디렉터리 `.plugness/generated/bin`이 존재하지 않으면 PATH 탐색 전에 실패한다. 새 프로젝트에서는 정상적인 미생성 상태다.

수정 방향: shim이 있으면 canonical path로 제외하고, 없으면 검증된 프로젝트 root에 대한 예약 경로로 제외한다. 기존 symlink/alias를 통해 shim이 재진입하는 방지는 유지한다. `.cmd`를 무작정 실행하도록 바꾸지 말고 지원할 실제 exe의 절대 경로·버전·hash를 선택한다.

완료 조건: generated 폴더가 없는 새 프로젝트에서도 정상 exe를 찾고, shim 우선 PATH·alias·잘못된 경로에서는 재귀 실행하지 않는다.

### R2. 지원 Codex 바이너리와 실제 관측 방법을 확정한다

하나의 지원 버전·실행 경로를 정하고 격리 설정에서 관측한다. 우선 해당 버전의 공식 런타임 API가 완전한 세션 도구 목록을 제공하는지 확인한다. 제공하면 그 응답의 범위·완료 상태·세션 결합을 검증하는 observer를 구현한다.

**제공하지 않는다면 현재의 엄격한 계약을 만족하는 일반 CLI 연결은 아직 불가능하다.** 이때 권장 대안은 고정된 Codex 소스 빌드의 실제 tool registry 구성 지점에 관측 기능을 추가하는 것이다. 이것은 별도 Codex 변경·배포·유지보수가 필요한 방안이지 Plugness 함수 하나를 채우면 끝나는 작업이 아니다.

관측 기능은 실제 구성된 registry에서 내장·dynamic·MCP 항목, 설정/세션 식별자, schema digest, 완전성 상태를 추출해야 한다. 모델에 전송하는 도구와 실행기가 받는 도구 사이의 차이도 다뤄야 한다. 별도 파일에 선언 목록을 써서 읽는 방식은 해결책이 아니다.

대안으로 표준 Codex만 유지하면서 “MCP는 실측, 내장 도구는 고정 빌드의 검증된 능력 계약”으로 Tool Port 계약을 바꿀 수 있다. 다만 이는 기존의 전체 목록 실측 요구를 바꾸는 설계 결정이다. 이를 기존 요구를 만족한 구현으로 표시하거나 자동 fallback으로 켜면 안 된다.

### R3. 시작을 준비 단계와 실행 허가 단계로 나눈다

현재 driver는 inventory 관측 전 `thread/start`도 하지 않는다. 그런데 선택한 API의 정확한 inventory가 thread 단위로만 제공된다면 이 순서와 충돌한다.

권장 순서:

```text
문서/schema 검증 및 후보 snapshot 계산
→ 격리된 임시 managed config 준비(아직 active apply 아님)
→ 고정 바이너리 initialize
→ 필요할 때 무모델 준비 thread 생성
→ 실제 registry 관측·예상 Tool Port와 비교
→ sandbox/approval/config isolation 실제 probe
→ 바이너리·설정·세션·관측값을 묶은 HostEvidence 발급
→ 검증된 설정 apply 및 세션 bind
→ 최초 turn/start 허용
```

준비 thread 허용은 명시적인 lifecycle 계약 수정이어야 한다. 이 단계에서는 사용자 입력·모델 turn·사용자 도구 실행을 허용하지 않는다. MCP 초기화에 필요한 연결과 사용자 작업의 실행도 구분한다. 실패 시 준비 프로세스를 종료하고 임시 상태를 정리한다.

별도 probe 프로세스에서 얻은 목록을 본 실행 프로세스에 그대로 대입하지 않는다. 같은 프로세스/thread를 계속 쓰거나 본 실행에서 재관측하고 설정 hash·도구 digest가 동일함을 확인한다. 변경 또는 만료된 증거는 거부한다.

### R4. 실제 Codex factory를 연결한다

새 관측 타입/observer와 Codex용 HostEvidence 생성 경로를 구현하고, `native_builtin::admit`의 무조건 오류 분기를 실제 준비·관측·검증 로직으로 교체한다. 성공한 경우에만 현재 `CodexDriver`를 담은 `HostAdmission`을 반환한다.

`capture_claude_runtime()`을 Codex에 재사용하거나 host 문자열만 바꾸지 않는다. sandbox·approval·환경 격리의 Codex 실제 증거가 필요하다. 요구 집행 수준별 측정 실패도 계속 거부해야 한다.

### R5. 최소 프로젝트로 공개 경로 전체를 확인한다

첫 목표는 기능 35개 동시 실행이 아니라 다음 하나의 실제 경로다.

```text
새 프로젝트 → validate → 준비/probe → apply
→ Domain/Brief에 결합된 Workcell → Codex 1 turn
→ 고정 회귀 테스트 → Output Shield → Artifact → Ledger done
```

이 경로가 통과한 다음 [개발팀 하네스](hc03-team-harness.md)와 [운영 가능한 하네스](hc04-operated-harness.md)의 위임·운영 변경·재개까지 확장한다.

## 반드시 포함할 회귀

1. 빈 generated 디렉터리 상태에서도 정상 시작 후보를 찾는다.
2. 실제 registry의 누락·추가 도구, MCP 초기화 미완료, schema 차이를 각각 거부한다.
3. 다른 thread/config/binary의 증거와 만료 증거를 거부한다.
4. 준비 성공 후 config/도구가 바뀌면 첫 입력 전에 재검증한다.
5. 허용 읽기/쓰기의 실제 성공과 금지 동작의 거부·효과 부재를 함께 확인한다.
6. 관측·감사·권한 검사 실패 시 모델 turn 0건, active apply/납품 0건을 확인한다.
7. 정상 관리 실행에서 session/task/thread/turn과 실제 검사·산출물·Trail을 연결한다.

## 별개로 처리할 환경 문제

구 npm CLI의 모델 접근 오류와 desktop app-server의 package identity 오류는 단독 대조에서 관측한 별개 문제다. 지원 런타임 선택과 launch 환경에서 해결해야 하지만, 그것만 고쳐도 Plugness의 무조건 거부 분기는 그대로 남는다. 반대로 admission 구현만으로 모든 모델·호스트 환경이 자동 정상화되는 것도 아니다.
