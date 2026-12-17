# 릴리스 및 검증 절차

> 언어: [English](../en/release.md) | **한국어** | [简体中文](../zh-CN/release.md)

이 문서는 Plugness의 재현 가능한 빌드, 검증, 릴리스 자산 패키징 절차를 요약합니다.

## 1. 로컬 및 CI 검사

저장소 루트에서 전체 검사 진입점을 실행합니다.

```sh
python assemble.py
node tools/check.mjs
python tools/spec/trace-check --check
```

`tools/check.mjs`는 생성 계약(baseline, 오류 카탈로그, 파라미터, 연산 어휘, 커버리지), 라이선스 고지, 적합성 코퍼스, 그리고 전체 Cargo workspace 빌드·테스트(`MSRV 1.85`, edition 2024)를 확인합니다.

## 2. 검증된 실행 Bundle 빌드

실행 가능한 bundle에는 `plugness` 코어, `plugness-frontend-yaml`, `plugness-frontend-onto`, 해시가 고정된 `frontends.lock`, 버전 관리 호스트 manifest가 함께 포함됩니다.

```powershell
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/plugness-bundle
```

프로덕션 bundle에서는 fault injection이 비활성화되며, 이 상태는 `plugness doctor --json`으로 확인할 수 있습니다.

## 3. 소스 아카이브 및 검증 증거 자산

**결정론적 소스 아카이브**는 `target/`, 캐시, 원시 실행 로그를 제외한 재현 가능한 PAX tar 아카이브와 `SOURCE-INVENTORY.json`을 생성합니다.

```sh
python tools/release/source-distribution.py --out dist/plugness-source.tar
```

**검증 증거 릴리스 자산**은 git에서 제외되는 `tracking/`의 원시 실행 출력, 로그, 측정 데이터를 별도 아카이브로 묶습니다.

```sh
python tools/release/evidence-bundle.py build --version <VERSION> --out dist/plugness-evidence-<VERSION>.tar.gz --summary docs/history/verification/<VERSION>.md
python tools/release/evidence-bundle.py verify dist/plugness-evidence-<VERSION>.tar.gz --summary docs/history/verification/<VERSION>.md
```

해시 계산 전에 로컬 사용자 이름은 `user`로 가려지며, `EVIDENCE-INVENTORY.json`이 파일별 SHA-256을 고정합니다.

## 4. 릴리스 게이트 및 패키징 경계

- **패키지 경계**: Rust workspace([Cargo.toml](../../Cargo.toml)), Node.js([bindings/node/package.json](../../bindings/node/package.json)), Python([bindings/python/plugness/pyproject.toml](../../bindings/python/plugness/pyproject.toml))로 구분됩니다.
- **릴리스 판정**: 로컬 단위·합성 호스트 테스트 통과는 실제 호스트 G0 실측, 유료 모델 평가(`eval/`), 장시간 fuzz, 성능 게이트와 구분합니다. 미실행 게이트는 인수 원장(`tracking/M7-ACCEPTANCE.md`)에 `not_run`으로 유지합니다.
- 세 저장소의 PyPI·npm 게시 방식과 Windows ZIP 빌드 방법은 [독립 배포 절차](../../BUILD-PACKAGES.md)에서 확인하세요.
