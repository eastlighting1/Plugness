# tools

개발·검사·릴리스 도구 모음입니다. 모든 도구는 어느 디렉터리에서 실행해도 저장소 루트를 자동으로 찾습니다. 아래 경로는 모두 저장소 루트 기준입니다.

## 주요 진입점

| 명령 | 역할 |
| --- | --- |
| `node tools/check.mjs` | 로컬 전체 검사 진입점입니다. 생성 자산 일치 확인(baseline, 오류 카탈로그, 파라미터, 연산 어휘, 커버리지), 라이선스 선언, 적합성 코퍼스, Cargo 빌드·테스트를 순서대로 실행합니다. |
| `python tools/spec/trace-check --check` | 요구사항–테스트 추적표(`docs/development/traceability.md` 등)가 최신 상태인지 확인합니다. `--check` 없이 실행하면 추적표를 다시 생성합니다. |

## 폴더 구성

| 폴더 | 용도 | 주요 도구 |
| --- | --- | --- |
| `spec/` | 명세에서 자산을 생성하고 추적성을 확인합니다 | `contracts.mjs`(오류 카탈로그 → JSON·Rust), `parameters.mjs`, `operation-contract.mjs`, `fault-catalog.mjs`, `baseline.mjs`, `m0-coverage.mjs`, `trace-check`, `vt-report.py`, `generate-m7-reference.py`(CLI·스키마 레퍼런스) |
| `conformance/` | 적합성 벡터를 작성하고 여러 표면(Rust, Node, Python, CLI)에서 실행합니다 | `author-*-vectors.py`, `conformance-cross.mjs`, `conformance-manifest.py`, `m0-conformance.*`, `test-*-vectors.*` |
| `compat/` | 호스트·프런트엔드 버전 호환성 표를 계획하고 실행합니다 | `compatibility.mjs`, `run-compatibility.py`, `compatibility-harness.py`, `package-compatibility.py` |
| `release/` | 소스 아카이브, 검증 증거 자산, 운영 빌드, CI 후보, 릴리스 게이트를 처리합니다 | `source-distribution.py`, `evidence-bundle.py`, `check-source-assets.py`, `build-m3-bundle.ps1`, `verify-production-build.ps1`, `ci-candidate.py`, `verify-ci-release.py`, `release-gate` |
| `audit/` | 의존성 라이선스와 보안 감사를 실행합니다 | `licenses.mjs`, `license-notices.mjs`, `dependency-audit.mjs`, `security-patches.mjs` |
| `bench/` | 성능 측정과 보고서 검증을 수행합니다 | `m7-performance.py`, `m7-runtime-performance.mjs`, `m7-frontend-performance.py`, `measure-*` |
| `product-tests/` | 마일스톤별 제품 회귀 묶음(Windows `test-m*.ps1`, Linux 컨테이너 `test-m*-linux*.sh`, 바인딩·IPC 검사)을 실행합니다 | `test-m3.ps1` … `test-m7-*`, `run-fault-closure.py` |
| `dev/` | 개발 환경을 준비합니다 | `dev-link.ps1`, `prepare-check-python.py` |

`test-*.py`·`test-*.mjs` 중 같은 폴더의 도구 이름을 가진 파일은 해당 도구의 단위 테스트입니다(예: `release/test-source-distribution.py`).

## 작성 규칙

- 새 도구는 위 폴더 중 하나에 둡니다. 저장소 루트는 `Path(__file__).resolve().parents[2]`(Python), `dirname(dirname(dirname(fileURLToPath(import.meta.url))))`(Node.js), `Join-Path $PSScriptRoot '../..'`(PowerShell)로 찾습니다.
- 같은 폴더의 도구는 `Path(__file__).with_name(...)` 또는 `Join-Path $PSScriptRoot ...`로 호출하고, 다른 폴더의 도구는 저장소 루트 기준 경로로 호출합니다.
- 검사 도구는 실패를 통과로 바꾸지 않습니다. 필요한 입력이 없으면 실패로 종료합니다.

## 정리 예정

- `product-tests/`의 마일스톤 이름(`test-m5.ps1` 등)은 기능 이름으로 바꾸거나 `cargo test`로 흡수할 예정입니다.
