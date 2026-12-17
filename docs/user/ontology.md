# Ontology 사용자 가이드

> 언어 : [English](../en/ontology.md) | **한국어** | [简体中文](../zh-CN/ontology.md)

Ontology 프런트엔드는 Turtle을 실제 RDF 그래프로 읽고 타입·참조·추론·규칙 전개를 거쳐 공통 IR을 만듭니다. YAML을 감싼 입력 형식이 아닙니다. 설정 작성 수준 0–3은 보안 강제 수준 L0–L3과 별개입니다.

## 실행 준비

코어와 온톨로지 프런트엔드를 설치합니다(YAML 변환까지 함께 쓰려면 `plugness` 패키지를 설치하세요).

```sh
# Python (uv)
uv add "plugness-core[onto]"

# Node.js (npm)
npm i plugness-core plugness-onto
```

프로젝트 로컬로 설치했다면 아래 명령 앞에 `uv run`이나 `npx`를 붙여 실행합니다. 소스에서 직접 빌드하는 절차는 [릴리스 및 검증 절차](../ko/release.md)를 참고하세요.

## 수준 0 : 두 파일로 시작하기

먼저 프로젝트 루트에 `plugness.onto.ttl`을 만듭니다.

<!-- runnable : plugness.onto.ttl -->
```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix ex: <https://example.org/guide#> .

ex:guide a plg:Project ;
    owl:imports <https://plugness.dev/onto/plg-tools> ;
    plg:use ( <plugness:pack/starter@1> ) .
```

다음으로 `.plugness/onto/blueprints/worker.ttl`에 Agent 역할을 선언합니다.

<!-- runnable : .plugness/onto/blueprints/worker.ttl -->
```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix ex: <https://example.org/guide#> .

ex:worker a plg:Blueprint ;
    plg:use ( <plugness:pack/readonly@1> ) ;
    plg:instructions "Read the project and report findings." .
```

`.plugness/onto/` 아래 Turtle 파일은 자동으로 읽습니다. 별도 파일을 지정하려면 Project의 `plg:include`를 사용하세요. import는 번들 모듈·프로파일 또는 프로젝트 내부 catalog에 명시한 파일로 해결하며, HTTP 주소를 썼다고 해서 네트워크에서 가져오지 않습니다.

```sh
plugness init --frontend onto --preset readonly
plugness pack lock
plugness validate
```

`init`은 새 프로젝트 디렉터리에서 사용하며, 위 두 파일을 직접 만든 프로젝트에서는 다시 실행할 필요가 없습니다. 공통 프리셋은 `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent` 7종입니다.

## 수준 1 : 명시적 속성과 참조

Blueprint에 `plg:class "standard"`, `plg:uses plg:Read`, `plg:fenceFs "read_only"`, `plg:fenceShell "off"` 등의 속성을 작성합니다. 리소스 이름은 IRI 끝부분에서 도출됩니다. 지원되는 참조 위치는 이름 문자열 별칭도 받지만 export 시에는 IRI로 출력합니다.

- **집합과 목록 구분** : 순서가 없는 **집합**은 속성을 반복하거나 쉼표로 나열하고 빈 집합은 `rdf:nil`로 표기합니다. 순서가 있는 **목록**은 RDF list `( ... )`로 작성하고 빈 목록은 `( )`로 표기합니다. 둘을 섞거나 단일 값 속성에 서로 다른 두 값을 주면 오류가 발생합니다.
- **팩 적용 순서** : Project와 Blueprint의 `plg:use`는 순서가 있는 팩 목록입니다. 팩 계층이 먼저 적용된 뒤 프로젝트 계층이 덮어씌워집니다. 별도 네임스페이스의 사용자 속성은 유지되지만 IR 설정으로 자동 변환되지는 않습니다.

## 수준 2 : 타입과 Policy

Tool 개체에 표준 Tool 계층의 타입을 부여하고 클래스 수준 Rule을 선언할 수 있습니다. 추론된 Tool 분류와 Blueprint가 사용하는 Tool에 따라 규칙이 개별 Tool의 IR Policy로 전개됩니다. 선언형 분류만으로 OS 권한이 강제되지는 않으므로 실행 시 정책 평가와 구분해야 합니다.

명시적인 Policy는 `plg:rulesOrdered ( ... )`로 순서를 지정합니다. Rule은 `plg:ruleId`, `plg:appliesTo`, `plg:decide`를 사용하며, 조건은 `plg:match` 아래 `argv`, `path`, `url`, `arg`, `all`, `any`, `not` 중 하나를 지정합니다. 예를 들어 `plg:path [ plg:globs ( "src/**" ) ]`는 `path.glob` 배열로 투영됩니다.

추론은 고정된 지원 규칙으로 제한되며 임의 OWL 추론기나 임의 SPARQL 규칙 실행을 제공하지 않습니다. 지원하지 않는 구조나 충돌은 오류로 처리됩니다.

## 수준 3 : 공통 IR과 변환

```sh
plugness freeze
plugness golden verify <golden-id>
plugness convert --to yaml --out converted-yaml
```

- **결정론적 출력 구조** : `export`는 15종 리소스의 명시적 속성과 순서 있는 규칙을 그대로 출력하며, 팩 사용이나 클래스 수준 규칙을 역추측해 복원하지 않습니다. Tool 정의는 `.plugness/onto/tools.ttl`, Project·Domain·Class는 `plugness.onto.ttl`, 나머지 리소스는 kind별 폴더로 나뉩니다.
- **코어 경유 쓰기** : 프런트엔드는 파일 내용 계획만 반환하고 쓰기, 경로 제한, 백업, 변환 후 재검증은 코어가 담당합니다. YAML과 직접 변환하지 않고 항상 공통 IR을 거칩니다.
- **지원 기능 확인** : Ontology FEP는 `init`, `export`, `pack list/show/eject`, `schema`, `fmt`, `migrate`, `explain`, 제한된 `query`를 구현합니다. 실제 실행 파일의 handshake capabilities로 지원 여부를 확인하세요.

## 검증 범위와 제한

7개 프리셋에 대해 실제 YAML·Ontology 프로세스의 왕복 변환과 스냅샷 ID 비교 자동화를 유지합니다. 15종 리소스를 모두 포함한 정규화 IR도 양쪽 export/compile을 통과하며, 조건·맵 항목·빈 컬렉션·JsonText·다중 행 문자열과 결정론적 export를 포함합니다.

코어의 추가 필드 `Project.spec.approvals.grant_ttl`과 `Project.spec.control.stop_grace`는 기본 이름 규칙에 따라 각각 `plg:approvalsGrantTtl`, `plg:controlStopGrace`로 매핑됩니다. 알려진 코어 스키마 필드에 한정된 확장이며 임의 속성을 IR로 받아들이지 않습니다.

실제 호스트 버전·hook·환경 격리, 실제 L2/L3 강제, 배포 서명과 원격 CI 결과는 별도로 검증해야 합니다. IR의 기본 Domain 부재를 YAML로 옮길 때는 작성 전용 `default_domain: null`을 사용하며, 자세한 내용은 [YAML 가이드](yaml.md#검증-범위와-제한)를 참고하세요.

## 다음 단계

- 추론 근거 추적, SPARQL 감사 질의, 불변식 활성화 : [Ontology 추론·정책 전개·감사 질의](../ko/ontology-advanced.md)
- YAML 표기법 가이드 : [YAML 사용자 가이드](yaml.md)
- 7개 기본 프리셋과 Codex 적용 : [프리셋과 예제](../ko/presets.md)
