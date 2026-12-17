# 릴리스 및 검증 절차

> 언어 : [English](../en/release.md) | **한국어** | [简体中文](../zh-CN/release.md)

이 문서는 Plugness의 재현 가능한 빌드, 검증, 릴리스 자산 패키징 절차를 정리합니다.

## 1. 로컬 및 CI 검사

저장소 루트에서 전체 검사 진입점을 실행합니다.

```sh
python assemble.py
node tools/check.mjs
```

`tools/check.mjs`는 생성 계약(오류 카탈로그, 파라미터, 연산 어휘), 라이선스 고지, 적합성 코퍼스, 전체 Cargo workspace 빌드·테스트(`MSRV 1.85`, edition 2024)를 한 번에 확인합니다.

## 2. 검증된 실행 번들 빌드

실행 가능한 번들에는 `plugness` 코어, `plugness-frontend-yaml`, `plugness-frontend-onto`, 해시가 고정된 `frontends.lock`, 버전 관리 호스트 manifest가 함께 포함됩니다.

```powershell
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/plugness-bundle
```

프로덕션 번들에서는 fault injection이 비활성화되며, 이 상태는 `plugness doctor --json`으로 확인할 수 있습니다.

## 3. 소스 아카이브

**결정론적 소스 아카이브**는 `target/`, 캐시, 원시 실행 로그를 제외한 재현 가능한 PAX tar 아카이브와 `SOURCE-INVENTORY.json`을 생성합니다.

```sh
python tools/release/source-distribution.py --out dist/plugness-source.tar
```

## 4. 릴리스 게이트 및 패키징 경계

- **패키지 경계**
  - Rust workspace : [Cargo.toml](../../Cargo.toml)
  - Node.js 바인딩 : [bindings/node/package.json](../../bindings/node/package.json)
  - Python 바인딩 : [bindings/python/plugness/pyproject.toml](../../bindings/python/plugness/pyproject.toml)
- **릴리스 판정 기준**
  - 로컬 단위·합성 호스트 테스트 통과는 실제 호스트 G0 실측, 유료 모델 평가(`eval/`), 장시간 fuzz, 성능 게이트와 구분해 관리합니다.
  - 미실행 게이트는 `not_run`으로 표시하며 0 실패로 간주하지 않습니다.

## 다음 단계

- 세 저장소의 PyPI·npm 게시 방식과 Windows ZIP 빌드 : [독립 배포 절차](../../BUILD-PACKAGES.md)
- 운영 환경 배포·실측·복구 절차 : [운영·인수인계·복구 통합 가이드](operations.md)
- 전체 아키텍처와 크레이트 구성 : [Plugness 아키텍처](architecture.md)
