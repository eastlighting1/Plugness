# Ontology 사용자 가이드

> 언어 : [English](../en/ontology.md) | **한국어** | [简体中文](../zh-CN/ontology.md)

`plugness-onto`는 프로젝트 안의 Turtle 파일을 실제 RDF 그래프로 읽고 검증한 뒤, Plugness 코어가 실행하는 공통 정규 IR로 변환하는 프런트엔드입니다. YAML을 단순히 감싼 도구가 아니라 SHACL 형태 검증, 고정 추론, 클래스 단위 정책 전개를 직접 수행합니다.

```mermaid
flowchart LR
  T["Turtle 파일 (plugness.onto.ttl)"] --> S["SHACL 형태 검증"]
  S --> I["고정 추론"]
  I --> G["클래스 규칙 전개"]
  G --> IR["공통 정규 IR"]
```

이 가이드는 설정 작성 수준 0부터 3까지 단계별로 다룹니다. 여기서 말하는 수준 0–3은 설정의 복잡도 단계이며, 보안 강제 수준인 L0–L3과는 별개입니다.

## 시작하기 전에

온톨로지 프로젝트는 프로젝트 루트의 `plugness.onto.ttl` 파일에서 시작하며, `.plugness/onto/` 폴더 아래에 둔 Turtle 파일은 자동으로 함께 읽습니다. 컴파일 과정에서는 외부 네트워크로 요청을 보내지 않습니다.

코어와 온톨로지 프런트엔드를 함께 설치하세요(YAML 변환까지 쓸 때는 `plugness` 통합 패키지를 설치합니다).

```sh
# Python (uv)
uv add "plugness-core[onto]"
# 양방향 변환 포함: uv add plugness

# Node.js (npm)
npm i plugness-core plugness-onto
# 양방향 변환 포함: npm i plugness
```

프로젝트 로컬로 설치했다면 아래 명령 앞에 `uv run`이나 `npx`를 붙여 실행합니다. 소스에서 직접 빌드해야 하는 기여자는 [릴리스 및 검증 절차](release.md)를 참고하세요.

## 수준 0 : 프리셋이나 최소 파일로 시작하기

가장 빠른 방법은 프리셋으로 프로젝트 뼈대를 생성하는 것입니다. 아래 명령을 실행하면 `plugness.onto.ttl`과 기본 Blueprint 파일이 자동으로 만들어집니다.

```sh
plugness init --frontend onto --preset readonly
plugness pack lock
plugness validate
```

직접 두 파일만 작성해서 시작할 수도 있습니다. 먼저 프로젝트 루트에 `plugness.onto.ttl`을 만듭니다.

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix ex: <https://example.org/guide#> .

ex:guide a plg:Project ;
    owl:imports <https://plugness.dev/onto/plg-tools> ;
    plg:use ( <plugness:pack/starter@1> ) .
```

다음으로 `.plugness/onto/blueprints/worker.ttl`에 Agent 역할을 선언합니다.

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/guide#> .

ex:worker a plg:Blueprint ;
    plg:use ( <plugness:pack/readonly@1> ) ;
    plg:instructions "Read the project and report findings." .
```

각 리소스의 이름은 IRI 끝부분(예 : `ex:worker` → `worker`)에서 자동으로 추출하며, YAML과 같은 소문자 이름 규칙을 따릅니다. 표준 호스트 도구는 바이너리에 내장된 `https://plugness.dev/onto/plg-tools` 모듈에서 불러옵니다.

## 수준 1 : 속성과 로컬 import 작성하기

팩이 제공하는 기본값을 그대로 쓰지 않고 필요한 속성만 Blueprint에 직접 적을 수 있습니다.

### 순서 없는 집합과 순서 있는 목록 구분

RDF에서는 순서가 상관없는 **집합**과 순서가 중요한 **목록**을 서로 다르게 표기합니다.

- **집합**은 같은 속성을 여러 번 반복해서 적습니다. 예를 들어 Blueprint가 사용할 도구 목록은 순서가 무관하므로 `plg:uses`를 반복합니다. 비어 있는 집합은 `rdf:nil`로 표기합니다.
- **순서가 있는 목록**은 괄호로 감싼 RDF list 형태인 `( ... )`를 씁니다. 예를 들어 팩 적용 순서를 정하는 `plg:use`나 규칙 평가 순서를 정하는 `plg:rulesOrdered`는 순서가 중요하므로 괄호 목록을 사용합니다. 빈 목록은 `( )`로 표기합니다.

```turtle
ex:worker a plg:Blueprint ;
    plg:class "standard" ;
    plg:uses plg:Read ;
    plg:uses plg:Grep ;
    plg:fenceFs "read_only" ;
    plg:fenceShell "off" .
```

집합 자리에 목록을 쓰거나, 단일 값 속성에 서로 다른 값을 두 번 적으면 컴파일 단계에서 오류가 발생합니다.

### 오프라인 환경에서 팀 공통 파일 불러오기

Plugness는 컴파일 중 외부 URL로 파일을 내려받지 않습니다. 여러 프로젝트에서 공통으로 쓰는 팀 어휘 파일을 불러오려면 `.plugness/onto/catalog.xml`에 가상 URI와 로컬 파일 경로의 대응표를 등록하세요.

```xml
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
  <uri name="https://example.org/team" uri="team.ttl"/>
</catalog>
```

보안 경계를 지키기 위해 카탈로그가 가리키는 파일은 반드시 프로젝트 루트 안에 있어야 합니다. 카탈로그에 등록되지 않은 import, 원격 주소, XML entity 및 DOCTYPE 선언은 모두 거부됩니다.

## 수준 2 : Policy 규칙과 불변식 적용하기

Policy 규칙은 평가 순서가 중요하므로 `plg:rulesOrdered`에 괄호 목록으로 나열합니다. 아래 예시는 `Bash` 도구로 `curl`을 실행하는 호출을 차단하는 정책입니다.

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/project#> .

ex:no-curl a plg:Policy ;
    plg:rulesOrdered ( ex:block-curl ) .

ex:block-curl a plg:Rule ;
    plg:ruleId "block-curl" ;
    plg:appliesTo plg:Bash ;
    plg:match [ plg:argv ( "curl" "**" ) ] ;
    plg:decide plg:Deny ;
    plg:reason "Network access is not part of this task." .
```

개별 도구 대신 "네트워크 도구"나 "쓰기 도구" 같은 **도구 클래스** 단위로 규칙을 한 번만 선언할 수도 있습니다. 컴파일 시 고정 추론 규칙이 각 Blueprint가 실제로 쓰는 도구에만 해당 규칙을 전개하며, 새 도구를 임의로 추가하지는 않습니다.

프로젝트 전체에 추가 보안 불변식을 적용하고 싶다면 Project 리소스에 `plg:enableInvariant`로 내장 불변식을 켭니다. 예를 들어 `https://plugness.dev/onto/invariant/secret-no-web`을 켜면 비밀값과 웹 접근을 동시에 가진 Blueprint를 검증 단계에서 차단합니다.

## 수준 3 : Connector, 고정 이미지 및 YAML 변환

외부 서비스와 연결하는 Connector 도구는 `plg:ConnectorTool` 타입으로 선언해 `plg:hasTool`로 연결합니다. Blueprint에서 이 도구를 `plg:uses`로 참조하면 IR에는 `<connector>.<tool>` 이름으로 반영됩니다.

설정이 확정되면 불변 이미지로 고정하거나, 언제든 YAML 프로젝트로 상호 변환할 수 있습니다.

```sh
# 현재 설정을 Golden Image로 고정 및 검증
plugness freeze
plugness golden verify <golden-id>

# 온톨로지 프로젝트를 YAML 프로젝트로 변환
plugness convert --to yaml --out converted-yaml
```

`convert` 명령은 공통 IR을 거쳐 대상 형식의 파일을 생성한 뒤, YAML 프런트엔드로 다시 컴파일해 스냅샷 ID가 정확히 일치할 때만 성공을 보고합니다.

## 다음 단계

- 추론 근거 추적, SPARQL 감사 질의, 불변식 목록 : [Ontology 추론·감사 질의 가이드](ontology-advanced.md)
- YAML 표기법과의 차이 및 동등성 : [표기 동등성 안내](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/parity.md)
- `plugness-onto` 저장소 전체 문서 : [Plugness-Onto README](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md)
