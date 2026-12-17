# tracking/

개발 이력과 검증 기록을 보관하는 폴더입니다. Git 저장소에는 다음 두 종류만 포함됩니다.

- **검토·인수 기록(`*.md`)**: 작업 단위별 인수 기준, 점검 결과, 남은 한계를 기록합니다. `tools/spec/trace-check`와 `tools/spec/m0-coverage.mjs`가 이 표를 읽습니다.
- **구조 카탈로그(JSON 8개)**: `baseline.json`, `compatibility-matrix.json`, `m0-requirement-coverage.json`, `M6-ONT-CATALOG.json`, `M7-COVERAGE.json`, `M7-COVERAGE-PHI-review.json`, `M7-COVERAGE-NFR-review.json`, `M7-COVERAGE-terminology.json`입니다. 생성기의 입력이거나 `--check`로 검사하는 출력 파일입니다.

실행 결과 폴더, 로그, 측정 데이터, 빌드·아카이브 보고서 같은 원시 검증 증거는 `.gitignore`로 저장소에서 제외합니다. 릴리스 시 [`tools/release/evidence-bundle.py`](../tools/release/evidence-bundle.py)로 하나의 릴리스 자산으로 묶고, 해시와 구성 요약은 [`docs/history/verification/`](../docs/history/verification/)에 버전별로 기록합니다.

```sh
python tools/release/evidence-bundle.py build --version <버전> --out dist/plugness-evidence-<버전>.tar.gz --summary docs/history/verification/<버전>.md
```

이 폴더의 기록이 참조하는 원시 증거 파일(예: `host-probes/`, `*.log`)이 저장소에 없다면 해당 버전의 릴리스 증거 자산에서 확인할 수 있습니다.

저장소에 유지할 파일 목록은 `tools/release/source-distribution.py`의 `tracking_kept`에서 관리하며, `.gitignore`와 증거 묶음이 같은 규칙을 따릅니다. 세 곳의 일치는 `tools/release/test-evidence-bundle.py`가 검증합니다.

`iac-evidence/`는 2026-12-13에 이전된 자료이며, 릴리스 증거 자산에서는 `tracking/iac-evidence/<이름>` 경로에 보관합니다(로컬 사용자 이름은 `user`로 마스킹합니다).
