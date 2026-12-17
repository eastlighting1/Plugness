# Ontology 사용자 가이드

> 언어: [English](../en/ontology.md) | **한국어** | [简体中文](../zh-CN/ontology.md)

Ontology 프런트엔드는 Turtle을 실제 RDF 그래프로 읽고 타입·참조·추론·규칙 grounding을 거쳐 공통 IR을 만듭니다. YAML을 감싼 입력 형식이 아닙니다. 설정 작성 수준 0–3은 보안 강제 수준 `L0`–`L3`과 별개입니다.

## 실행 준비

배포 bundle에는 코어와 YAML·Ontology 프런트엔드가 모두 필요하며, `frontends.lock`에 플랫폼·버전·실제 SHA-256이 등록되어 있어야 합니다. 호스트 manifest, 바이너리 pinning, 실제 호스트 검증 조건은 [YAML 가이드](yaml.md)의 실행 준비와 같습니다.

저장소 루트에서 새 배포 디렉터리를 생성하려면 다음 명령을 실행하세요.

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

스크립트가 세 바이너리와 실제 해시 기반 lock을 구성하며, 기존 출력 디렉터리는 덮어쓰지 않습니다. 실제 호스트 계약과 G0 검증은 별도로 수행합니다.

## 수준 0: 두 파일로 시작

`plugness.onto.ttl`:

<!-- runnable: plugness.onto.ttl -->
```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix ex: <https://example.org/guide#> .

ex:guide a plg:Project ;
    owl:imports <https://plugness.dev/onto/plg-tools> ;
    plg:use ( <plugness:pack/starter@1> ) .
```

`.plugness/onto/blueprints/worker.ttl`:

<!-- runnable: .plugness/onto/blueprints/worker.ttl -->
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

`init`은 새 프로젝트 디렉터리에서 사용합니다. 위 두 파일을 직접 만든 프로젝트에서는 다시 실행할 필요가 없습니다. 공통 프리셋은 `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent` 7종입니다.

## 수준 1: 명시적 속성과 참조

Blueprint에 `plg:class "standard"`, `plg:uses plg:Read`, `plg:fenceFs "read_only"`, `plg:fenceShell "off"` 등의 속성을 작성합니다. kind의 이름은 IRI local name에서 도출됩니다. 지원되는 참조 위치는 이름 literal alias도 받지만 export 시에는 IRI로 출력합니다.

- 집합(set)은 속성을 반복하거나 쉼표로 나열하고, 순서가 있는 목록(list)은 RDF list `( ... )`로 작성합니다. 빈 집합은 `rdf:nil`, 빈 목록은 `( )`로 표시합니다. 둘을 섞거나 하나의 스칼라 속성에 서로 다른 두 값을 주면 오류가 발생합니다.
- Project·Blueprint의 `plg:use`는 순서가 있는 팩 목록입니다. 프로파일은 번들 neutral pack의 실제 리소스와 fragment를 Turtle로 제공하며, 팩 계층이 먼저 적용된 뒤 프로젝트 계층이 덮어씌워집니다. 별도 namespace의 사용자 속성은 유지되지만 IR 설정으로 자동 변환되지는 않습니다.

## 수준 2: 타입과 Policy

Tool 개체에 표준 Tool 계층의 타입을 부여하고 클래스 수준 Rule을 선언할 수 있습니다. 추론된 Tool 분류와 Blueprint가 사용하는 Tool에 따라 규칙이 개별 Tool의 IR Policy로 grounding됩니다. 이 수준에서는 선언형 타입·추론과 실행 시 정책 평가를 구분해야 하며, 그래프에 분류했다는 사실만으로 OS 권한이 강제되지는 않습니다.

명시적인 Policy는 `plg:rulesOrdered ( ... )`로 순서를 지정합니다. Rule은 `plg:ruleId`, `plg:appliesTo`, `plg:decide`를 사용하며, 조건은 `plg:match` 아래 `argv`, `path`, `url`, `arg`, `all`, `any`, `not` 중 하나를 지정합니다. 예를 들어 `plg:path [ plg:globs ( "src/**" ) ]`는 `path.glob` 배열로 투영됩니다.

추론은 고정된 지원 규칙으로 제한되며 임의 OWL reasoner나 임의 SPARQL 규칙 실행을 제공하지 않습니다. 지원하지 않는 구조나 충돌은 오류로 처리됩니다.

## 수준 3: 공통 IR과 변환

```sh
plugness freeze
plugness golden verify <golden-id>
plugness convert --to yaml --out converted-yaml
```

`export`는 15종 리소스의 명시적 속성, 이름 참조, 순서 있는 Rule과 list, value object와 map entry를 그대로 출력하며, 팩 사용, 축약 문법, 클래스 수준 Rule을 역추측해 복원하지 않습니다. Tool 정의는 `.plugness/onto/tools.ttl`, Project와 Domain·Class는 `plugness.onto.ttl`, 다른 리소스는 kind별 폴더로 나뉩니다. 동일 이름이 여러 kind에 있으면 IRI에 kind 접미사를 붙이고 IR 이름은 보존합니다.

프런트엔드는 파일 내용 계획만 반환하고 쓰기, 경로 제한, 백업, 변환 후 재검증은 코어가 담당합니다. 기존 프로젝트 파일을 읽어 export 결과를 보정하지 않으며, YAML과 직접 변환하는 우회 경로 없이 공통 IR을 거칩니다.

Ontology FEP는 `init`, `export`, `pack list/show/eject`, `schema`, `fmt`, `migrate`, `explain`, 제한된 `query`를 구현합니다. 실제 실행 파일의 handshake capabilities로 지원 여부를 확인하세요. 질의·추론·감사 예제는 [상세 가이드](ontology-advanced.md)를 참고하시기 바랍니다. 장기 실행 세션의 권한은 코어가 관리합니다.

## 검증 범위와 제한

7개 프리셋에 대해 실제 YAML·Ontology 프로세스의 왕복 변환과 스냅샷 ID 비교 자동화를 유지합니다. 15종 리소스를 모두 포함한 정규화 IR도 실제 Ontology export/compile 및 YAML export/compile을 통과하며, 조건·map entry·빈 컬렉션·JsonText·다중 행 문자열과 결정론적 export를 포함합니다.

코어의 추가 필드 `Project.spec.approvals.grant_ttl`과 `Project.spec.control.stop_grace`는 기본 이름 규칙(T2)에 따라 각각 `plg:approvalsGrantTtl`, `plg:controlStopGrace`로 매핑됩니다. 알려진 코어 스키마 필드에 한정된 확장이며 임의 속성을 IR로 받아들이지 않습니다.

실제 Claude·Codex 버전·hook·환경 격리, 실제 L2/L3 강제, 배포 서명과 원격 CI 결과는 별도로 검증해야 하며, 합성 호스트 manifest를 쓰는 로컬 통합 테스트를 실제 호스트 수락 판정으로 해석하지 않습니다. IR의 기본 Domain 부재를 YAML로 옮길 때는 작성 전용 `default_domain: null`을 사용합니다. 자세한 내용은 [YAML 가이드](yaml.md#검증-범위와-제한)를 참고하세요.
