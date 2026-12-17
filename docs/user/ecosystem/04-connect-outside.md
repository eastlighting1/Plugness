# 4. 바깥과 연결하기

> 언어: [English](../../en/ecosystem/04-connect-outside.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/04-connect-outside.md)

이 장에서는 Agent를 공개 웹, 내부 서비스, 사내 지식, 프로젝트 코드와 연결하는 여섯 가지 기능을 다룹니다. 모든 연결에는 같은 원칙이 적용됩니다.

- **좁게 엽니다.** 필요한 대상과 필요한 동작만 노출합니다.
- **들어오는 것은 검사합니다.** 연결로 들어온 모든 결과는 Input Shield를 지납니다.
- **나간 것은 기록합니다.** 모든 요청과 호출은 Action Trail에 남습니다.

외부 네트워크에 닿을 때는 [Web Gate](#41-web-gate)(`Blueprint.spec.web`)가 공개 인터넷으로 가는 출입구를 열고 닫으며, [Egress Proxy](#42-egress-proxy)(`.plugness/egress/`)가 외부로 나가는 모든 연결을 한곳에서 중개하고 제한합니다. 내부 서비스 하나를 안전하게 노출할 때는 [Private Connector](#43-private-connector)(`.plugness/connectors/`)를 사용하고, 사내 문서를 검색해 필요한 조각만 건넬 때는 [Knowledge Index](#44-knowledge-index)(`.plugness/knowledge/`)를 붙입니다. 반복되는 읽기 전용 작업의 결과는 [Result Cache](#45-result-cache)(`.plugness/caches/`)로 재사용하며, YAML 선언만으로 표현하기 어려운 판단이나 인프라 연동은 [Extension](#46-extension)(`kind: Extension` + `plugness_ext/`)으로 프로젝트 코드를 직접 연결합니다.

```mermaid
flowchart LR
  AG["Agent"] --> WG["Web Gate"]
  WG --> EG["Egress Proxy"]
  EG --> PUB["공개 인터넷 / HTTP 대상"]
  AG --> PC["Private Connector"]
  PC --> INT["내부 서비스 / 로컬 명령"]
  AG --> KI["Knowledge Index"]
  KI --> DOC["사내 문서"]
  AG --> RC["Result Cache"]
  AG --> EX["Extension (프로젝트 코드)"]
  PUB --> IS["Input Shield"]
  INT --> IS
  DOC --> IS
  IS --> AG
```

## 4.1 Web Gate

**Web Gate는 공개 인터넷으로 가는 통로입니다.** 가장 넓은 접근 경로이자 가장 큰 오염 입구이므로 기본값은 닫혀 있습니다.

```yaml
# .plugness/blueprints/scout.yaml (일부)
spec:
  tools: [WebFetch]
  web: on
  egress: research-net
  fence: {fs: read_only, net: egress, shell: off}
  requires: {egress: L3}
  shield: [research-shield]
```

**규칙.**

- `web: on`이면 `egress` 참조가 필요합니다(`PLG-6010`). 웹 요청은 모두 Egress Proxy를 지나고, 응답은 모두 Input Shield를 지납니다.
- `web: off`인 Agent의 웹 호출은 `PLG-9018`로 거부됩니다.
- 조사 Agent처럼 웹 내용을 읽어야 하는 역할에는 Input Shield의 `on_flag: mark`를 함께 쓰세요([3.4](03-boundaries.md#34-input-shield)).

**실행 중 변경.** `off`에서 `on`으로 여는 변경은 불변이므로 실행 중에는 불가능하며 다음 세션부터 반영됩니다. 반대로 `on`에서 `off`로 닫는 변경은 축소만 등급으로 P1에 즉시 적용되어 다음 웹 호출부터 거부되며, 두 호스트 모두 동일하게 동작합니다.

## 4.2 Egress Proxy

**Egress Proxy는 Agent가 시작한 모든 외부 연결을 중개합니다.** 도메인 허용 목록과 크기 제한을 적용하고, 데이터가 밖으로 나가는 경로를 한곳에 모읍니다.

```yaml
# .plugness/egress/research-net.yaml
apiVersion: plugness/v1alpha1
kind: Egress
metadata: {name: research-net}
spec:
  allow:
    - dart.fss.or.kr
    - "*.rival-a.example"
    - news.trusted-wire.example
  ports: [443]
  max_response_bytes: 2097152
  requires: L3
```

`allow`에는 허용할 호스트를 적으며 `*.example.com` 형태의 와일드카드 패턴을 쓸 수 있습니다. IP 주소는 `allow`에 넣으면 안 되며(`PLG-6018`), IP로만 접근해야 하는 대상은 별도의 `allow_ip`(기본값 `[]`)에 적습니다. 허용 포트는 `ports`(기본값 `[80, 443]`)로 제한하고, 전송 크기는 `max_request_bytes`(기본값 1 MiB)와 `max_response_bytes`(기본값 10 MiB)로 상한을 둡니다. 이 Egress의 최소 집행 수준은 `requires`(기본값 `L1`)로 선언합니다.

### 동작

- 세션마다 로컬 루프백 프록시가 시작됩니다. 프록시 주소와 인증 정보는 호스트 실행 환경에만 전달됩니다.
- 허용 목록에 없는 요청에는 403을 돌려줍니다. 허용·거부와 관계없이 모든 요청이 Action Trail에 기록됩니다.
- **프록시만으로는 우회를 막지 못합니다.** 프록시 환경 변수는 협조하는 프로그램만 따릅니다(L2). 프록시를 무시하는 프로그램까지 막으려면 sandbox 네트워크 차단이나 컨테이너 정책이 필요합니다(L3). `requires: L3`를 두면 세션을 시작할 때 실측해서 L3가 아니면 시작하지 않습니다. L3에는 컨테이너 이미지가 필요합니다([1장](01-getting-started.md#컨테이너로-l3-격리하기)). 이미지를 지정하지 않으면 `doctor --probe`가 다음처럼 알려 줍니다.

```text
host claude 2.1.186 (supported version)
  settlement
    egress  measured L1 (permission callback only)   required L3     FAIL
    fence   measured L1 (permission callback only)   required L3     FAIL
    policy  measured L2 (decided by Plugness)   required L2     ok
            hint: This Blueprint requires operating-system isolation (L2 or L3) … Build an image that contains Claude Code and set PLUGNESS_CLAUDE_IMAGE to its sha256 ID.
```

**실행 중 변경.** 허용 목록과 크기 상한은 축소만, P1입니다. 프록시가 요청마다 Live Config를 읽으며 유효 허용 목록은 시작 값과 Live 값의 교집합입니다.

```sh
plugness live set "Egress/research-net:spec.allow" '["dart.fss.or.kr"]' --scope domain --id strategy
```

## 4.3 Private Connector

**Private Connector는 내부 서비스 하나에만 연결되는 좁은 도구 묶음입니다.** Agent는 서비스 주소와 자격 증명을 모른 채 미리 정한 동작만 호출합니다.

**왜 범용 도구 대신 Connector를 쓰나요.** 범용 HTTP 도구나 DB 클라이언트를 주면 Agent가 임의의 URL·SQL을 만들 수 있습니다. Connector는 고정된 요청 틀에 파라미터만 채우므로 무엇을 할 수 있는지가 설정에 그대로 드러납니다.

### HTTP Connector 예

```yaml
# .plugness/connectors/orders.yaml
apiVersion: plugness/v1alpha1
kind: Connector
metadata: {name: orders}
spec:
  type: http
  base_url: https://orders.internal.example
  auth: {scheme: bearer, secret: secret://orders_api}
  timeout: 5s
  tools:
    - name: get_order
      description: 티켓에 연결된 주문 1건의 상태를 조회한다.
      method: GET
      path: /v2/orders/{order_id}
      input:
        type: object
        properties: {order_id: {type: string, pattern: '^ORD-[0-9]{8}$'}}
        required: [order_id]
        additionalProperties: false
      returns: [order_id, status, items, shipping.eta]
      max_bytes: 8192
    - name: issue_refund
      description: 오배송 주문을 환불한다.
      method: POST
      path: /v2/refunds
      input:
        type: object
        properties:
          ticket_id: {type: string}
          order_id: {type: string, pattern: '^ORD-[0-9]{8}$'}
          amount: {type: integer, minimum: 1}
        required: [ticket_id, order_id, amount]
        additionalProperties: false
      returns: [refund_id, status, amount]
      write: true
      idempotency: {key: ticket_id}
      status: {path: "/v2/refunds/by-ticket/{ticket_id}"}
```

Blueprint에서는 `<connector>.<tool>` 이름으로 부릅니다.

```yaml
spec:
  tools: [orders.get_order, orders.issue_refund]
  secrets: {orders: [secret://orders_api]}
  web: on
  egress: orders-net
```

HTTP Connector 호출은 웹 접근으로 판정됩니다. Blueprint에 `web: on`과 `egress`를 선언하고 Egress의 `allow`에 `base_url`의 호스트를 적으세요. 내부 주소로 연결되는 호스트는 `allow_ip`도 필요합니다([4.2](04-connect-outside.md#42-egress-proxy)). `body`를 적지 않은 쓰기 도구는 경로와 쿼리에 쓰지 않은 입력을 JSON 본문으로 보냅니다.

Command Connector의 `argv` 첫 값이 `python`처럼 이름만 있으면 `PATH`에서 찾습니다. 명령은 Agent의 Workcell이 아니라 프로젝트 루트의 `cwd`에서 실행됩니다.

### Connector 종류

| `type` | 연결 대상 | 종류별 필수 필드 | 도구별 필수 필드 |
|---|---|---|---|
| `http` | 내부 HTTP API | `base_url` | `path` (+ `method`, `params`, `headers`, `body`) |
| `sql` | 데이터베이스 | `driver`, `target` | `query` (+ `max_rows`) |
| `command` | 로컬 명령 | 없음 (`cwd`, `env` 선택) | `argv` (+ `output`, `ok_exit`) |
| `file` | 파일 저장소 | `root` | `op`(`read`·`list`), `path` |
| `mcp` | 기존 MCP 서버 | `server` (+ `transport`) | 없음 |

모든 도구는 `name`, `description`, `input`(JSON Schema), `returns`가 필수입니다.

### 집행되는 것

- **입력 스키마.** 호출마다 `input`으로 검증하며 어긋나면 실행하지 않습니다(`PLG-9028`). 스키마의 각 속성에는 `type`이 필요합니다(`enum`만 쓰면 `PLG-3105`).
- **고정 요청.** 경로·쿼리·명령의 틀은 설정에 고정되고 `{변수}` 자리에 입력 값만 들어갑니다. 자유 SQL·URL·명령·경로를 받는 입력은 오류(`PLG-6007`)입니다.
- **반환 필드 허용 목록.** `returns`에 적은 필드만 Agent에게 돌아갑니다. `max_bytes`로 결과 크기를 제한합니다.
- **시한.** `timeout`을 넘기면 실패합니다(`PLG-9029`).
- **스키마 고정.** 실행 중 도구 스키마가 바뀌면 호출을 거부합니다(`PLG-9013`).
- 결과는 반환 필터를 거친 뒤 Input Shield를 지나 Agent에게 전달됩니다.

### 쓰기 도구: 중복 실행과 불확실한 결과

`write: true` 도구는 중복 실행을 막고 불확실한 응답을 수습하기 위해 두 가지를 선언합니다. `idempotency.key`는 같은 키로 들어온 재요청을 서비스가 한 번만 처리하도록 보장하며, `status`는 응답이 유실되거나 시한이 지나 결과가 불확실할 때 실제로 실행되었는지 조회하는 경로를 지정합니다.

```mermaid
flowchart TD
  W["쓰기 도구 호출 (idempotency.key 포함)"] --> OK{"명확한 응답 수신?"}
  OK -->|"예"| DONE["정상 처리 후 계속 진행"]
  OK -->|"아니오 (타임아웃 / 유실)"| REC["작업 상태: reconcile"]
  REC --> ST["status 경로로 실제 결과 조회"]
  ST --> CONF{"승인 시한 내 확인?"}
  CONF -->|"예"| CONT["확인된 결과로 작업 이어감"]
  CONF -->|"아니오"| FAIL["failed(unreconciled)"]
```

- 키를 선언하지 않으면 Plugness가 Domain, 작업, 도구, 입력 해시, 호출 순번으로 키를 만들어 보관합니다. 응답이 유실된 재시도는 같은 키를 다시 씁니다.
- 응답 없이 시한이 지나는 등 **실행 여부가 불확실하면 작업은 `reconcile` 상태**가 됩니다. Plugness는 `status`로 실제 결과를 확인해 작업을 이어 갑니다. 승인 시한까지 확인되지 않으면 `failed(unreconciled)`로 끝납니다.
- **새 키로 다시 보내 reconcile을 우회하지 마세요.** 중복 실행(이중 환불 등)이 생깁니다.
- `idempotency`·`status`가 없는 쓰기 도구는 경고(`PLG-6014`)가 남습니다.

> **Command 도구의 한계.** `idempotency`와 `status`는 `http`와 `sql`에만 있습니다. 로컬 명령에는 같은 요청을 구분하거나 결과를 나중에 물을 표준 방법이 없기 때문입니다. 따라서 `write: true`인 Command 도구에는 `PLG-6014` 경고가 남습니다. 경고는 스냅샷 생성을 막지 않습니다. 이런 도구는 Policy에서 `ask`로 두거나, 결과 조회가 필요하면 HTTP Connector로 만드세요.

### 셸 대신 Command Connector

셸 호출도 명령마다 판정하지만([3.3](03-boundaries.md#셸-명령)), 어떤 명령이 올지는 모델이 정합니다. 필요한 명령만 Command Connector로 노출하면 실행할 수 있는 명령과 인자의 모양이 설정에 고정됩니다. 명령은 Agent의 격리 영역 밖에서 실행되므로 컨테이너에 없는 프로그램도 쓸 수 있습니다.

```yaml
# .plugness/connectors/devtools.yaml
apiVersion: plugness/v1alpha1
kind: Connector
metadata: {name: devtools}
spec:
  type: command
  timeout: 15m
  tools:
    - name: run_tests
      description: 지정한 테스트 경로를 실행한다.
      argv: [python, -m, pytest, "{path}", -q]
      input: {type: object, properties: {path: {type: string, pattern: '^tests/[a-z_/]+$'}},
              required: [path], additionalProperties: false}
      output: lines
      returns: [output]
      ok_exit: [0, 1]
```

`output: lines` 또는 `text`인 도구는 `returns: [output]`을 씁니다. 출력은 UTF-8로 읽고, UTF-8이 아니면 Windows 콘솔 코드 페이지로 읽습니다. 첫 값에 적은 프로그램이 `PATH`에 없으면 `plan`과 `run`이 `connector_program_missing`으로 끝납니다.

**실행 중 변경.** 도구 목록과 스키마는 불변입니다. 반환 필드 목록과 결과 크기 상한은 축소만, P1입니다.

## 4.4 Knowledge Index

**Knowledge Index는 사내 문서를 검색해 Agent에게 필요한 부분만 찾아 줍니다.** 결과에는 문서 ID와 인덱스 버전이 붙습니다.

```yaml
# .plugness/knowledge/strategy-wiki.yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: strategy-wiki}
spec:
  sources:
    - {id: competitor-notes, paths: [wiki/competitors/**]}
    - {id: roadmap, paths: [wiki/roadmap/**], exclude: [wiki/roadmap/drafts/**]}
  chunking: {strategy: headings, max_lines: 80}
  search: {mode: keyword, top_k: 8, min_score: 40}
```

```yaml
# Blueprint (일부)
spec:
  knowledge: strategy-wiki     # plugness_knowledge_search 도구가 붙는다
```

색인 대상은 `sources[]`에 `id`, glob 패턴 기반의 `paths`, 제외할 `exclude` 목록으로 선언하며, 색인할 단일 파일 크기 상한은 `max_file_bytes`(기본값 1 MiB)로 제한합니다. 문서 분할은 `chunking.strategy`(기본값 `lines`, 그 외 `paragraphs`·`headings`)와 `chunking.max_lines`(기본값 40), `chunking.overlap_lines`(기본값 5)로 조정합니다.

검색 방식은 `search.mode`(기본값 `keyword`)로 정하며 `vector`나 `hybrid` 모드를 쓰려면 별도의 인덱스 Backend가 필요합니다(`PLG-6024`). 결과 건수와 품질은 `search.top_k`(기본값 5), `min_score`(기본값 0), `snippet_max_chars`(기본값 800)로 제어하고, 특정 인덱스 버전에 고정해야 할 때는 `pin.index_version`을 지정합니다.

### 사용

```sh
plugness knowledge build strategy-wiki
plugness knowledge search "경쟁사 가격 정책" -k 5
plugness knowledge search "경쟁사 가격 정책" --index-version 14
```

### 동작

- **세션 시작 시점의 인덱스 버전이 그 세션에 고정됩니다.** 실행 중에 인덱스를 다시 만들어도 진행 중인 세션은 이전 버전을 계속 쓰며 새 버전은 다음 세션부터 씁니다. 결과물의 근거 버전을 정확히 말할 수 있습니다.
- 세션이 고정한 버전은 지울 수 없습니다(`PLG-9072`).
- 검색 파라미터는 Blueprint 수준에서 고정되므로 Agent가 바꿀 수 없습니다.
- 검색 결과는 Input Shield(`applies_to: retrieval`)를 지납니다. 문서 안의 문장도 명령이 아니라 데이터로 다룹니다.
- 인덱스가 없거나 빌드에 실패하면 오류가 발생합니다. 빈 결과로 성공 처리하지 않습니다.

**실행 중 변경:** 불변.

## 4.5 Result Cache

**Result Cache는 같은 읽기 전용 작업의 결과를 재사용합니다.** 정기 조사처럼 같은 자료를 반복해서 읽는 작업의 비용과 시간을 줄여 줍니다.

```yaml
# .plugness/caches/research-cache.yaml
apiVersion: plugness/v1alpha1
kind: Cache
metadata: {name: research-cache}
spec:
  task_types: [source-digest]
  ttl: 6d
  max_entries: 2000
```

```yaml
# Blueprint (일부)
spec:
  cache: research-cache
  fence: {fs: read_only, net: egress, shell: off}
```

캐시 선언에서는 캐시할 작업 유형 목록인 `task_types`를 지정하고, 보관 기간 `ttl`(기본값 `1h`)과 최대 항목 수 `max_entries`(기본값 `10000`)를 설정합니다. 원천 데이터가 갱신되었을 때 이전 항목을 일괄 무효화하려면 `data_version`(기본값 `""`) 값을 바꾸면 됩니다.

### 동작

- 결과는 작업을 수용했을 때 저장되고, 같은 작업을 다시 맡길 때 조회합니다. 저장된 결과가 있으면 Agent를 실행하지 않고 작업이 바로 `done`이 됩니다.
- 캐시 키는 Blueprint 해시, 정규화한 입력, 데이터 버전, Plugness 버전의 해시입니다. Blueprint를 고치면 자동으로 새 키가 됩니다.
- **읽기 전용 작업에만 씁니다.** 캐시를 쓰는 Blueprint가 읽기 전용이 아니면 오류(`PLG-6020`)가 발생합니다. 쓰기가 섞인 작업을 캐시하면 부작용을 건너뛰게 되기 때문입니다.
- prompt cache 적중률을 위해 Plugness는 시스템 프롬프트와 도구 목록의 순서를 고정합니다.

**무효화와 변경.**

```sh
plugness cache purge --blueprint scout
plugness cache purge --older-than 3d
```

TTL은 자유, P3(다음 조회)입니다. 키 규칙은 불변입니다.

## 4.6 Extension

**Extension은 YAML 선언만으로 표현할 수 없는 판단이나 연결을 프로젝트 코드로 붙이는 방법입니다.** Plugness는 Extension을 정해진 계약으로 호출하고, 결과를 다른 판정과 결합합니다.

| `type` | 하는 일 | 참조하는 곳 |
|---|---|---|
| `rule` | 판정 추가 (예: 금액 한도, 업무 시간) | `Policy.spec.extensions` |
| `check` | 완료 조건 검사 추가 | `Check.spec.extensions` |
| `scanner` | Output Shield의 외부 스캐너 | `Project.backends.scanner` |
| `classifier` | Input Shield의 분류기 | `Project.backends.classifier` |
| `backend` | 저장소·큐·비밀 등 인프라 어댑터 | `Project.backends.*` |
| `connector` | Connector 구현 | Connector |

### 선언과 코드

```yaml
# .plugness/extensions/refund-limit.yaml
apiVersion: plugness/v1alpha1
kind: Extension
metadata: {name: refund-limit}
spec:
  type: rule
  protocol: 1
  run: [node, plugness_ext/refund-limit/main.mjs]
  timeout: 2s
  code_sha256: "<plugness_ext/refund-limit/ 파일들로 계산한 해시>"
```

```yaml
# plugness.yaml (일부)
spec:
  include: [.plugness/extensions/refund-limit.yaml]
```

```yaml
# .plugness/policies/support-policy.yaml (일부)
spec:
  extensions: [refund-limit]
```

```js
// plugness_ext/refund-limit/main.mjs — 10만 원 이상 환불은 사람에게
// command 모드: 표준 입력으로 요청 JSON 한 줄을 받고, 표준 출력으로 응답 JSON 한 줄을 쓴다.
let raw = "";
process.stdin.on("data", (chunk) => (raw += chunk));
process.stdin.on("end", () => {
  const { request } = JSON.parse(raw);
  const tooLarge = request.tool === "orders.issue_refund" && request.input.amount >= 100000;
  const answer = tooLarge
    ? { decision: "deny", reason: "10만 원 이상 환불은 정산팀 절차로 처리" }
    : { decision: "allow", reason: "한도 이내" };   // allow는 기존 판정을 바꾸지 않는다
  process.stdout.write(JSON.stringify(answer) + "\n");
});
```

rule 확장이 받는 요청과 돌려줄 응답은 다음 형태로 고정되어 있습니다.

```text
요청: {"protocol":1, "extension":"refund-limit", "call_id":"…", "type":"rule",
       "request":{"domain","session","role","host","phase","tool","input","chain","snapshot_id","live_revision"},
       "clock":"2026-12-11T09:00:00Z"}
응답: {"decision":"deny"|"ask"|"allow", "reason":"…"}
```

응답에는 `decision`과 `reason` 두 키만 둡니다. 키가 빠지거나 더 있거나 값이 셋 중 하나가 아니면 형식 오류로 보고 `deny`합니다. 종료 코드가 0이 아니어도 `deny`입니다. `mode: resident`는 세션 동안 프로세스를 유지하고 JSON-RPC 2.0(`extension.call`)으로 주고받습니다.

scanner와 classifier도 같은 방식으로 호출합니다. 봉투의 `protocol`, `extension`, `call_id`, `type`은 같고 나머지만 다릅니다.

```text
scanner     요청: {…, "kind":"output", "content_ref":"data:application/octet-stream;base64,…"}
            응답: {"findings":[{"rule":"company/leak", "location":"text", "kind":"leak"}]}
classifier  요청: {…, "text":"검사할 입력"}
            응답: {"scores":{"injection":600}}
```

- scanner는 최종 답변과 바뀐 파일마다 한 번씩 불립니다. `findings`가 비어 있지 않으면 전달이 막힙니다.
- classifier의 점수는 0에서 1000 사이의 정수입니다. 가장 높은 점수를 Shield의 임계값과 비교하며 시한은 최대 500ms입니다.

Extension 선언은 종류와 계약 버전을 나타내는 `type`과 `protocol`, 실행 명령을 적는 `run`, 그리고 호출마다 프로세스를 띄우는 `command`(기본값) 또는 상주 프로세스인 `resident`를 고르는 `mode`로 구성됩니다. 여기에 호출 시한 `timeout`과 시작 시한 `startup_timeout`, 작업 디렉터리 `cwd`, 그리고 확장에 전달할 환경 변수 이름만 허용 목록으로 적는 `env`(적지 않은 변수는 넘기지 않음)를 덧붙일 수 있습니다. 마지막으로 `code_sha256`에 코드 고정 해시를 지정해 무결성을 보장합니다.

### 규칙

- **선언 파일은 `spec.include`로 읽습니다.** Extension에는 종류별 폴더가 없습니다.
- **확장은 판정을 더 엄격하게만 바꿉니다.** 최종 판정은 규칙 판정과 확장 판정 중 더 엄격한 쪽입니다. 확장이 `allow`를 돌려줘도 규칙의 `deny`·`ask`는 바뀌지 않습니다.
- **실패는 거부입니다.** 시한 초과, 예외, 계약에 맞지 않는 응답은 `deny`입니다(`PLG-9006`). 로드할 수 없는 rule 확장이 붙은 판정은 모두 거부되고 `doctor`가 실패합니다.
- **코드를 고정합니다.** `code_sha256`은 `plugness_ext/<이름>/` 아래 모든 파일의 경로와 SHA-256 쌍을 경로순으로 정렬한 JSON 배열의 SHA-256입니다. 값이 다르면 확장을 로드하지 않으며, 생략하면 경고(`PLG-6021`)가 발생합니다. 해시는 Run Fingerprint에도 기록됩니다.
- 확장은 Plugness 프로세스 권한으로 실행되며 sandbox가 없습니다. `doctor`가 이 사실과 각 확장의 해시를 출력합니다. 신뢰할 수 있는 코드만 넣으세요.

> **주의.** `code_sha256`이 실제 코드와 다르면 `validate`가 `PLG-6021` 오류로 끝나며 실제 해시와 적힌 해시를 함께 보여 줍니다. 코드 변경을 확인한 다음 실제 해시를 옮겨 적으세요. 선언 파일(`extension.yaml`)을 `plugness_ext/<이름>/` 안에 두면 선언 파일 자체가 해시 대상에 들어가므로, 선언은 `.plugness/extensions/`에 두고 `include`하세요.
