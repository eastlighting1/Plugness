# Plugness 아키텍처

> 언어: [English](../en/architecture.md) | **한국어** | [简体中文](../zh-CN/architecture.md)

Plugness는 공통 정규 중간 표현(IR)과 단일 Rust 코어를 중심으로 **선언형 설정 작성**과 **런타임 정책 집행**을 분리합니다.

## 전체 파이프라인

```text
  YAML (.plugness/ + plugness.yaml)      Ontology (.plugness/onto/ + plugness.onto.ttl)
                 │                                             │
                 ▼                                             ▼
       plugness-frontend-yaml                        plugness-frontend-onto
     (Strict YAML, 팩, 병합,                        (Turtle, SHACL, 고정 추론,
      rules 축약, Brief)                             클래스 규칙 grounding, SPARQL)
                 │                                             │
                 └──────► 프런트엔드 프로토콜 (JSON-RPC/stdio) ◄─┘
                                       │
                                       ▼
                           공통 정규 IR (15종 리소스)
                                       │
                                       ▼
                        plugness 코어 (Rust Workspace)
          ┌────────────────────────────┼────────────────────────────┐
          ▼                            ▼                            ▼
    IR 및 검증                  판정 및 런타임                 호스트 드라이버 · IPC
  - 스키마·limits 검사        - 정책 엔진, Input/Output Shield - Claude Code (hook)
  - 의미 검증 (PLG-6xxx)      - Credential Broker, Budget     - Codex (App Server)
  - 스냅샷 · Golden Image     - Workcell, Task Ledger         - Node / Python / MCP
  - Reader · 출처(provenance) - Live Config · Action Trail    - 데몬 (`serve`)
```

## 핵심 아키텍처 경계

1. **실행 경로에서는 YAML과 Turtle을 파싱하지 않습니다.** Hook, 세션, 데몬은 이미 컴파일된 콘텐츠 주소 기반 스냅샷만 읽습니다. 프런트엔드는 `validate`, `plan`, `apply`, `freeze`, `convert` 및 세션 시작 시점에만 호출됩니다.
2. **코어는 프런트엔드 출력을 그대로 신뢰하지 않습니다.** 프런트엔드가 생성한 모든 IR은 스냅샷 ID를 계산하기 전에 코어에서 `spec/ir/*.schema.json`, `Project.limits`, 의미 규칙(`PLG-6xxx`)으로 다시 검증됩니다.
3. **출처(provenance)는 설정 동일성과 분리됩니다.** 스냅샷 ID는 `origin`을 제외한 정규 JSON의 SHA-256이므로, 의미가 같은 YAML과 온톨로지 프로젝트는 완전히 같은 스냅샷 ID를 생성합니다.
4. **권한 판정은 모델 바깥에서 fail-closed로 수행합니다.** 도구 호출, 입출력, 위임, 외부 송신은 모두 Rust 코어가 결정론적으로 판정하고 실행 전에 해시 체인 Action Trail에 기록합니다.
5. **모든 진입점이 동일한 코어를 공유합니다.** CLI, Node.js(`bindings/node`), Python(`bindings/python`), MCP, 데몬 IPC 모두 같은 Rust 코어와 응답 봉투(envelope)를 사용합니다.

## 저장소별 워크스페이스 크레이트 구성

Plugness 코어와 두 프런트엔드는 각각 독립된 Rust 워크스페이스 저장소로 관리됩니다.

| 저장소 | 경로 | 계층 | 크레이트 | 책임 |
| --- | --- | --- | --- | --- |
| `Plugness` | `crates/` | 코어 · 타입 | `plugness-types`, `plugness-ir`, `plugness-platform`, `plugness-core` | 식별자, 오류 카탈로그, 정규 JSON·IR, OS 프리미티브, 정책·Shield·Ledger·Trail·런타임, 호스트 드라이버, CLI |
| `Plugness` | `crates/` | 적합성 · 테스트 | `plugness-conformance`, `test-hosts` | 다중 표면 적합성 러너 및 결정론적 호스트 시뮬레이터 |
| [`Plugness-IaC`](https://github.com/eastlighting1/Plugness-IaC) | `crates/` | YAML 프런트엔드 | `iac-syntax`, `iac-loader`, `iac-model`, `iac-packs`, `iac-merge`, `iac-rules`, `iac-tools`, `iac-diagnostics`, `iac-protocol` | Strict YAML 파서·CST, 보안 로더, 팩·프리셋, 계층 병합, `rules:` 축약, FEP 실행 파일 |
| [`Plugness-Onto`](https://github.com/eastlighting1/Plugness-Onto) | `crates/` | 온톨로지 프런트엔드 | `onto-graph`, `onto-shacl`, `onto-infer`, `onto-ground`, `onto-project`, `onto-query`, `plugness-frontend-onto` | Turtle·RDF 그래프, SHACL 검증, 고정 추론, 클래스 규칙 grounding, IR 투영, 제한 SPARQL, FEP 실행 파일 |

## 더 읽기

- [설계 원칙](../design/Philosophy.md) · [용어 사전](../design/Glossary.md) · [요구 명세(SRS)](../design/SRS.md)
- [구현 계약 목록](../design/contracts/README.md)
- [오류 코드 안내](errors.md) · [릴리스 및 검증](release.md)
