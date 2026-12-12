# Codex Native factory로 HC01 하네스 실행하기

2026-12-11 실제 Windows 실행에서 **Native factory → 인증 gateway → Codex 코드 수정 → Core Check → Output Shield → Artifact → Ledger done → 정리** 전체 경로를 통과했다. 공개 `run` 명령의 종료 코드는 **0**, 상태는 **ok**다.

[성공 이전의 조사 기록](codex-native-managed-run-history.md)

## 만들려는 하네스

[HC01](hc01-code-harness.md)의 개발자는 Codex에게 배송비 계산 결함을 고치게 한다. `app` Domain 안의 복사 Workcell에서 작업하고, Tool Port에 노출된 `Read`와 `apply_patch`를 통해서만 파일을 읽고 수정한다. 기존 테스트를 바꾸어 통과시키는 방식은 허용하지 않는다.

프로젝트는 `gpt-6.2-sol`, effort `low`, 최대 6 turn을 선언한다. Blueprint는 `src`만 수정하고 `summary` JSON을 반환하도록 지시한다. Fence는 `fs: workcell`, `shell: off`, `net: off`다. 모델이 셸로 테스트를 실행하는 대신 Core가 고정된 Python 실행 파일과 AppContainer로 Check를 수행한다.

## 실제 결과

| 확인 항목 | 결과 |
|---|---|
| Codex | 0.175.0 |
| 작업 / 세션 | `invoice-fix-9` / `s-1551eb011d47-fd67c1b1` |
| 모델 | `gpt-6.2-sol`, effort `low` |
| Gateway | 실제 모델 요청 3회 전달, HTTP 200, metadata 4회 |
| 전체 도구 목록 | `Read`, `apply_patch`, `plugness_hub_send`, `plugness_read`, `plugness_status`, `request_user_input` |
| 수정 범위 | `src/totals.py` 한 파일 |
| 출력 계약 | Check JSON schema 통과 |
| 실제 Core Check | 기존 unittest 3개, exit 0, 574ms |
| Output Shield | pass, findings 없음 |
| 납품 | `app/invoice-fix-9/workcell.diff`, 776 bytes |
| Ledger | `done`, 고정된 Check의 `auto_accept` 조건으로 승인 |
| 종료 | CLI exit 0 / `status: ok`, `cleanup_complete` |
| 정리 | 해당 Workcell과 임시 인증 홈 제거 확인 |
| 감사 | 실행 종료 시 Trail 1,015건 무결성 검증 통과 |

모델이 실제로 만든 변경은 다음과 같다.

```diff
-    return (unit_cents + shipping_cents) * quantity
+    return unit_cents * quantity + shipping_cents
```

원본 테스트의 SHA-256은 `f6c7cb132afcde7ad3dc497c203053764ef12dfd9dbcfdb3b6e197dcccaec9aa`이며 복사본과 동일하다. 납품 diff에도 테스트 변경이 없다. 모델의 최종 메시지만으로 성공을 판정하지 않고, 실제 명령 결과·Shield·Artifact·Ledger·정리 기록을 함께 확인했다.

이 사례는 **copy Workcell의 Artifact 납품**이다. 예제 원본의 결함을 자동으로 덮어쓰지 않는다. 수정 결과는 위 diff와 납품 Artifact에서 확인할 수 있다.

## 연결한 실행 경로

1. Native factory는 현재 설치된 Codex 실행 파일·설정·모델과 실제 도구 inventory를 이번 실행에서 확인한다. 특정 버전 문자열 하나를 영구 허용 목록으로 고정하지 않는다.
2. 시스템 임시 디렉터리 아래 소유자 전용 홈에 계정 인증 snapshot을 복사한다. 원래 인증·설정은 수정하지 않는다.
3. 인증 gateway는 고정된 원래 서비스 origin만 사용한다. 시작 관측 단계에서는 모델 요청을 전달하지 않고, 전체 inventory 승인 후 활성화한다. 활성화 후에도 도구 정의·model·effort 변경을 거부한다.
4. Codex의 WebSocket 시도에는 인증된 정확한 Responses 경로에서 HTTP 전환 응답을 제공한다. 실제 모델 요청은 검사된 HTTP 경로로 전달한다.
5. 고정된 Blueprint 지시문과 Core 도구 계약을 `developerInstructions`에, Check의 정확한 스키마를 `turn/start.outputSchema`에 전달한다.
6. 파일 도구는 Core의 Tool Port·Policy·Fence·감사 경로를 통과한다. 서비스 도구도 기존 MCP 스키마·역할·세션 인증을 재사용한다. 노출되었다는 사실만으로 정책 허용을 뜻하지 않는다.
7. Core가 Check와 Output Shield를 실행하고, 변경 diff를 Artifact로 저장한 뒤 Ledger를 완료한다. 프로세스와 Check의 파일 핸들을 해제한 다음 검증된 Workcell을 정리한다.

`request_user_input`은 프로토콜 제어 항목이며 파일·서비스 권한이 아니다. EGR 측정은 실제 금지 CONNECT 거부에 기반한 broker L1이며 OS 전체 네트워크 격리 L2 주장으로 확대하지 않는다. Gateway의 마지막 거부 코드 `codex_gateway_method`와 거부 1회는 이 의도된 probe 기록이다. 실제 모델 전달 성공 여부와 구별한다.

## 해결한 통합 결함

- 폐기된 `untrusted` 승인 정책과 현재 Codex의 승인 ACK 계약 불일치.
- Windows canonical 경로 표기 차이, 프로젝트 내부 인증 홈의 파일 공유 충돌.
- Native MCP 등록이 추가하는 리소스 도구와 승인 inventory의 불일치. Core 인증 dynamic tool adapter로 연결했다.
- WebSocket 요청을 일반 거부로 처리하여 HTTP 전환이 이루어지지 않던 문제.
- `willRetry: true` 알림을 즉시 종료 오류로 처리하던 문제. 현재 thread·turn에 속한 알림만 재시도 대기로 처리한다.
- Blueprint 지시문과 정확한 Check 출력 스키마의 전달 누락.
- 시작 처리 시간을 빼먹은 runtime 시계로 인해 Check 실패 후 입력이 과거 시각으로 거부되던 문제.
- 검사 실패의 포인터·명령 결과·Shield 진단을 재작업 입력에 전달하지 않던 문제.
- 생성된 큰 launcher에 비해 작았던 baseline·정리 한도. Workcell snapshot/정리 64MiB와 실제 diff 16MiB 한도를 구분한다.
- 실제 JSON Workcell diff와 Shield의 Git diff 전용 파서 불일치. 경로·크기·SHA-256·hex를 검증하고 납품되는 변경 전·후 내용을 검사한다.
- Shield 차단 후 Ledger에 재시도가 남아 있는데도 실행 조정자가 종료하던 문제.
- AppContainer journal의 Windows 경로 형식과, Check 실행기·래퍼의 핸들 해제 누락.
- 시작 binding 실패 이후 `running` 상태가 남는 문제. 소유자·attempt·session을 확인한 기존 T13 실패 전이를 사용한다.
- 과거 Check-error 승인 기록의 비표준 ID·감사 형식 때문에 만료 복구가 막히는 문제. 새 기록을 정상 승인 형식으로 만들고, 검증된 과거 terminal 기록은 원래 감사를 보존하면서 만료 처리한다. 승인 권한을 부여하지 않는다.

관련 검증은 실제 프로토콜 전송, 권한·감사 실패 시 쓰기 차단, gateway 변경·재시도 차단, 출력 diff의 손상·민감정보·경로 검사, Check 재작업, 실제 AppContainer 실행 및 파일 핸들 해제를 포함한다. 전체 저장소 테스트를 모두 실행했다는 의미는 아니다.

## 재현과 판정 범위

성공 실행은 이 작업공간의 최신 소스에서 만든 **로컬 acceptance bundle**로 수행했다. 실행한 Core SHA-256은 `1b0cf42dd859ab97c07e0d531dbae2f66b15030a01786c1462ca8aa1f30b26c3`이다. hosted 배포나 전체 WBS·모든 서비스의 출시 승인 판정으로 확대하지 않는다.

성공 실행 후 이전 실패 실험의 승인 만료 복구를 추가로 수정했다. 해당 회귀 3개와 공개 `serve` 복구를 통과했고, 보류된 cleanup 2건을 완료했다. 성공한 task9는 `done`을 유지하며 미처리 승인·cleanup intent는 0개다. 복구 후 Trail 1,028건도 검증했다. 현재 bundle SHA-256은 `dc9740692e67fd14265b9648aca0e8dd07676e905701cda2dc97fd0937816e34`다. 이 후속 변경은 별도 회귀·실제 복구로 검증했으며 모델 실행을 반복하지 않았다. 실패 실험의 진단용 Workcell·감사 자료는 임의로 삭제하지 않았다.

`plugness` bundle과 `codex` 실행 파일이 `PATH`에 있는 환경에서, 예제의 새 복사본을 대상으로 실행한다.

```powershell
Copy-Item -Recurse examples/harness-code-project ../hc01
plugness --root ../hc01 --domain app --json run implementer --brief task.yaml --host codex --timeout 300s
```

이미 완료된 작업 ID를 재사용하지 않는다. 새 실험에는 원본 예제의 새 복사본 또는 새 Brief 작업 ID를 사용한다. 모델·Check·Policy·Fence를 바꾸어 통과시키지 않는다. 당시 실행 원본은 저장소에 두지 않는다.

공개 Native resume 연결과 압축된 Git binary patch의 완전한 내용 검사는 이번 신규 copy 실행의 성공 범위 밖이다. 후자는 검사할 수 없는 내용을 통과시키지 않고 차단한다.
