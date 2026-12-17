# 프리셋과 예제

> 언어 : [English](../en/presets.md) | **한국어** | [简体中文](../zh-CN/presets.md)

새 디렉터리를 만든 뒤 아래 명령으로 YAML 또는 Ontology 프리셋을 바로 초기화할 수 있습니다. 두 표기법의 컴파일 결과를 비교할 때는 디렉터리 이름을 같게 맞추세요. 디렉터리 이름이 그대로 `Project` 이름이 됩니다.

```sh
plugness --root DIRECTORY init --frontend yaml --preset NAME
plugness --root DIRECTORY init --frontend onto --preset NAME
```

## 7개 기본 프리셋

Plugness는 자주 쓰이는 시작 역할에 맞춰 7개 기본 프리셋을 제공합니다.

- **읽기 및 검토 작업**
  - `starter` : 공통 기본값을 갖춘 최소 읽기 전용 어시스턴트입니다.
  - `readonly` : 쓰기 거부 Policy를 명시적으로 포함한 읽기 전용 구성입니다.
  - `reviewer` : 구조화된 검토 Brief와 Output Check를 함께 구성합니다.
- **코드 수정 및 격리 작업**
  - `code-worker` : Workcell 격리 경계 안에서 동작하는 코드 작업자 구성입니다.
  - `net-closed` : 외부 네트워크를 차단한 상태에서 시작하는 오프라인 작업자 구성입니다.
- **보안 검증 및 다중 역할 협업**
  - `shield-basic` : 기본 Input·Output Shield 보호 장치를 포함한 구성입니다.
  - `multi-agent` : 여러 역할과 위임 선언을 포함한 팀 협업 구성입니다.

생성된 파일은 고정 템플릿이 아니라 바로 편집할 수 있는 출발점입니다. `validate`는 선언의 정합성을 확인하고, `plan --host HOST`는 호스트 실측과 `apply` 전에 필요한 통제 수준을 보여 줍니다.

프리셋이 정상 컴파일되더라도 실제 호스트가 해당 강제 수준을 충족하는지는 별개이므로, 실행 전에 생성된 Blueprint와 참조 리소스를 반드시 확인하세요.

## Codex에서 프리셋 쓰기

`starter`, `readonly`, `reviewer`, `shield-basic`은 도구를 바꾸지 않아도 Claude Code와 Codex 양쪽에서 `plan`을 통과합니다. Codex로 실행할 때는 아래 예시처럼 Class의 모델을 Codex 모델로 지정하세요.

반면 `code-worker`, `net-closed`, `multi-agent`는 Agent에 `Bash` 도구를 부여합니다. Codex에는 `Bash`가 없으므로 `plan --host codex`가 `PLG-4001` 오류를 보고합니다.

Windows에서는 `Bash`를 `PowerShell`로 바꾸고 그에 맞는 셸 규칙을 추가하세요.

### YAML에서 Codex용으로 조정하기

먼저 `.plugness/blueprints/coder.yaml`의 도구와 Policy 목록을 바꿉니다.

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

다음으로 `.plugness/policies/codex-shell.yaml`에 PowerShell 규칙을 추가합니다.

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

마지막으로 `plugness.yaml`에서 모델과 Workcell 모드를 지정합니다.

```yaml
# plugness.yaml (spec)
  classes:
    standard: {model: gpt-6.2-sol, effort: medium, max_turns: 40}
  workcell: {mode: copy}
```

Blueprint에서 `policy`를 지정하면 팩의 기본 목록을 대체합니다. 팩의 `code-worker-shell-ask`는 `Bash`만 다루므로 `validate`가 쓰이지 않는 Policy라는 `PLG-6009` 경고를 알립니다.

`workcell.mode`를 `copy`로 설정하면 Codex 샌드박스 안에서도 `git`이 정상 동작합니다. 기본 git worktree 방식은 저장소 메타데이터가 샌드박스 밖에 위치하기 때문입니다.

`net-closed`에서는 `offline-worker.yaml`을, `multi-agent`에서는 `agents.yaml`의 `worker` 역할을 같은 방식으로 수정합니다.

### Ontology에서 Codex용으로 조정하기

Ontology 표기에서는 Blueprint의 `core#Bash`를 `core#PowerShell`로 바꾸고 아래의 Policy, Blueprint 재정의, Project Class 선언을 추가합니다. `PROJECT` 자리에는 실제 Project 이름을 넣으세요.

팩이 이미 `https://example.org/pack/class#standard`를 사용하므로 Class에는 별도 IRI를 지정해야 합니다.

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

## 양쪽 프런트엔드 동등성 확인

같은 프리셋을 YAML과 Ontology로 각각 초기화한 뒤 `plugness validate`를 실행하면 두 프로젝트의 스냅샷 ID가 정확히 일치하는지 바로 확인할 수 있습니다.

이미 만든 프로젝트를 다른 형식으로 옮길 때는 `plugness convert --to onto` 또는 `--to yaml` 명령이 변환과 재컴파일 일치를 자동으로 검증합니다. (저장소 전체 회귀 테스트 절차는 [릴리스 및 검증 절차](release.md)를 참고하세요.)

## 다음 단계

- [YAML 사용자 가이드 (수준 0–3)](yaml.md)
- [Ontology 사용자 가이드 (수준 0–3)](ontology.md)
- [YAML 팩과 프리셋 상세](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/ko/packs-and-presets.md)
