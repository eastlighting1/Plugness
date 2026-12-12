# tracking/

개발 이력과 검증 기록을 둔다. 저장소에는 두 종류만 들어간다.

- 검토·인수 기록(`*.md`): 작업 단위별 인수 기준, 점검 결과, 남은 한계. `tools/spec/trace-check`와 `tools/spec/m0-coverage.mjs`가 이 표를 읽는다.
- 구조 카탈로그(JSON 8개): `baseline.json`, `compatibility-matrix.json`, `m0-requirement-coverage.json`, `M6-ONT-CATALOG.json`, `M7-COVERAGE.json`, `M7-COVERAGE-PHI-review.json`, `M7-COVERAGE-NFR-review.json`, `M7-COVERAGE-terminology.json`. 생성기의 입력이거나 `--check`로 검사하는 출력이다.

그 밖의 파일(실행 결과 폴더, 로그, 측정 데이터, 빌드·아카이브 보고)은 검증 증거다. 도구와 CI는 계속 이 폴더에 쓰지만 `.gitignore`가 저장소에서 뺀다. 릴리스 때 [`tools/release/evidence-bundle.py`](../tools/release/evidence-bundle.py)가 이를 릴리스 자산 하나로 묶고, 해시와 구성은 [`docs/history/verification/`](../docs/history/verification/)에 버전별로 남는다.

```sh
python tools/release/evidence-bundle.py build --version <버전> --out dist/plugness-evidence-<버전>.tar.gz --summary docs/history/verification/<버전>.md
```

자산 안의 파일은 저장소 경로 그대로 `Implement/tracking/...`에 있다. 이 폴더의 기록이 가리키는 증거 파일(예: `host-probes/`, `*.log`)이 저장소에 없으면 해당 버전의 자산에서 찾는다.

어느 파일이 저장소에 남는지는 `tools/release/source-distribution.py`의 `tracking_kept`가 정하고, `.gitignore`와 증거 묶음이 같은 규칙을 따른다. `tools/release/test-evidence-bundle.py`가 세 곳이 일치하는지 검사한다.

`iac-evidence/`는 2026-12-13에 `plugness-iac/evidence/`에서 옮긴 파일이다. 예전 기록이 `plugness-iac/evidence/<이름>`으로 인용하는 파일은 자산의 `tracking/iac-evidence/<이름>`에 있다. 자산에서는 로컬 사용자 이름을 `user`로 가린다.
