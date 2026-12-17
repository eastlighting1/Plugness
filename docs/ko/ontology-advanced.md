# Ontology 추론·정책 grounding·감사 질의

> 언어: [English](../en/ontology-advanced.md) | **한국어** | [简体中文](../zh-CN/ontology-advanced.md)

현재 코어·프런트엔드 bundle과 일치하는 `frontends.lock`을 함께 사용합니다. `plugness-onto`는 읽기 전용 검사 실행 파일이며, `plugness-frontend-onto`도 같은 검사 명령을 지원하고 인자 없이 실행하면 표준 입출력으로 FEP를 제공합니다.

```mermaid
flowchart LR
  G["원본 RDF 그래프"] --> S["SHACL 형태 검증"]
  S --> I["고정 추론"]
  I --> V["Grounding 및 불변식"]
  V --> IR["정규 IR"]
  I --> Q["SPARQL 감사 (source, inferred, both)"]
```

## 유효 값과 추론 근거 설명 (`explain`)

```sh
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

`explain`은 유효 값의 출처(origin)와 파일·줄 번호 근거가 포함된 원본 트리플까지의 전체 추론 사슬을 보여 줍니다. 생성된 Policy 규칙은 5가지 결정론적 정렬 기준을 함께 출력합니다. 명시적 Policy 목록은 작성 순서를 그대로 유지하며, 클래스 대상 규칙은 해당 Blueprint가 실제로 사용하는 구체 도구로만 전개됩니다.

의미가 같은 생성 규칙은 중복 제거되면서 결합된 전제 근거를 보존합니다. 추론된 강제 요구 수준은 `plg:levelBelow`에서 기존 선언보다 높을 때만 강화됩니다. 컴파일 시 추론 지표 한 줄은 `stderr`로 출력되므로 `stdout`의 프로토콜 JSON은 깨끗하게 유지되며, 내장 고정 추론 규칙은 프로젝트가 임의로 바꿀 수 없습니다.

## 읽기 전용 SPARQL 감사 질의 (`query`)

```sh
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" --graph both --format csv
```

감사 질의의 CLI 그래프 대상은 `source`, `inferred`(추론된 트리플만), `both`(기본값) 중 하나를 선택합니다. `--file`, `--sparql`, `--name` 중 하나로 질의를 지정하고 `--param ?var=<iri>` 또는 따옴표 리터럴로 파라미터를 바인딩할 수 있습니다. `--timeout`은 1–60초로 제한되며 감독되는 워커 프로세스 데드라인이 적용됩니다. `SELECT`와 `ASK`만 허용하며 업데이트, 원격 데이터셋, `SERVICE`, 비결정적 함수는 실행 전에 거부됩니다.

Node·Python 호출자는 `ir.query`(`sparql`, `graph`, `limit`)를 사용하며, FEP의 `inferred`는 CLI의 `both`에 해당합니다. 과거 스냅샷에 대한 SPARQL 질의는 현재 파일을 몰래 읽지 않고 `historical_source_graph_unavailable`을 반환합니다. 내장 12개 감사 질의와 IR 동등 질의 비교는 [`plugness-onto/docs/ko/audit-queries.md`](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/audit-queries.md)를 참고하세요.

## 프로젝트 불변식 활성화

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .

<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

`Project`에 명시적으로 켠 불변식만 원본·추론 SHACL 형태 검증 이후에 실행됩니다. 오류 수준 불변식은 컴파일을 중단하고 경고는 그대로 표시됩니다. 감사 질의는 형태 검증 단계까지만 수행하므로 불변식을 위반한 그래프도 감사할 수 있으며, 불변식은 그래프를 수정하거나 Policy 권한을 부여하지 않습니다.

## 명시적 명령 문법 파서

호스트 어댑터 추출 형식은 `posix_command`, `powershell_command`, `cmd_command`를 지원하며, OS를 추측하지 않고 검증된 호스트 manifest에 명시 선언합니다. 순수 파서는 실행 없이 제한된 리터럴 단순 명령만 허용합니다. 지원하지 않는 확장, 명령 조합, 모호한 인용은 런타임의 deny/ask 기본선으로 안전 실패(fail closed)합니다.
