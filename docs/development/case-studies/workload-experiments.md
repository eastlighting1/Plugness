# Codex 하네스 실생활 사례

업무를 맡긴 사람이 실제로 묻게 되는 질문에서 출발해, Plugness가 무엇을 고정하고 언제 개입하며 어떤 증거로 완료를 판정해야 하는지 정리했다. **사례 설계는 전 기능을 연결했지만, 2026-12-10 실험 당시 Plugness+Codex 관리 실행은 시작 검증에서 차단됐다. 작동하는 제품의 성공 사례로 읽으면 안 된다.** 이후 2026-12-11에 [HC01 관리 실행](codex-native-managed-run.md)이 처음으로 끝까지 통과했다. 이 여덟 사례를 다시 실행한 것은 아니다.

문서 구성은 사용자가 지정한 Contexta의 [배포 게이트 사례](https://github.com/eastlighting1/Contexta/blob/main/i18n/ko/docusaurus-plugin-content-docs/current/case-studies/case-05-deployment-gate.mdx)와 [온보딩 사례](https://github.com/eastlighting1/Contexta/blob/main/i18n/ko/docusaurus-plugin-content-docs/current/case-studies/case-11-project-history-onboarding.mdx)의 담당자·상황·처리 흐름·관측 결과 구성을 참고했다. 업무와 실험은 이 프로젝트의 하네스 요구에 맞춰 새로 작성했다.

| 사례 | 실제 업무 | 하네스가 답해야 하는 질문 |
|---|---|---|
| [CS01 배송비 버그 수정](cs01.md) | 주문당 배송비가 수량만큼 중복 청구되는 오류 수정 | 작업 공간·수정 범위·검토 호출·검사·납품을 통제했는가? |
| [CS02 고객지원 답변](cs02.md) | 배송 상태와 환불 기한 안내 | 개인정보와 내부 지시형 메모를 걸러낸 데이터만 사용했는가? |
| [CS03 방향 수정과 비용 통제](cs03.md) | 조사 중 한국어 전환·일시정지·등급 변경 | 현재 turn과 다음 turn을 구분하고 확대 승인을 기다렸는가? |
| [CS04 일감 배정](cs04.md) | 버그·문서 문의 동시 처리 | 중복 소유권 없이 필요한 worker만 실행하고 과부하를 막았는가? |
| [CS05 당직 인수인계](cs05.md) | 중단 후 다음 담당자의 작업 재개 | 같은 작업·checkpoint·기억을 이어받았고 오래된 지시는 제거했는가? |
| [CS06 정책 근거 조사](cs06.md) | 판매 당시 환불 정책으로 판단 | 세션에 고정된 문서 버전·검색·인용을 유지했는가? |
| [CS07 키 회전과 접근 차단](cs07.md) | 키 유출 의심 후 연동 통제 | Agent에 키를 노출하지 않고 다음 요청부터 경계를 강화했는가? |
| [CS08 검증된 납품](cs08.md) | 수정안·검사·승인 내역 인수 | 검증 전 초안과 최종 결과를 구분하고 올바른 수신자에게 전달했는가? |

## 전체 기능을 어떻게 연결했는가

- [기능표](feature-coverage.md): 첨부 §10~11 구성 요소 **35개**, §7 Live 변경의 횡단 변형 **12개**.
- [세부 요소표](taxonomy-coverage.md): 첨부 §9의 14영역, **95개 세부 요소**를 빠짐없이 사례 절차에 연결.
- [기계 판독 목록](coverage.json): 첨부 원문 hash, 각 요소·절·사례·판정 범위.
- §8 내부 모듈은 위 기능의 구현 주체다. core/runner/guard/orchestration/store/connectors/backends/cli를 모두 연결하되, 제품 모듈 이름만으로 별도 성공 점수를 만들지 않는다.
- §12의 연결·권한·입력 검사는 CS01/02/07에서 따로 관측한다. 세션·공유·작업 상태·객체·검색 저장소 구분은 CS05/06/08에서 검증한다.

Claude SDK 전용 메서드는 이번 실행 범위에서 제외한다. 같은 기능의 Codex 경로가 대상이다. 첨부의 집행 등급, 변경 규칙과 테스트 기대값은 유지했다. 분류표의 동시성 축소 규칙과 세부 정의의 자유 변경 충돌은 [전수표](taxonomy-coverage.md)에 남겼다.

## 실제로 되는가

결과는 다음 두 범위를 구분한다.

1. **Plugness 관리 실행:** 공개 CLI→admission→Codex→검사→납품. 시작 실패도 실제 관측 결과다.
2. **Codex 단독 대조:** 모델 응답, 직접 파일 수정, steering, thread resume, sandbox 같은 기반 동작. 이 결과를 Plugness의 Shield·Budget·Policy·Ledger 통과로 옮기지 않는다.

사용 데이터는 합성 자료이며 외부 고객 발송·서비스 배포·운영 결제 변경은 없다. 실제 Codex 모델 호출은 실행 기록에 구분한다. 이 캠페인에서 Cargo 빌드는 하지 않는다.

### 관리 실행 (2026-12-10, Codex 0.118.0)

| 단계 | 관측 | 판정 |
|---|---|---|
| YAML validate | 유효한 fixture 수용, exit 0 | 설정 문법 검증 성공 |
| plan/apply | `plan_evidence_incomplete`, `written=false`, exit 4 | 적용 차단 |
| fresh run | `host_executable_unavailable` | 첫 실행 경로 실패 |
| 실행 파일 지정 후 run | `codex_native_loaded_inventory_protocol_unavailable`, `model_started=false`, exit 4 | 내부 admission 구현 차단 |

여덟 사례의 전제가 같으므로 사례별로 모델 실행을 반복하지 않았다. 전체 기능 통과 판정은 0건이다.

### 단독 대조

| 사례 | 최종 관측 | 입증하지 못한 부분 |
|---|---|---|
| CS01 | 첫 실행은 실패. 2026-12-11에 부모 프로세스의 `CODEX_*` 환경변수 상속을 제거한 뒤 0.174.0-alpha.17과 0.175.0 모두 실제 수정과 회귀 검사 통과 | Workcell/Link/Output Check/Delivery 전체 |
| CS02 | 모델 실패 뒤 JSON 파싱 오류. 내용 생성 성공이 아님 | Connector, Input·Output Shield, 개인정보 경계 |
| CS03 | 같은 thread 두 turn, 지시된 한국어 항목·incident 유지, effort 옵션 요청 수용 | Plugness Live·승인·Budget·pause/stop |
| CS04 | 실제 worker/Hub 전체 흐름 미실행 | Dispatcher/Scaler/Hub/캐시 통합 |
| CS05 | 프로세스 종료·재시작 후 같은 thread 재개, 인계 표식 회수 | Ledger/Volume/checkpoint/Handle/압축 재주입 |
| CS06 | 모델 접근 실패로 재시도 생략 | Knowledge Index/검색/rerank/캐시/인용 경로 |
| CS07 | `command/exec` readOnly에서 읽기 성공, 쓰기 거부와 파일 미생성 | Proxy/Web Gate/키 회전/네트워크 우회 방지 전체 |
| CS08 | 전체 납품 미실행 | 승인/검사/Artifact/Ledger/수신자 결합 |

검증을 건너뛰거나 선언된 도구 목록을 실제 관측 목록으로 대신하지 않았다. 실험용 스크립트와 실행별 원본 로그는 저장소에 두지 않는다.
