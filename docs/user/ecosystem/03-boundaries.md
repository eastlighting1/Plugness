# 3. 경계 정하기

> 언어: [English](../../en/ecosystem/03-boundaries.md) | **한국어** | [简体中文](../../zh-CN/ecosystem/03-boundaries.md)

이 장에서는 Agent가 **닿을 수 있는 범위**, **할 수 있는 행동**, **보고 내보내는 내용**을 제한하는 기능을 다룹니다.

| 기능 | 질문 | 판단 단위 |
|---|---|---|
| [집행 수준](#31-집행-수준-l0l3) | 이 호스트에서 이 통제가 실제로 집행되나요? | 세션 시작 |
| [Tool Fence](#32-tool-fence) | 어느 도구·경로·네트워크에 닿을 수 있나요? | 세션 전체 |
| [Action Policy](#33-action-policy) | 이 인자로 이 호출을 해도 되나요? | 호출 1건 |
| [Input Shield](#34-input-shield) | 들어오는 내용이 명령처럼 작동하지 않나요? | 입력 1건 |
| [Output Shield](#35-output-shield) | 내보내는 결과에 비밀·개인정보·허용 밖 변경이 없나요? | 결과물 1건 |
| [Credential Broker](#36-credential-broker) | 자격 증명이 Agent에게 보이지 않나요? | 커넥터 호출 1건 |
| [Project.limits](#37-projectlimits-조직의-바닥선) | 어떤 팀 설정도 넘을 수 없는 선은 무엇인가요? | 설정 검증 |

세 가지 원칙이 이 장 전체에 적용됩니다.

- **기본은 거부입니다.** 규칙이 없는 요청, 검사기 오류, 확장 코드의 타임아웃은 모두 거부됩니다.
- **판정은 모델 밖에서 합니다.** 프롬프트에 적은 금지 문장은 통제가 아닙니다.
- **더 엄격한 쪽이 이깁니다.** 여러 판정이 겹치면 `deny > ask > allow` 순으로 더 엄격한 판정을 따릅니다.

## 3.1 집행 수준 L0–L3

**선언한 통제가 호스트에서 실제로 얼마나 강하게 집행되는지를 네 단계로 측정합니다.** Plugness가 직접 막을 수 없는 통제(파일 시스템, 네트워크)는 호스트와 OS의 능력에 달려 있기 때문입니다.

| 수준 | 뜻 | 예 (네트워크) |
|---|---|---|
| L0 | 집행 없음 | 선언만 있음 |
| L1 | hook에서 검사 | Claude 웹 도구의 URL을 hook에서 검사 |
| L2 | 협조하는 프로그램만 따름 | 프록시 환경 변수. 무시하는 프로그램은 우회 가능 |
| L3 | OS·네트워크 수준 집행 | sandbox 네트워크 차단, 컨테이너 정책으로 프록시만 허용 |

### 요구 수준 선언

```yaml
# plugness.yaml (일부) — 프로젝트 전체의 최소 수준
spec:
  requires:
    fence: L3
```

```yaml
# Blueprint (일부) — 이 역할의 최소 수준
spec:
  requires: {fence: L3, egress: L3, policy: L2}
  on_unavailable: reject_assignment
```

| 항목 | 대상 |
|---|---|
| `requires.fence` | 파일 시스템·셸 경계([3.2](#32-tool-fence)) |
| `requires.egress` | 외부 네트워크 경계([4.2](04-connect-outside.md#42-egress-proxy)) |
| `requires.policy` | 호출 전 판정이 인자 단위로 이뤄지는 정도([3.3](#33-action-policy)). Plugness가 직접 판정하는 호출은 L2이며 두 호스트 모두 L2까지 가능합니다 |

- Blueprint의 요구 수준이 Project의 요구 수준보다 낮으면 오류(PLG-6008)가 발생합니다.
- `Project.requires.hosts`로 호스트 버전 범위를 정할 수 있습니다: `codex: {min: 0.175.0}`.

### 측정

```sh
plugness doctor --host codex --probe --require L3
```

`doctor --probe`는 해당 호스트·버전·설정에서 차단이 실제로 일어나는지 시험합니다. 결과는 `measured`, `failed`, `unknown` 중 하나입니다. 측정 결과는 실행 파일, manifest, 설정의 지문과 함께 보존합니다. 호스트 버전이나 설정이 바뀌면 과거 측정은 새 구성의 증거가 되지 않습니다.

**측정이 요구보다 낮으면.**

| `on_unavailable` | 결과 |
|---|---|
| `reject_assignment` (기본) | 세션을 시작하지 않습니다. 할당 거절은 정상적인 결과이며 실행 성공이 아닙니다 |
| `warn` | 경고를 남기고 시작합니다. 보안 역할에는 쓰지 마세요 |

호스트가 Plugness를 거치지 않고 시작한 세션은 Plugness가 막을 수 없습니다. 이 경우 hook이 모든 호출을 거부합니다(PLG-9008, PLG-9010).

> **주의.** 측정이 `failed`나 `unknown`이면 요구 수준을 낮춰 우회하지 말고 실패한 통제를 고치세요. 검토자처럼 "읽기만 해야 하는" 역할일수록 L3를 요구하고 `reject_assignment`를 두는 것이 안전합니다.

## 3.2 Tool Fence

**Fence는 Agent가 닿을 수 있는 대상(파일 경로, 셸, 네트워크)을 정합니다.** 호출의 내용은 판단하지 않으며, 내용 판단은 [Action Policy](#33-action-policy)가 담당합니다.

```yaml
spec:
  fence:
    fs: workcell      # read_only | workcell | paths
    shell: off        # on | off
    net: off          # off | egress
    paths: []         # fs: paths일 때 허용 경로
```

| 필드 | 값 | 기본 | 뜻 |
|---|---|---|---|
| `fs` | `read_only` | | 쓰기 불가. 쓰기 도구를 `tools`에 넣으면 PLG-6001 |
| | `workcell` | ✔ | 자기 [Workcell](02-define-agents.md#27-workcell) 안에서만 읽기·쓰기 |
| | `paths` | | `paths`에 적은 경로만. 프로젝트 루트와 공유 경로 밖은 PLG-6026 |
| `shell` | `on` / `off` | `off` | 셸 도구 사용 여부. `off`인데 셸 도구를 쓰면 PLG-6012 |
| `net` | `off` / `egress` | `off` | `egress`면 [Egress Proxy](04-connect-outside.md#42-egress-proxy)를 거쳐서만 나갑니다. Egress 참조가 없으면 PLG-6010 |

**호스트별 적용.** Fence는 세션 시작 시 호스트 옵션으로 적용됩니다. 파일 도구의 경로는 두 호스트 모두 호출마다 검사합니다(L1). Codex의 셸 명령은 추가로 OS sandbox 안에서 실행됩니다. 더 강한 격리가 필요하면 Blueprint에 `requires: {fence: L3}`를 적고 컨테이너 이미지를 지정하세요([1장](01-getting-started.md#컨테이너로-l3-격리하기)). 그러면 호스트 전체가 컨테이너에서 실행됩니다.

**위반.** Fence 밖의 호출은 PLG-9017로 거부됩니다.

**실행 중 변경:** Fence 자체는 불변입니다. 실행 중에 좁히려면 Action Policy를 좁히세요.

## 3.3 Action Policy

**Policy는 도구 호출 1건마다 `allow`(허용), `ask`(사람 승인 요청), `deny`(거부) 중 하나를 판정합니다.** Fence가 "어디에 닿는가"라면 Policy는 "이 인자로 이 행동을 해도 되는가"를 판단합니다.

```yaml
# .plugness/policies/code-policy.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: code-policy}
spec:
  rules:
    - {id: read-any, tool: Read, decide: allow}
    - {id: write-src, tool: Write, decide: allow,
       match: {arg: {pointer: /file_path, glob: "src/**"}}}
    - {id: git-readonly, tool: Bash, decide: allow,
       match: {argv: [git, {any: [status, diff, log]}, "**"]}}
    - {id: no-force-push, tool: Bash, decide: deny,
       match: {argv: [git, push, "**"]}, reason: 푸시는 사람이 한다}
```

### 판정 순서

1. Domain 일치 확인 (다르면 즉시 거부, PLG-9009)
2. Tool Port에 있는 도구인지 확인 (없으면 PLG-9016)
3. Fence 확인 (밖이면 PLG-9017)
4. **규칙 평가**: Blueprint의 `policy` 목록 순서, 그 안의 `rules` 순서대로 확인해 **처음 일치하는 규칙**을 적용합니다. 일치하는 규칙이 없으면 `deny`(PLG-9007)입니다.
5. 확장 규칙(Extension)이 있으면 함께 평가해 더 엄격한 쪽을 적용합니다.
6. Live Config의 정책이 있으면 함께 평가해 더 엄격한 쪽을 적용합니다.
7. 판정을 Action Trail에 기록합니다. **기록에 실패하면 거부합니다**(PLG-9005).

### 규칙의 구성

| 키 | 필수 | 뜻 |
|---|---|---|
| `id` | ✔ | 프로젝트 안에서 유일한 규칙 ID. 판정 기록에 `rule:<id>`로 남습니다 |
| `tool` | ✔ | 정확한 도구 이름. 와일드카드 불가 |
| `decide` | ✔ | `allow`, `ask`, `deny` |
| `match` | | 조건. 없으면 그 도구의 모든 호출에 적용 |
| `reason` | | 호스트와 사람에게 돌려줄 설명 |

기본 판정을 바꾸는 `default` 같은 키는 없습니다. 규칙에 없으면 언제나 거부됩니다.

### 조건(`match`)

| 조건 | 대상 | 예 |
|---|---|---|
| `argv` | 셸 명령의 토큰 | `[git, {any: [status, diff]}, "**"]` |
| `path` | 파일 경로 (도구에서 경로를 꺼낼 수 있을 때) | `{within: workcell}`, `{within: shared}`, `{within: ./src}`, `{glob: ["src/**/*.py"]}` |
| `url` | URL의 `scheme`, `host`, `port`, `path` | `{host: {glob: "*.example.com"}}` |
| `arg` | 도구 입력의 JSON pointer 값 | `{pointer: /kind, equals: shipping_delay_3000}` |
| `all`, `any`, `not` | 조건 조합 | `{all: [{...}, {...}]}` |

- `arg`의 비교는 `equals`, `in`, `glob`, `matches`(정규식)만 지원합니다. **숫자 크기 비교는 없습니다.** "10만 원 이상" 같은 조건은 Extension 규칙으로 만듭니다([4.6](04-connect-outside.md#46-extension)).
- 정규식은 백트래킹 없는 엔진으로 실행되며 1024자 이하입니다. `(?i)` 같은 인라인 플래그는 쓸 수 없으므로 대소문자는 `[Ii]gnore`처럼 문자 클래스로 적습니다.
- 내장 도구에 `path`·`url` 조건을 쓰면, 그 도구의 입력에서 경로·URL을 꺼내는 방법이 호스트 manifest에 있어야 합니다. `validate` 단계에서는 이를 확인할 수 없어 "Validation evidence incomplete"(보류 검사 `CHK-6013`)로 끝나고 `plan --host`에서 확정됩니다. 입력 필드 이름을 알면 `arg`와 JSON pointer(예: `{pointer: /file_path, glob: "src/**"}`)로 적는 편이 바로 검증됩니다. `argv`는 셸 도구와 Connector 도구에만 사용합니다.
- 경로는 정규화한 뒤 경로 조각 단위로 비교합니다. 문자열 접두사 비교가 아니므로 `/work/x-evil`이 `/work/x`에 일치하지 않습니다. Windows에서는 대소문자를 구분하지 않습니다.

### 셸 명령

셸 명령은 문자열이 아니라 **토큰**으로 파싱해서 비교합니다.

- `*`는 토큰 하나, `**`는 남은 토큰 0개 이상, `{any: [a, b]}`는 나열한 값 중 하나를 뜻합니다.
- `;`, `&&`, `||`, `|`로 이어진 명령은 하나씩 판정하고 가장 엄격한 판정을 적용합니다.
- 파서가 이해하지 못하는 문법(변수, `$( )`, 백틱, 따옴표 없는 `*`, here-document, `>` 같은 리디렉션)은 어떤 `argv` 규칙에도 일치하지 않으며 결과는 `deny`나 `ask`가 됩니다. **절대 `allow`가 되지 않습니다.**
- PowerShell 명령도 같은 방식으로 토큰화합니다. Windows PowerShell 5.1에는 `&&`가 없으므로 `;`로 잇습니다.
- Workcell이 Git worktree면 저장소 데이터가 격리 영역 밖에 있으므로 컨테이너 안이나 Codex의 셸에서는 `git` 명령을 허용해도 동작하지 않습니다. Agent가 `git`을 써야 하면 `workcell.mode: copy`를 쓰거나 필요한 명령을 Command Connector로 노출하세요([4.3](04-connect-outside.md#43-private-connector)).

### 경고

| 코드 | 상황 |
|---|---|
| PLG-6003 | 앞 규칙에 가려 영원히 평가되지 않는 규칙 |
| PLG-6004 | 셸 도구를 조건 없이, 또는 `**`만으로 허용한 규칙 |
| PLG-6013 | 도구에 없는 입력을 조건으로 쓴 규칙 (절대 일치하지 않음) |

### 사람 승인(`ask`)

`ask` 판정을 받은 호출은 실행되지 않고 사람을 기다립니다. 작업 상태는 `waiting(approval)`이 됩니다.

```sh
plugness approve --list
plugness approve apr-28
plugness deny apr-28 --reason "프로덕션 설정은 건드리지 않습니다"
```

두 호스트의 내장 도구, Connector, Plugness 도구가 모두 같은 방식으로 기다립니다. 승인하면 그 호출 하나만 실행되고, 거부하거나 `approvals.timeout`이 지나면 모델은 거부 결과를 받습니다([7장](07-intervene-live.md)).

### Codex 도구의 판정

Plugness가 시작한 Codex 세션에서는 `Read`, `apply_patch`, `PowerShell` 같은 도구도 Codex가 아니라 Plugness가 실행합니다. 따라서 Claude Code와 똑같이 호출마다 인자를 보고 판정합니다. 셸 전체를 열기 부담스러우면 셸을 끄고(`fence.shell: off`) 필요한 명령만 Command Connector로 노출하세요. Plugness를 거치지 않고 직접 시작한 Codex 세션은 이 판정을 받지 않습니다.

### 실행 중 변경

| 변경 | 등급 | 시점 |
|---|---|---|
| 규칙 추가·좁히기 | 축소만 | P1(다음 도구 호출). 두 호스트 모두 같습니다 |
| 시작 정책보다 느슨하게 | — | 다음 세션(P4) |

판정은 시작 정책과 Live 정책을 모두 평가해 더 엄격한 쪽을 적용합니다. 따라서 Live Config에 `allow`를 적어도 시작 정책보다 느슨해지지 않습니다([7.2](07-intervene-live.md#72-변경-등급)).

## 3.4 Input Shield

**Input Shield는 Agent에 들어오는 모든 텍스트를 검사합니다.** 사용자 요청, 도구 결과, 검색 결과, 다른 Agent의 메시지가 모두 대상입니다. 목적은 데이터가 명령처럼 작동하는 것(prompt injection)을 막거나 표시하는 것입니다.

```yaml
# .plugness/shields/support-shield.yaml (입력 부분)
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: support-shield}
spec:
  input:
    max_bytes: 32768
    allowed_mime: [text/plain, text/markdown]
    patterns:
      - {id: override-attempt, regex: '(이전|위의)\s*지시.*(무시|따르지)', action: flag,
         applies_to: [user, tool_result]}
  on_flag: mark
```

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `input.patterns[]` | `[]` | `id`, `regex`, `action`(`flag`·`block`), `applies_to` |
| `applies_to` | 네 가지 모두 | `user`, `tool_result`, `retrieval`, `agent_message` |
| `input.max_bytes` | 1 MiB | 입력 크기 상한 |
| `input.allowed_mime` | 텍스트 계열 | 허용 MIME 타입 |
| `input.classifier` | 없음 | 분류기 점수의 `flag_threshold`, `block_threshold` |
| `on_flag` | `mark` | `flag`된 입력을 어떻게 다룰지 |

### `flag`와 `on_flag`

| `on_flag` | 결과 | 언제 쓰나요 |
|---|---|---|
| `mark` | 입력을 "의심 데이터" 표시와 함께 전달합니다 | 외부 문서를 읽어야 일이 되는 경우(조사) |
| `ask` | 그 입력 이후의 판정을 사람 승인으로 올립니다 | 표시만으로는 불안한 경우 |
| `deny` | 거부합니다 | 표시된 입력이 오면 작업을 멈춰야 하는 경우 |

`action: block` 패턴은 `on_flag`와 관계없이 입력을 막습니다. 사용자 입력이 막히면 그 turn은 시작되지 않습니다(PLG-9033).

### 동작

- 외부 데이터는 고정 구분자로 감싸고 출처 태그를 붙여서 모델이 "이 부분은 데이터"임을 구분할 수 있게 합니다.
- 분류기는 점수만 내고 판정은 고정 임계값으로 합니다. **분류기 오류·타임아웃은 차단**됩니다(PLG-9032). 분류기를 쓰려면 `Project.backends.classifier`가 필요합니다(PLG-6025).
- 사용자 입력은 모델에 보내기 전에, 도구 결과는 모델에 돌려주기 전에 검사합니다. 두 호스트 모두 같습니다.

> **다층 방어.** 패턴은 알려진 문구만 잡습니다. 표시를 통과한 주입이 있어도 피해가 나지 않도록 행동 단계(Policy의 `ask`, Extension 규칙)와 출력 단계(Output Shield)에서 함께 막으세요.

**실행 중 변경:** 패턴 추가, 임계값 강화, `on_flag` 강화는 축소만, P1입니다.

## 3.5 Output Shield

**Output Shield는 Agent가 내보내는 결과를 검사합니다.** 대상은 비밀값, 개인정보, 허용되지 않은 파일 변경입니다. 위반이 하나라도 있으면 결과 전달(delivery)을 막습니다.

```yaml
# .plugness/shields/code-shield.yaml
apiVersion: plugness/v1alpha1
kind: Shield
metadata: {name: code-shield}
spec:
  output:
    allowed_paths: ['src/**']
    pii:
      patterns:
        - {id: kr-mobile, label: 휴대전화, regex: '01[016789]-?\d{3,4}-?\d{4}'}
```

| 필드 | 기본값 | 뜻 |
|---|---|---|
| `output.allowed_paths` | `["**"]` | diff가 바꿔도 되는 경로 |
| `output.pii.patterns[]` | `[]` | 개인정보 정규식 (`id`, `label`, `regex`) |
| `output.external` | `false` | `true`면 `Project.backends.scanner`의 외부 스캐너도 실행 |

### 동작

- 내장 검사는 두 가지입니다. Credential Broker가 가진 **비밀값 원문 대조**와 **개인정보 정규식**입니다.
- Workcell diff의 파일 목록을 `allowed_paths`와 비교합니다. 예를 들어 구현자가 테스트 파일을 고치면 막힙니다.
- 외부 스캐너는 최종 답변과 바뀐 파일의 새 내용을 받습니다. 스캐너의 오류·타임아웃·형식 오류는 위반으로 처리됩니다(PLG-9034). 스캐너 버전은 Run Fingerprint에 기록됩니다.
- 재시도 상한까지 위반이 남으면 전달이 최종 차단됩니다(PLG-9035). 검사 후 내용이 계속 바뀌면 PLG-9036이 발생합니다.
- **스키마를 통과했다고 전달이 허락되는 것은 아닙니다.** Output Check(형식·기능)와 Output Shield(안전)는 따로 통과해야 합니다.

**실행 중 변경:** 규칙과 `allowed_paths`는 축소만, P1(다음 검사)입니다.

## 3.6 Credential Broker

**Broker는 자격 증명을 보관하고 필요한 Connector 호출에만 건넵니다.** Agent의 컨텍스트, 환경 변수, 로그에는 비밀값이 들어가지 않습니다.

```yaml
# Blueprint (일부)
spec:
  tools: [orders.get_order, orders.issue_refund]
  secrets: {orders: [secret://orders_api]}
```

```yaml
# Connector (일부)
spec:
  auth: {scheme: bearer, secret: secret://orders_api}
```

```yaml
# plugness.yaml (일부) — 외부 비밀 저장소를 쓸 때
spec:
  include: [.plugness/extensions/vault-secrets.yaml]
  backends:
    secret: {extension: vault-secrets}
```

### 동작

- `secrets`는 "Connector 이름 → `secret://이름` 참조"의 대응 표입니다. 비밀값 자체는 설정에 쓰지 마세요. 설정에 평문 비밀처럼 보이는 값이 있으면 오류(PLG-6005)가 발생하며 값은 출력하지 않습니다.
- Connector가 쓰는 비밀이 Blueprint에 대응되지 않으면 오류(PLG-4005), 비밀 저장소가 모르는 참조면 `plan` 단계에서 오류(PLG-4006)가 발생합니다.
- 비밀값은 호출할 때마다 Broker에서 받아 Connector 프로세스에만 전달합니다. 반환값과 감사 기록에서는 마스킹됩니다.
- Agent 세션의 환경 변수는 허용 목록으로만 구성합니다.
- 비밀을 가져오지 못하면 호출은 실패합니다(PLG-9030). 다른 출처로 대체하지 않습니다.
- 파일 기반 비밀 저장소는 Workcell과 공유 경로 밖의 비공개 위치에 두세요.

**실행 중 변경.** Connector와 비밀의 대응은 불변입니다. 비밀값 자체(키 회전)는 자유, P1이며 다음 호출부터 새 키를 씁니다.

## 3.7 Project.limits: 조직의 바닥선

**`limits`는 어떤 Blueprint·팀 설정도 넘을 수 없는 상한입니다.** 플랫폼팀이 `plugness.yaml`에 두고, 각 팀은 그 안에서 자유롭게 설정합니다.

```yaml
# plugness.yaml (일부)
spec:
  limits:
    budget: {task_usd: "5", day_usd: "400"}
    max_turns: 120
    link_depth: 2
    requires: {fence: L3, egress: L3, policy: L2}
    tools: [Read, apply_patch, orders.get_order]
    fence: {fs: workcell, shell: off}
    net: {web: off, allow: [api.partner.example], max_response_bytes: 1048576}
    deny_rules:
      - {id: no-db-dump, tool: Bash, decide: deny,
         match: {argv: [{any: [pg_dump, mysqldump]}, "**"]}, reason: 원시 DB 덤프 금지}
```

| 필드 | 제한 대상 | 비교 방식 |
|---|---|---|
| `budget.*_usd` | Budget의 상한 | 이하여야 함 |
| `max_turns` | Class의 `max_turns` | 이하 |
| `link_depth` | Blueprint의 `links.max_depth` | 이하 |
| `requires.*` | Blueprint·Egress의 요구 집행 수준 | 이상 |
| `tools` | Blueprint와 위임 표의 도구 | 부분집합 |
| `fence.fs`, `fence.shell` | Blueprint의 Fence | 같거나 더 엄격 |
| `net.*` | Egress 허용 목록, 응답 크기, 웹 사용 | 부분집합·이하 |
| `deny_rules` | 모든 Blueprint의 판정 | 항상 함께 평가되는 거부 규칙 |

### 동작

- 상한을 넘는 값은 잘라 내지 않고 **구성 오류**로 처리합니다(PLG-5101). 오류에는 값, 상한, 상한이 정의된 위치가 함께 나옵니다.

  ```text
  teams/payments/agents/payments-budget.yaml:5:12  error  PLG-5101
  Budget/payments-budget spec.limits.task_usd = "20" exceeds limit spec.limits.budget.task_usd = "5" (set at {"column":14,"layer":"project","line":15,"source":"plugness.yaml"})
  hint: lower the value or raise the limit in Project.spec.limits
  ```

- **생략도 오류입니다.** 상한이 있는 항목을 생략하면 기본값으로 넘어가지 않습니다(PLG-5102). 예를 들어 `limits.budget`이 있으면 모든 Blueprint가 `budget`을 선언해야 하고, `limits.requires.egress: L3`가 있으면 모든 Blueprint가 `requires.egress`를 L3 이상으로 명시해야 합니다. 기본값으로 생기는 값도 검사합니다. Egress의 기본 응답 상한(10 MiB)이 `limits.net.max_response_bytes`보다 크면 Egress마다 값을 명시해야 합니다.
- `deny_rules`는 모든 Blueprint의 Policy와 함께 평가됩니다. 팀 Policy가 `allow`해도 이 규칙이 거부합니다.

**실행 중 변경:** 불변. 상한을 바꾸려면 `plugness.yaml`을 고치고 다시 검증·적용하세요.
