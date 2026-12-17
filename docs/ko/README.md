# Plugness 문서 안내

> 언어 : [English](../en/README.md) | **한국어** | [简体中文](../zh-CN/README.md) | [전체 색인](../README.md)

Plugness 문서는 목적에 따라 입구, 설정 작성 가이드, 운영, 레퍼런스 및 설계 문서로 나뉩니다. 처음 방문했다면 [프리셋과 예제](presets.md)나 [Agent Ecosystem 기능 설명서](../user/ecosystem/README.md)부터 시작하세요.

## 시작하기 및 설정 작성

- [프리셋과 예제](presets.md) : 7개 기본 프리셋 요약과 Codex 적용 예시
- [YAML 사용자 가이드](yaml.md) : `plugness-iac`로 설정을 작성하는 방법 (수준 0–3)
- [Ontology 사용자 가이드](ontology.md) : `plugness-onto`로 설정을 작성하는 방법 (수준 0–3)
- [Ontology 추론·정책 전개·감사 질의](ontology-advanced.md) : `plugness-onto explain`, SPARQL 감사 질의, 불변식 활성화

## 운영 및 릴리스

- [운영·인수인계·복구 통합 가이드](operations.md) : 계획·실측·적용, Knowledge 버전, Watch 지표·알람, Egress·Connector, 장애 조사와 복구
- [릴리스 및 검증 절차](release.md) : 로컬·CI 검사, 실행 번들 빌드, 소스 아카이브, 검증 증거 자산

## 프런트엔드별 상세 문서

- **YAML 프런트엔드** (`plugness-iac`)
  - [Plugness-IaC README](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md)
  - [사용자 가이드](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/ko/guide.md)
  - [문법과 병합 규칙](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/ko/syntax-and-merge.md)
  - [팩과 프리셋 상세](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/ko/packs-and-presets.md)
- **Ontology 프런트엔드** (`plugness-onto`)
  - [Plugness-Onto README](https://github.com/eastlighting1/Plugness-Onto/blob/main/README.ko.md)
  - [사용자 가이드](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/guide.md)
  - [어휘·추론·불변식](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/vocabulary-and-invariants.md)
  - [감사 질의 목록](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/audit-queries.md)
  - [표기 동등성 안내](https://github.com/eastlighting1/Plugness-Onto/blob/main/docs/ko/parity.md)

## 상세 설명서, 레퍼런스 및 설계

- **설명서와 실전 사례**
  - [Agent Ecosystem 기능 설명서 (01–09장)](../user/ecosystem/README.md)
  - [케이스 스터디 (CS-A–F)](../user/case-studies/README.md)
- **레퍼런스 및 바인딩**
  - [아키텍처](architecture.md)
  - [오류 코드 안내 (`PLG-nnnn`)](errors.md)
  - [CLI·스키마 레퍼런스](../reference/cli-and-schema.md)
  - [Node.js 바인딩](../../bindings/node/README.ko.md)
  - [Python 바인딩](../../bindings/python/README.ko.md)
- **설계 및 규범 문서**
  - [요구 명세 (SRS)](../design/SRS.md)
  - [설계 원칙](../design/Philosophy.md)
  - [용어 사전](../design/Glossary.md)
  - [구현 계약 목록](../design/contracts/README.md)
