# Plugness 아키텍처

> 언어 : [English](../en/architecture.md) | **한국어** | [简体中文](../zh-CN/architecture.md)

Plugness는 공통 정규 중간 표현(IR)과 단일 Rust 코어를 중심으로 **선언형 설정 작성**과 **런타임 정책 집행**을 분리합니다. 프런트엔드가 사람이 관리하는 설정 파일을 검증된 IR로 변환하면, 런타임은 이미 컴파일된 불변 스냅샷만 읽어 빠르게 판정합니다.

## 전체 파이프라인

Strict YAML로 작성하든 RDF/Turtle로 작성하든 모든 프로젝트는 프런트엔드 프로토콜(JSON-RPC/stdio)을 거쳐 동일한 15종 리소스 정규 IR로 모인 뒤 Rust 코어로 전달됩니다.

```mermaid
flowchart TD
    YAML["YAML 프로젝트 (.plugness/ + plugness.yaml)"] --> FY["plugness-frontend-yaml"]
    ONTO["Ontology 프로젝트 (.plugness/onto/ + plugness.onto.ttl)"] --> FO["plugness-frontend-onto"]
    FY --> FEP["프런트엔드 프로토콜 (JSON-RPC / stdio)"]
    FO --> FEP
    FEP --> IR["공통 정규 IR (15종 리소스)"]
    IR --> CORE["plugness 코어 (Rust)"]
    CORE --> VAL["IR 검증 및 스냅샷"]
    CORE --> RT["정책 엔진 및 런타임"]
    CORE --> DRV["호스트 드라이버 및 IPC"]
```

## 핵심 아키텍처 경계

Plugness의 일관성과 감사 가능성은 다섯 가지 경계로 유지됩니다.

1. **실행 경로는 YAML이나 Turtle을 파싱하지 않습니다.** Hook, 활성 세션, `serve` 데몬은 이미 컴파일된 콘텐츠 주소 기반 스냅샷(`snapshots/<id>`)만 읽습니다. 프런트엔드는 `validate`, `plan`, `apply`, `freeze`, `convert`와 세션 시작 시점에만 호출됩니다.
2. **코어는 프런트엔드 출력을 그대로 신뢰하지 않습니다.** 프런트엔드가 내보낸 모든 IR은 스냅샷 ID를 계산하기 전에 코어가 `spec/ir/*.schema.json`, `Project.limits`, 의미 규칙(`PLG-6xxx`)으로 다시 검증합니다.
3. **출처 정보는 설정 동일성과 분리합니다.** 스냅샷 ID는 `origin` 정보를 제외한 정규 JSON의 SHA-256이므로, 의미가 같은 YAML 프로젝트와 온톨로지 프로젝트는 완전히 같은 스냅샷 ID를 얻습니다.
4. **권한 판정은 모델 바깥에서 기본 거부 방식으로 동작합니다.** 도구 호출, 입출력, 위임, 외부 송신은 모두 Rust 코어가 결정론적으로 판정하고 실행 전에 해시 체인 Action Trail에 기록합니다.
5. **모든 진입점이 하나의 코어를 공유합니다.** CLI, Node.js(`bindings/node`), Python(`bindings/python`), MCP, 데몬 IPC가 모두 같은 Rust 코어와 응답 봉투를 사용합니다.

## 저장소별 워크스페이스 크레이트

코어와 두 프런트엔드는 세 개의 독립된 Rust workspace 저장소로 나뉘어 관리됩니다.

- **`Plugness` 저장소**
  - 코어·타입 (`plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core`) : 식별자, 오류 카탈로그, 정규 JSON/IR, OS 프리미티브, 정책·Shield·Ledger·Trail·런타임, 호스트 드라이버, CLI를 담당합니다.
  - 적합성·테스트 (`plugness-conformance`, `test-hosts`) : 다중 표면 적합성 러너와 결정론적 호스트 시뮬레이터를 제공합니다.
- **[`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC) 저장소** (YAML 프런트엔드)
  - 파서·로더·모델 (`iac-syntax`, `iac-loader`, `iac-model`) : Strict YAML 파서/CST, 보안 로더, 리소스 모델을 구현합니다.
  - 팩·병합·축약 (`iac-packs`, `iac-merge`, `iac-rules`) : 팩·프리셋, 계층 병합, `rules:` 축약 전개를 담당합니다.
  - 도구·진단·프로토콜 (`iac-tools`, `iac-diagnostics`, `iac-protocol`) : 포맷터, 진단 메시지, FEP 실행 파일을 제공합니다.
- **[`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto) 저장소** (온톨로지 프런트엔드)
  - 그래프·검증·추론 (`onto-graph`, `onto-shacl`, `onto-infer`) : Turtle/RDF 그래프 적재, SHACL 검증, 고정 추론을 수행합니다.
  - 전개·투영·질의 (`onto-ground`, `onto-project`, `onto-query`, `plugness-frontend-onto`) : 클래스 규칙 전개, IR 투영, 제한 SPARQL, FEP 실행 파일을 담당합니다.

## 다음 단계

- 전체 오류 코드 대역과 원인 조사 흐름 : [오류 코드 안내 (`PLG-nnnn`)](errors.md)
- 빌드·검증·릴리스 절차 : [릴리스 및 검증 절차](release.md)
- 설계 원칙과 규범 문서 : [설계 원칙](../design/Philosophy.md), [용어 사전](../design/Glossary.md), [요구 명세 (SRS)](../design/SRS.md), [구현 계약 목록](../design/contracts/README.md)
