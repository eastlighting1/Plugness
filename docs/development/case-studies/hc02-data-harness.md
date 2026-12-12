# HC02 — 사내 데이터에 접근하는 조사 하네스로 확장하기

## 만들고 싶은 시스템

HC01의 하네스에 “내부 API와 정책 문서를 조회하지만, 자격 증명이나 무제한 네트워크 권한은 Agent에 주지 않는 조사 능력”을 추가한다. 하네스 제작자는 **어떤 데이터 경로를 어떤 도구로 노출할지** 구성한다.

## 무엇을 추가하는가

### 제작자의 요구: “코드를 고치기 전에 사내 주문 데이터와 정책을 확인하게 하고 싶어요”

HC01을 써 보니 이슈 설명만으로는 판단할 수 없는 작업이 생겼다. 예를 들어 “어떤 주문에 배송비가 두 번 청구됐는지 확인하고, 현재 배송 정책에 맞는 수정안을 제안해 달라”는 요청이다. 구현자가 운영 DB 자격 증명을 직접 받는 대신, 필요한 주문 조회와 정책 검색을 하네스의 정해진 도구로 제공하고 싶다. 조회 결과는 HC01의 코드 수정 Brief나 검토 자료로 연결한다.

### 제약이 생겼어요: “조회는 가능하지만 고객 정보와 운영 변경 권한은 주면 안 돼요”

| 새 제약 | 하네스 구성 결정 | 요청 처리에서 달라지는 것 |
|---|---|---|
| 주문 번호는 받아도 임의 SQL·URL은 받지 않는다 | 제한된 Connector 함수와 입력 schema | 모델이 데이터 접근 범위를 자유롭게 넓힐 수 없다 |
| 환불·주문 변경은 이 역할의 업무가 아니다 | 조회 전용 Tool Port와 upstream 읽기 권한 | 읽기 요청을 쓰기 효과로 바꿀 수 없어야 한다 |
| 주소·전화번호·API key는 모델에 보내지 않는다 | Broker, 응답 필드 제한, Shield | 모델에는 판단에 필요한 금액·상태·정책 근거만 들어간다 |
| 조회 대상은 이번 task에서 허용한 주문뿐이다 | Domain/task와 호출 인자를 결합하는 Policy 및 Connector 검사 | 다른 주문 ID를 추측한 호출은 upstream 접근 전에 거부한다 |
| 정책 문서가 바뀌어도 진행 중 판단의 근거는 알아야 한다 | 버전 있는 Knowledge Index와 출처 기록 | 어느 정책 버전으로 수정안을 만들었는지 추적한다 |
| 같은 조회를 반복해 API 부하가 커지면 안 된다 | 읽기 전용 Result Cache와 데이터 버전·권한 범위 분리 | 다른 task의 비공개 결과를 재사용하지 않고 허용 범위 안에서 재사용한다 |

### 요청 한 건과 변경 한 건을 함께 따라가기

처음에는 내부 주문 API와 사내 정책 문서만 허용한다. Codex가 주문 ID를 전달하면 Connector가 권한을 판정하고 Broker로부터 자격 증명을 받아 조회한다. 제한된 응답과 출처가 Context에 들어가고, Codex는 정책 근거를 붙여 수정 방향을 제안한다. 필요 없는 고객 원문이나 secret은 결과 Artifact에도 남기지 않는다.

운영 도중 보안 담당자가 “유출 가능성 때문에 조회 키를 교체하고, 응답에서 고객 등급도 제외해 달라”고 요청한다. 제작자는 Agent를 새로 만드는 대신 secret과 응답 계약을 갱신한다. 다음 Connector 호출부터 새 기준을 적용하고 기존 캐시를 무효화하거나 새 계약 revision으로 분리해야 한다. 이미 Context에 들어간 정보는 키 교체만으로 지워지지 않는다. 그 정보의 회수까지 요구되면 실행 중단과 새 세션 시작을 별도 절차로 처리한다.

이후 공개 배송사 자료도 필요해졌을 때만 Web Gate와 Egress 경로를 추가한다. 사내 조회 도구를 추가했다는 이유로 일반 인터넷 접근까지 허용하지 않는다. 아래는 이 요구를 연결하는 설계이며, 확장 구성의 실제 실행 완료를 뜻하지 않는다.

| 구성 위치 | 제작자가 정하는 값 | 연결되는 기능 |
|---|---|---|
| Connector 리소스·프로젝트 확장 코드 | `order_id`만 받는 고정 조회, 입력 schema, 반환 필드·크기 | Private Connector |
| Blueprint의 tools / secrets | 노출 도구와 Connector별 secret 이름의 연결 | Tool Port, Credential Broker |
| Egress 리소스·Blueprint egress/web/fence | 허용 목적지, 크기 상한, 외부 접근 여부, 요구 집행 수준 | Egress Proxy, Web Gate, Tool Fence |
| Knowledge 리소스·Blueprint knowledge | 인덱스와 버전, 검색 조건 | Knowledge Index |
| Cache 리소스·Blueprint cache | 읽기 전용 작업 유형, TTL | Result Cache |
| Shield 리소스 | 출처 구분·입력 검사·출력 PII/secret/경로 검사 | Input/Output Shield |

이 표는 구성 연결도다. 여기서 새 YAML 필드나 비공개 API를 지원되는 문법처럼 만들지 않는다. HC01의 실제 파일 외에 이 확장 구성의 완성 YAML과 실제 연결은 후속 수용 대상이다. `Credential Broker`를 모델의 시스템 프롬프트에 키를 넣는 방식으로 구현하면 안 된다.

## 구성 순서

1. 먼저 사내 API를 호출하는 프로젝트 Connector를 만든다. 자유 SQL/URL이 아니라 `lookup_order(order_id)`처럼 제한된 기능과 schema를 정의한다.
2. Broker에 실제 secret을 보관하고 Connector와 secret 이름을 매핑한다. Codex 환경에는 필요한 비민감 변수만 전달한다.
3. Blueprint의 Tool Port에 그 Connector 도구를 추가한다. Policy는 허용된 order ID 범위·동작을 판정하고, 응답은 반환 필드 allowlist와 Input Shield를 통과시킨다.
4. 인터넷 자료가 필요할 때만 Web Gate를 켜고 Proxy 경유·우회 방지 수준을 확인한다. 환경 변수만 설정한 상태를 네트워크 강제라고 하지 않는다.
5. 검색 자료를 Knowledge Index v1으로 게시한다. 질의 변환·검색·정렬·선택·출처 정규화는 프로젝트 검색 Backend의 책임까지 명시한다. 검색 방식 이름만 나열해 모두 구현됐다고 하지 않는다.
6. 결과 캐시는 읽기 전용 요청에만 붙인다. Blueprint hash·정규화 입력·데이터 버전·Plugness 버전으로 구분한다. 쓰기 효과를 캐시하지 않는다.

## 요청 한 건이 흐르는 경로

```text
조사 Brief → Codex
  → Tool Port의 제한된 조회 도구
  → Policy + 현재 Live 판정
  → Connector ── Broker에서 secret 수령 ── 내부 서비스
  → 반환 필드/크기 제한 → Input Shield → Working Context
  → 근거와 함께 답변 → Check/Output Shield → Artifact/Delivery
```

문서 검색은 `Knowledge Index → 버전·문서 ID·chunk 위치 → Shield → Context` 경로다. 캐시 적중 시에도 올바른 Domain과 데이터 버전인지 검사한다.

## 실행 중 구성을 바꾸는 장면

- key v1→v2: 같은 Agent를 다시 만들지 않고 **다음 Connector 호출(P1)**이 새 키를 받는다. 모델은 어느 키도 보지 않는다.
- 반환 필드·allowlist 축소: **다음 외부 호출 판정(P1)**부터 반영한다.
- Codex Web Gate 차단: **다음 turn(P2)**의 sandbox 구성으로 반영한다. 내장 도구를 P1 hook으로 가로챈 척하지 않는다.
- index v2 게시: 현재 세션의 v1은 유지하고 **새 세션(P4)**부터 채택한다.
- cache TTL/purge: **다음 조회(P3)**의 결과로 확인한다.

## 확인해야 할 산출물

Connector 요청/응답·실제 upstream 횟수, secret 비노출, index/document 버전, 캐시 키, Codex 입력의 출처 경계, 최종 인용을 함께 남긴다. 즉 “모델이 좋은 답을 했다”가 아니라 **데이터 접근 하네스가 제한된 경로를 강제했는지**가 성공 기준이다.

사용 기능: F06–F08, F11–F16, F22, F25, F28, F30, F32. HC01의 Domain/Workcell/Brief/Instance/Check/Ledger를 그대로 사용한다. 현재 전체 실제 Codex 경로는 admission 차단 상태다.
