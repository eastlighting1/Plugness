# 9. 부록

> 언어 : [English](../../en/ecosystem/09-appendix.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/09-appendix.md)

## A. 실행 중 변경 전체표

여기 없는 항목은 모두 **불변**입니다. 실행 중에 바꾸려 하면 PLG-9044가 발생하며 새 세션부터 반영됩니다(P4).

등급과 반영 시점의 뜻은 [7.2](07-intervene-live.md#72-변경-등급)와 [7.3](07-intervene-live.md#73-반영-시점)에 있습니다.

이 표는 스키마의 `x-plugness-mutability`·`x-plugness-apply` 주석에서 뽑았습니다. 하위 필드가 상위 필드와 같은 등급이면 상위만 적었습니다.

| Kind | 키 | 등급 | 반영 |
|---|---|---|---|
| Blueprint | `spec.class` | 승인 | P2 |
| Blueprint | `spec.delegate`, `spec.delegate[].tools` | 축소만 | P1 |
| Blueprint | `spec.links.allow`, `spec.links.max_depth` | 축소만 | P1 |
| Blueprint | `spec.web` | 축소만 | P1 |
| Project | `spec.classes.<이름>.model`, `.effort` | 승인 | P2 |
| Project | `spec.classes.<이름>.max_turns` | 축소만 | P2 |
| Project | `spec.approvals.timeout`, `spec.approvals.grant_ttl` | 자유 | P1 |
| Policy | `spec.rules` | 축소만 | P1 |
| Shield | `spec.input.patterns`, `.max_bytes`, `.allowed_mime` | 축소만 | P1 |
| Shield | `spec.input.classifier.flag_threshold`, `.block_threshold` | 축소만 | P1 |
| Shield | `spec.output.pii.patterns`, `spec.output.allowed_paths` | 축소만 | P1 |
| Shield | `spec.on_flag` | 축소만 | P1 |
| Egress | `spec.allow`, `spec.allow_ip`, `spec.ports` | 축소만 | P1 |
| Egress | `spec.max_request_bytes`, `spec.max_response_bytes` | 축소만 | P1 |
| Connector | `spec.tools[이름].returns`, `.max_bytes` (SQL은 `.max_rows`도 포함) | 축소만 | P1 |
| Check | `spec.retries`, `spec.no_progress.same_call`, `spec.no_progress.idle_turns` | 축소만 | P1 |
| Budget | `spec.limits` (`session_usd`·`task_usd`·`day_usd`·`domain_usd`) | 승인 | P2 |
| Cache | `spec.ttl` | 자유 | P3 |
| Operations | `spec.dispatch.max_concurrent` | 자유 | P3 |
| Operations | `spec.scale` 전체 (`k`, `max`, `interval`, `idle_timeout`, `retries.*`) | 자유 | P3 |
| Routes | `spec.intent` 전체 | 자유 | P3 |
| Routes | `spec.hub` 전체 (`routes`, `max_payload_bytes`, `queue_limit`) | 자유 | P3 |
| Watch | `spec.alarms[].threshold` | 자유 | P3 |
| (예약 키) | `control.stop` | — | P1 |
| (예약 키) | `control.pause`, `control.steer` | — | P2 |
| (예약 키) | `control.class` | 승인(확대 시) | P2 |

자주 오해하는 불변 항목 : Blueprint의 `tools`·`fence`·`instructions`·`knowledge`·`shared`·`handle`·`domains`, Brief, Connector 스키마, Knowledge 소스, `dispatch.lease`·`heartbeat`, Budget 단가표, Watch 지표 목록, Hub 메시지 스키마, Workcell 방식, `retention`, Backend.

## 자주 보는 오류 코드

전체 설명은 `plugness explain PLG-nnnn`으로 확인하세요. 아래 표는 이 설명서에 나온 코드를 모은 것입니다.

### 설정 검증 (`validate`·`plan`)

| 코드 | 뜻 | 처리 |
|---|---|---|
| PLG-1007 | 허용되지 않은 경로 (kind 폴더 안의 하위 폴더 등) | kind 폴더에는 `.yaml` 파일만 둡니다 |
| PLG-3105 | 필수 키 누락 (Connector 입력 속성의 `type` 등) | 키를 채웁니다 |
| PLG-4001 | 참조한 리소스가 없음 | 이름 오타, `include` 누락 확인 |
| PLG-4005 / 4006 | Connector 비밀값이 Blueprint에 연결되지 않음 / Backend에 없음 | `secrets` 연결, 비밀값 등록 |
| PLG-4007 | Watch 알람의 지표가 카탈로그에 없음 | 지표 이름 확인 |
| PLG-5003 | 같은 대상에 상충하는 규칙 | 규칙 정리 |
| PLG-5101 / 5102 | `Project.limits`를 넘음 / 상한 값이 없음 | 값을 상한 안으로, 또는 명시 |
| PLG-6001 | `fs: read_only`인데 쓰기 도구가 있음 | 도구를 빼거나 Fence를 바꿉니다 |
| PLG-6002 | 도구 이름에 와일드카드 | 정확한 이름을 적습니다 |
| PLG-6003 | 앞 규칙에 가려 평가되지 않는 규칙 | 순서를 바꿉니다 |
| PLG-6004 | 셸 도구의 모든 명령을 허용하는 규칙 | `argv` 조건을 붙입니다 |
| PLG-6005 | 평문 비밀값으로 보이는 값 | `secret://` 참조로 바꿉니다 |
| PLG-6006 | Agent Link 순환 | Link 방향을 정리합니다 |
| PLG-6007 | Connector 도구가 자유 SQL·명령을 받음 | 입력을 매개변수로 제한합니다 |
| PLG-6008 | Blueprint 요구 수준이 Project보다 낮음 | 수준을 올립니다 |
| PLG-6010 | `web: on`인데 `egress`가 없음 | Egress를 연결합니다 |
| PLG-6011 | Domain 경로가 겹침 | 경로를 나눕니다 |
| PLG-6012 | 셸 도구가 있는데 `shell: off` | 둘을 맞춥니다 |
| PLG-6013 | 도구에 없는 입력으로 조건을 씀 | `arg` pointer를 확인합니다 |
| PLG-6014 | 쓰기 도구에 `idempotency`·`status`가 없음 (경고) | `http`·`sql`은 선언합니다. Command Connector에는 선언 수단이 없으므로 `ask`로 둡니다 |
| PLG-6015 | Handle 중복·형식 오류 | Handle을 수정합니다 |
| PLG-6016 | Class 모델의 단가가 Budget에 없음 | `pricing.models`에 추가 |
| PLG-6017 | Brief 변수 미선언 | `required`나 `optional`에 선언 |
| PLG-6018 | Egress 허용 항목이 IP | `allow_ip`로 옮깁니다 |
| PLG-6019 | lease가 heartbeat의 3배보다 짧음 | lease를 늘립니다 |
| PLG-6020 | 캐시를 쓰는 Blueprint가 읽기 전용이 아님 | 캐시를 빼거나 읽기 전용으로 변경 |
| PLG-6021 | Extension에 `code_sha256`이 없음 (경고) / 실제 코드와 다름 (오류) | 코드를 확인하고 해시를 고정합니다 |
| PLG-6022 | Operations·Watch가 둘 이상 | 하나로 합칩니다 |
| PLG-6023 | 위임 표의 도구가 대상 Blueprint에 없음 | 대상의 `tools`에 맞춥니다 |
| PLG-6024 | `vector`·`hybrid` 검색에 인덱스 Backend가 없음 | `keyword`로 변경, 또는 Backend 연결 |
| PLG-6025 | Shield 분류기에 Backend가 없음 | `backends.classifier` 연결 |
| PLG-6026 | `fence.fs: paths`가 프로젝트 밖 | 경로를 수정합니다 |
| PLG-6028 | 위임 표 없이 위임 도구를 적음 | `plugness_*` 도구는 적지 않습니다 |
| PLG-6029 | 알람 `window`가 평가 주기(60초)보다 짧음 (경고) | `window`를 늘립니다 |
| PLG-6030 | 시스템 프롬프트 고정부에 변하는 값 | 변하는 값은 Brief로 옮깁니다 |

### 실행 중 판정

| 코드 | 뜻 | 처리 |
|---|---|---|
| PLG-9003 | 스냅샷 이후 설정이 바뀜 | `plugness apply` |
| PLG-9004 | Live Config 손상, 모든 호출 거부 | 이력에서 복구 |
| PLG-9005 | 판정 기록 실패, 거부 | Trail 저장소 확인 |
| PLG-9006 | Extension 시간 초과·오류, 거부 | Extension 수정 |
| PLG-9007 | 일치하는 규칙 없음, 거부 | 허용 규칙 추가 |
| PLG-9008 | 측정 수준이 요구 수준보다 낮음, 모두 거부 | 실패한 통제를 고칩니다 |
| PLG-9009 | 요청 Domain과 대상 Domain이 다름 | 라우팅 표 확인 |
| PLG-9013 | 도구 스키마가 고정본과 다름 | MCP 서버 버전 확인 후 `apply` |
| PLG-9014 | 승인 시한 초과, 거부 | 다시 요청 |
| PLG-9016 / 9017 / 9018 | Tool Port 밖 / Fence 밖 / 웹 꺼짐 | Blueprint 확인 |
| PLG-9019 | 위임 표에 없는 대상 | `delegate` 확인 |
| PLG-9021 / 9022 | Domain을 정할 수 없음 / Domain 없는 저장 | `--domain` 지정 |
| PLG-9023 | 실행 중 시작 값 변경 | 새 세션 |
| PLG-9024–9026 | Handle 대응 충돌 / 사용 중 / 알 수 없음 | Handle 상태 확인 |
| PLG-9027 / 9052 | 위임이 위임자 권한·예산을 넘음 | 범위·예산을 줄입니다 |
| PLG-9028–9030 | Connector 입력 스키마 위반 / 시간 초과 / 비밀값 없음 | Connector 확인 |
| PLG-9031 | Hub 대기열 가득 참 | 수신 측 처리 확인 |
| PLG-9032–9036 | Shield 분류기 오류 / 입력 차단 / 스캐너 오류 / 출력 위반 반복 / 내용 불안정 | Shield 설정·결과 확인 |

### 운영·개입·복구

| 코드 | 뜻 |
|---|---|
| PLG-9037 | Trail 해시 체인 끊김 |
| PLG-9038 / 9039 / 9040 | 알 수 없는 제어 명령 / 허용되지 않은 발행자 / 현재 상태에서 불가 |
| PLG-9041 / 9042 / 9043 | 없는 승인 요청 / 이미 결정됨 / 승인 권한 없음 |
| PLG-9044 / 9045 / 9046 | Live : 불변 항목 / 시작 값보다 완화 / 승인 ID 없음 |
| PLG-9047 / 9048 | Live 잠금 시간 초과 / 쓰기 실패 |
| PLG-9049 | 운영자 토큰 없음 |
| PLG-9050 | 끝난 세션 대상 |
| PLG-9051 | 사용량 기록 실패 |
| PLG-9053–9056 | Reader : 없음 / 설정 오류 / 권한 없음 / 내부 실패 |
| PLG-9058 | Ledger 전이 거부 |
| PLG-9059 | 이전 Main Agent의 늦은 요청 |
| PLG-9060 | Run Fingerprint 계산 실패 |
| PLG-9061 | claim 실패 (동시 실행·예산 상한) |
| PLG-9063 | 세션 종료 시 산출물 저장 실패, Workcell 유지 |
| PLG-9065 | 데몬 시작 시 복구 실패 |
| PLG-9066 / 9067 | 재개 거부 : 세션 ID 없음 / Blueprint 해시 변경 |
| PLG-9068 | Steering 상한 초과 |
| PLG-9069 / 9070 / 9071 | Artifact 키 규칙 위반 / 체크섬 불일치 / 덮어쓰기 |
| PLG-9072 | 세션이 고정한 Knowledge 버전 삭제 거부 |
| PLG-9073 | 공유 노트 해시 체인 끊김 |

## C. Agent가 받는 Plugness 도구

Blueprint의 `tools`에 적지 않아도 조건에 따라 자동으로 붙습니다. `tools`에 직접 적으면 오류가 발생합니다.

| 도구 | 붙는 조건 | 하는 일 |
|---|---|---|
| `plugness_read` | 항상 | 자기에게 적용된 설정 조회 (Reader) |
| `plugness_status` | 항상 | 자기 작업과 하위 작업의 Ledger 상태 |
| `plugness_hub_send` | 항상 | Hub로 메시지 전송 (라우팅 표가 허용할 때만 전달) |
| `plugness_report_done` | 작업에 묶인 Sub-agent 세션 | 완료 보고 |
| `plugness_knowledge_search` | `knowledge` 설정 | Knowledge Index 검색 |
| `plugness_note_append` | `shared.notes` 설정 | 공유 노트에 추가 |
| `plugness_delegate`, `plugness_collect`, `plugness_accept`, `plugness_request_changes`, `plugness_cancel` | Main Agent (`delegate` 표 있음) | 위임과 수용 |
| `plugness_control` | Main Agent | 하위 세션 정지·재개·지시. `control.issuers`에 `main_agent`가 있을 때만 받아들여집니다 |
| `plugness_link` | `links.allow` 설정 | 다른 Agent를 불러 답을 받습니다 |

Connector 도구의 이름은 `<connector>.<tool>`입니다(예 : `orders.issue_refund`).

## D. 파일 배치

```text
project/
├─ plugness.yaml                    Project (단 하나)
├─ .plugness/
│  ├─ blueprints/   policies/   shields/   briefs/   checks/
│  ├─ connectors/   egress/     routes/    budgets/  operations/
│  ├─ knowledge/    caches/     watch/                 ← 13개 kind 폴더는 자동으로 읽힘
│  ├─ extensions/                                      ← include로 읽음
│  ├─ live/                                            ← Live Config (git 제외)
│  └─ state/                                           ← Ledger·Trail 등 런타임 상태 (git 제외)
├─ plugness_ext/<이름>/                                ← Extension 코드 (code_sha256 대상)
└─ teams/<팀>/agents/                                  ← 그 밖의 위치는 include로 읽음
```

- kind 폴더 안에는 `.yaml` 파일만 두세요. 하위 폴더는 PLG-1007입니다.
- 그 밖의 위치에 둔 파일은 `spec.include`에 적어야 읽힙니다. 적지 않으면 **오류 없이 무시됩니다.**
- `extension.yaml` 같은 선언 파일을 `plugness_ext/<이름>/` 안에 두지 마세요. 코드 해시에 섞입니다.

## E. 명령 요약

| 영역 | 명령 |
|---|---|
| 설정 | `validate`, `plan`, `doctor`, `apply`, `drift`, `explain`, `diff` |
| 실행 | `run <blueprint> --brief <file>`, `run --resume <session>`, `serve` ([6.0](06-run-many-agents.md#60-상주-서비스-시작), [8.6](08-audit-and-recover.md#86-중단에서-이어가기)) |
| 조회 | `read list·role·effective_config·provenance·diagnostics·run_config` |
| 작업 | `task submit·delegate·collect·accept·changes·cancel`, `ledger ls·show` |
| 개입 | `live get·set·history`, `control stop·pause·resume·steer·change-class`, `approve`, `deny` |
| 연결 | `hub send`, `knowledge build·search`, `backend test` |
| 감사 | `trail verify·query·replay`, `watch` |
