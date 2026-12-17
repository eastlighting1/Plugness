# 프리셋과 예제

> 언어: [English](../en/presets.md) | **한국어** | [简体中文](../zh-CN/presets.md)

새 디렉터리를 만들고 `plugness --root DIRECTORY init --frontend yaml --preset NAME` 또는 `--frontend onto`를 실행합니다. 두 표기법의 컴파일 결과를 비교할 때는 디렉터리 이름을 같게 맞추세요. 디렉터리 이름이 그대로 `Project` 이름이 됩니다.

Plugness는 자주 쓰이는 시작 역할에 맞춰 7개 기본 프리셋을 제공합니다. 가벼운 읽기·검토 작업이라면 공통 기본값을 갖춘 최소 읽기 전용 어시스턴트인 `starter`, 쓰기 거부 Policy를 명시적으로 포함한 `readonly`, 구조화된 검토 Brief와 Check를 함께 구성하는 `reviewer` 중에서 선택할 수 있습니다.

코드 수정이나 더 강한 격리 경계가 필요하다면 Workcell 경계 안에서 동작하는 코드 작업자 구성인 `code-worker`나 외부 네트워크를 차단한 상태에서 시작하는 `net-closed`가 적합합니다. 입출력 보호 장치나 다중 역할 협업을 검증할 때는 기본 Input·Output Shield 구성을 제공하는 `shield-basic`과 여러 역할 및 위임 선언을 포함한 `multi-agent`를 사용할 수 있습니다.

생성된 파일은 고정 템플릿이 아니라 바로 편집할 수 있는 출발점입니다. `validate`는 선언의 정합성을 확인하고, `plan --host HOST`는 호스트 실측과 `apply` 전에 필요한 통제 수준을 보여 줍니다. 프리셋이 정상 컴파일된다고 해서 실제 호스트가 해당 강제 수준을 충족한다는 뜻은 아니므로 실행 전에 생성된 Blueprint와 참조 리소스를 반드시 확인하세요.

## Codex에서 프리셋 쓰기

`starter`, `readonly`, `reviewer`, `shield-basic`은 도구를 바꾸지 않아도 두 호스트에서 `plan`을 통과합니다. Codex로 실행할 때는 아래 `classes` 예시처럼 Class의 모델을 Codex 모델로 지정하세요.

반면 `code-worker`, `net-closed`, `multi-agent`는 Agent에 `Bash` 도구를 부여합니다. Codex에는 `Bash`가 없으므로 `plan --host codex`가 `PLG-4001`을 보고합니다. Windows에서는 `Bash`를 `PowerShell`로 바꾸고 그에 맞는 셸 규칙을 추가하세요.

```yaml
# .plugness/blueprints/coder.yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata: {name: coder}
spec:
  use: [plugness:pack/code-worker@1]
  tools: [PowerShell, Read, Write]
  policy: [code-worker-policy, codex-shell]
  instructions: |
    Fix the code so that the tests of the repository pass.
```

```yaml
# .plugness/policies/codex-shell.yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: codex-shell}
spec:
  rules:
    - {id: git-readonly, tool: PowerShell, match: {argv: [git, {any: [status, diff, log]}, "**"]}, decide: allow}
    - {id: ask-other, tool: PowerShell, decide: ask, reason: "Other shell commands need a human approval."}
```

```yaml
# plugness.yaml (spec)
  classes:
    standard: {model: gpt-6.2-sol, effort: medium, max_turns: 40}
  workcell: {mode: copy}
```

Blueprint에서 `policy`를 지정하면 팩의 기본 목록을 대체합니다. 팩의 `code-worker-shell-ask`는 `Bash`만 다루므로 `validate`가 쓰이지 않는 Policy라고 알립니다(`PLG-6009`, 경고). 또한 `workcell.mode`를 `copy`로 설정하면 Codex sandbox 안에서도 `git`이 정상 동작합니다. git worktree 방식은 저장소 메타데이터가 sandbox 밖에 위치하기 때문입니다. `net-closed`에서는 `offline-worker.yaml`을, `multi-agent`에서는 `agents.yaml`의 `worker` 역할을 같은 방식으로 수정합니다.

Ontology 표기에서는 Blueprint의 `core#Bash`를 `core#PowerShell`로 바꾸고 아래의 Policy, Blueprint 재정의, Project Class 선언을 추가합니다. `PROJECT` 자리에는 실제 Project 이름을 넣으세요. 팩이 이미 `https://example.org/pack/class#standard`를 사용하므로 Class에는 별도 IRI를 지정해야 합니다.

```turtle
# .plugness/onto/policies/codex-shell.ttl
@prefix ex: <https://example.org/pack#> .
@prefix plg: <https://plugness.dev/onto/core#> .

ex:codex-shell a plg:Policy ;
    plg:rulesOrdered ( ex:git-readonly ex:ask-other ) .
ex:git-readonly a plg:Rule ;
    plg:ruleId "git-readonly" ;
    plg:appliesTo plg:PowerShell ;
    plg:match [ plg:argv ( "git" [ plg:anyOf ( "status" "diff" "log" ) ] "**" ) ] ;
    plg:decide plg:Allow .
ex:ask-other a plg:Rule ;
    plg:ruleId "ask-other" ;
    plg:appliesTo plg:PowerShell ;
    plg:decide plg:Ask ;
    plg:reason "Other shell commands need a human approval." .
```

```turtle
# .plugness/onto/blueprints/coder.ttl
<https://example.org/pack#coder> <https://plugness.dev/onto/core#policies> ( "code-worker-policy" "codex-shell" ) .
```

```turtle
# plugness.onto.ttl
@prefix plg: <https://plugness.dev/onto/core#> .
<https://example.org/pack/project#PROJECT> plg:workcellMode "copy" ;
    plg:hasClass <https://example.org/PROJECT/class#standard> .
<https://example.org/PROJECT/class#standard> a plg:Class ;
    plg:model "gpt-6.2-sol" ; plg:effort "medium" ; plg:maxTurns 40 .
```

## 양쪽 프런트엔드 동등성 검증

`node tools/product-tests/test-m7-examples.mjs BUNDLE`을 실행하면 7개 프리셋 전체를 YAML과 Ontology 양쪽으로 초기화하고 컴파일한 뒤, provenance를 제외한 정규화 리소스 배열이 완전히 일치하는지 검사합니다.

## 다음 단계

- [YAML 사용자 가이드 (수준 0–3)](yaml.md)
- [Ontology 사용자 가이드 (수준 0–3)](ontology.md)
- [YAML 팩과 프리셋 상세](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/ko/packs-and-presets.md)
