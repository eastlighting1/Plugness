# Ontology 사용자 가이드

> 언어: [English](../en/ontology.md) | **한국어** | [简体中文](../zh-CN/ontology.md)

Ontology 프런트엔드(`plugness-onto`)는 프로젝트 내부 Turtle 파일을 실제 RDF 그래프로 읽은 뒤 SHACL 형태 검증, 고정 추론, 클래스 수준 정책 grounding을 거쳐 공통 정규 IR을 생성합니다. YAML을 감싼 래퍼가 아닙니다. 설정 작성 수준 0–3은 보안 강제 수준 `L0`–`L3`과 별개입니다.

```mermaid
flowchart LR
  T["Turtle 파일 (plugness.onto.ttl)"] --> S["SHACL 검증"]
  S --> I["고정 추론"]
  I --> G["클래스 규칙 Grounding"]
  G --> IR["정규 IR"]
```

추론 근거 설명, SPARQL 감사 질의, 불변식 활용은 [Ontology 추론·정책 grounding·감사 질의](ontology-advanced.md)를 참고하세요. 프런트엔드 상세 문서는 [`plugness-onto/README.ko.md`](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md)에 있습니다. *(테스트가 직접 컴파일하는 실행 가능 원문은 [`docs/user/ontology.md`](../user/ontology.md)에 있습니다.)*

## 실행 준비

`plugness` 코어, `plugness-frontend-yaml`, `plugness-frontend-onto`, 해시가 검증된 `frontends.lock`, 호스트 manifest를 같은 bundle에서 준비합니다. 진입 파일은 `plugness.onto.ttl`이며 `.plugness/onto/` 아래 Turtle 파일은 자동으로 읽습니다. 컴파일 중에는 원격 HTTP 요청을 보내지 않습니다.

저장소 루트에서 개발용 bundle을 빌드하려면 다음 명령을 실행하세요.

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

## 수준 0: 두 파일 또는 프리셋으로 시작

`plugness.onto.ttl`:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix ex: <https://example.org/guide#> .

ex:guide a plg:Project ;
    owl:imports <https://plugness.dev/onto/plg-tools> ;
    plg:use ( <plugness:pack/starter@1> ) .
```

`.plugness/onto/blueprints/worker.ttl`:

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/guide#> .

ex:worker a plg:Blueprint ;
    plg:use ( <plugness:pack/readonly@1> ) ;
    plg:instructions "Read the project and report findings." .
```

프리셋으로 새 프로젝트를 초기화하거나 기존 YAML 프로젝트를 변환할 수도 있습니다.

```sh
plugness init --frontend onto --preset readonly
plugness pack lock
plugness validate
```

리소스 이름은 IRI local name에서 도출되며 YAML과 동일한 소문자 `Name` 규칙을 따릅니다. 표준 호스트 도구는 내장 모듈 `https://plugness.dev/onto/plg-tools`에서 가져옵니다.

## 수준 1: 명시적 속성, 집합·목록 구분 및 로컬 import

Blueprint에는 `plg:class "standard"`, `plg:uses plg:Read`, `plg:fenceFs "read_only"`, `plg:fenceShell "off"` 같은 속성을 선언합니다. RDF 표기에서는 순서 없는 집합과 순서 있는 목록을 엄격히 구분합니다. **집합(set)**은 속성을 반복해 작성하며(예: `plg:uses` 반복, 빈 집합은 `rdf:nil`), **순서가 있는 목록(list)**은 RDF list `( ... )`를 사용합니다(빈 목록은 `( )`). 두 형식을 섞거나 단일 스칼라 속성에 서로 다른 값을 지정하면 컴파일이 실패합니다. 마찬가지로 `plg:use`는 순서가 있는 팩·프로파일 목록으로 프로젝트 선언보다 먼저 적용됩니다.

네트워크 없이 팀 공통 어휘를 공유하려면 로컬 온톨로지 import를 `.plugness/onto/catalog.xml`에 등록합니다.

```xml
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
  <uri name="https://example.org/team" uri="team.ttl"/>
</catalog>
```

카탈로그 대상은 반드시 프로젝트 루트 내부에 있어야 하며, 미등록 import, 원격 대상, XML entity, DOCTYPE 선언은 모두 거부됩니다.

## 수준 2: 도구 클래스, 클래스 수준 Policy 규칙 및 불변식

도구 개체에 표준 도구 계층 타입을 부여하고 클래스 수준 규칙을 선언할 수 있습니다. 고정 추론 규칙은 Blueprint가 실제로 사용하는 도구에 대해서만 규칙을 grounding하며, 우선순위·엄격도·구체성·규칙 IRI·도구 이름 순으로 결정론적 정렬합니다. 클래스 규칙은 새 도구를 부여하지 않습니다.

명시적 순서 Policy 예시입니다.

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/project#> .

ex:no-curl a plg:Policy ; plg:rulesOrdered ( ex:block-curl ) .
ex:block-curl a plg:Rule ;
    plg:ruleId "block-curl" ;
    plg:appliesTo plg:Bash ;
    plg:match [ plg:argv ( "curl" "**" ) ] ;
    plg:decide plg:Deny ;
    plg:reason "Network access is not part of this task." .
```

내장 프로젝트 불변식은 `plg:enableInvariant`로 명시적으로 켭니다(예: `https://plugness.dev/onto/invariant/secret-no-web`). 불변식은 검증 진단을 강화할 뿐 형태 규칙을 완화하거나 권한을 부여하지 않습니다.

## 수준 3: Connector, 고정 및 왕복 변환

Connector 도구는 `plg:ConnectorTool` 타입 RDF 노드로 선언해 `plg:hasTool`로 연결하고 Blueprint에서 `plg:uses`로 참조합니다. IR에서는 `<connector>.<tool>` 이름으로 투영됩니다.

```sh
plugness freeze
plugness golden verify <golden-id>
plugness convert --to yaml --out converted-yaml
```

내보내기 시 `export`는 15종 리소스를 모두 전개된 구체 형태로 출력하며(`tools.ttl`, `plugness.onto.ttl`, kind별 폴더) 원래 팩이나 클래스 추상화를 역추측하지 않습니다. 왕복 변환은 항상 공통 IR을 거쳐 대상 프런트엔드로 재컴파일한 뒤 스냅샷 일치를 확인하고 `roundtrip_verified`를 보고합니다. YAML과의 표기 동등성 상세는 [표기 동등성 안내](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/parity.md)를 참고하세요.
