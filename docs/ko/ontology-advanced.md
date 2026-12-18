# Ontology 추론·정책 전개·감사 질의

> 언어 : [English](../en/ontology-advanced.md) | **한국어** | [简体中文](../zh-CN/ontology-advanced.md)

이 문서는 `plugness-onto`의 추론 근거 추적, 읽기 전용 SPARQL 감사 질의, 프로젝트 불변식 활성화 방법을 다룹니다. `plugness-onto`는 읽기 전용 검사 실행 파일이며, `plugness-frontend-onto`도 같은 검사 명령을 지원합니다.

```mermaid
flowchart LR
  G["원본 RDF 그래프"] --> S["SHACL 형태 검증"]
  S --> I["고정 추론"]
  I --> V["규칙 전개 및 불변식"]
  V --> IR["공통 정규 IR"]
  I --> Q["SPARQL 감사 질의"]
```

코어·프런트엔드 번들과 일치하는 `frontends.lock`을 함께 사용하세요. `plugness-frontend-onto`를 인자 없이 실행하면 표준 입출력으로 프런트엔드 프로토콜(FEP)을 제공합니다.

Python·npm 패키지는 `plugness-onto`를 `PATH`에 등록하지 않으므로 `uv run plugness-onto`나 `npx plugness-onto`로는 실행되지 않습니다. [Windows ZIP](https://github.com/eastlighting1/Plugness/releases)을 쓰거나 패키지가 설치한 파일을 직접 실행하세요. Python은 `.venv\Lib\site-packages\plugness\bin\plugness-onto.exe`, npm은 `node_modules\plugness-onto\bin\plugness-onto.exe`에 있습니다.

## 유효 값과 추론 근거 설명 (`explain`)

어떤 설정 값이 어느 파일과 어떤 추론 규칙에서 비롯됐는지 추적할 때 `explain`을 사용합니다.

```sh
plugness-onto explain Blueprint/coder:fence.net --root PROJECT
plugness-onto explain Blueprint/coder:fence.net --root PROJECT --json
```

`explain`은 유효 값의 출처와 파일·줄 번호가 포함된 원본 트리플까지의 전체 추론 사슬을 보여 줍니다.

- **정책 전개 규칙** : 명시적 Policy 목록은 작성 순서를 유지하며, 클래스 대상 규칙은 해당 Blueprint가 실제로 사용하는 구체 도구로만 전개됩니다. 생성된 규칙은 5가지 결정론적 정렬 기준을 함께 출력합니다.
- **중복 제거와 강제 수준** : 의미가 같은 생성 규칙은 중복 제거되면서 결합된 전제 근거를 보존합니다. 추론된 강제 요구 수준은 `plg:levelBelow`에서 기존 선언보다 높을 때만 강화됩니다.
- **출력 분리** : 컴파일 시 추론 지표 한 줄은 `stderr`로 출력되므로 `stdout`의 프로토콜 JSON은 깨끗하게 유지됩니다. 내장 고정 추론 규칙은 프로젝트가 임의로 바꿀 수 없습니다.

## 읽기 전용 SPARQL 감사 질의 (`query`)

컴파일된 그래프에서 보안 경계나 도구 도달 범위를 점검할 때 읽기 전용 SPARQL 질의를 실행합니다.

```sh
plugness-onto query --list
plugness-onto query --root PROJECT --name reach-egress --json
plugness-onto query --root PROJECT \
  --sparql "PREFIX plg: <https://plugness.dev/onto/core#> SELECT ?b WHERE { ?b a plg:Blueprint }" \
  --graph both --format csv
```

질의 대상 그래프는 `--graph` 옵션으로 선택합니다.

- `source` : 프로젝트에서 직접 작성한 원본 트리플만 조회합니다.
- `inferred` : 고정 추론으로 생성된 트리플만 조회합니다.
- `both` : 원본과 추론 트리플을 함께 조회합니다. 지정하지 않으면 이 값이 기본입니다.

`--file`, `--sparql`, `--name` 중 하나로 질의를 지정하고 `--param ?var=<iri>` 또는 따옴표 리터럴로 파라미터를 바인딩할 수 있습니다. `--timeout`은 1–60초로 제한되며, `SELECT`와 `ASK`만 허용합니다.

그래프 수정, 원격 데이터셋, `SERVICE`, 비결정적 함수는 실행 전에 거부됩니다.

Node·Python 바인딩에서는 `ir.query`로 같은 기능을 호출하며, FEP의 `inferred` 그래프가 CLI의 `both`에 해당합니다. 과거 스냅샷에 대한 SPARQL 질의는 현재 파일을 몰래 읽지 않고 `historical_source_graph_unavailable`을 반환합니다.

## 프로젝트 불변식 활성화

프로젝트 전체에 추가 보안 불변식을 적용하려면 `Project` 리소스에 `plg:enableInvariant`를 선언합니다.

```turtle
@prefix plg: <https://plugness.dev/onto/core#> .
@prefix inv: <https://plugness.dev/onto/invariant/> .

<https://example.org/demo#demo> plg:enableInvariant inv:secret-no-web .
```

명시적으로 켠 불변식만 원본·추론 SHACL 형태 검증 이후에 실행됩니다. 오류 수준 불변식은 컴파일을 중단하고, 경고 수준은 그대로 표시합니다.

감사 질의는 형태 검증 단계까지만 수행하므로 불변식을 위반한 그래프도 조사할 수 있습니다. 불변식은 검증 전용이며 그래프를 수정하거나 Policy 권한을 부여하지 않습니다.

## 명시적 명령 문법 파서

호스트 어댑터가 셸 명령을 추출할 때 사용하는 문법 형식은 `posix_command`, `powershell_command`, `cmd_command` 세 가지입니다. OS를 추측하지 않고 검증된 호스트 manifest에 명시 선언합니다.

순수 파서는 셸을 실제로 실행하지 않고 제한된 리터럴 단순 명령만 해석합니다. 지원하지 않는 변수 확장, 명령 조합, 모호한 인용은 런타임의 `deny` 또는 `ask` 기본선으로 안전하게 실패합니다.

## 다음 단계

- 기본 작성법과 수준 0–3 튜토리얼 : [Ontology 사용자 가이드](ontology.md)
- 내장 12개 감사 질의와 IR 동등 질의 비교 : [감사 질의 목록](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/audit-queries.md)
- 어휘·추론·불변식 상세 : [어휘·추론·불변식](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/vocabulary-and-invariants.md)
