# 저장소 구조와 문서 이동

최근 갱신: 2026-12-18.

## 2026-12-18: 개발 기록 삭제

- `tracking/`, `docs/history/`, 생성 추적표(`traceability.md`, `inspections.md`, `test-gaps.md`), `ci/m*-workflow.yml.template`, `ci/M3.md`, `ci/M7.md`를 지웠다. 이 기록을 만들거나 검사하기만 하던 스크립트도 함께 지웠다. 모두 `v0.1.6` 태그에 남아 있다.
- `compatibility-matrix.json`은 `tools/compat/`으로 옮겼다. 시험 스크립트가 `tracking/`에 쓰던 결과는 git이 무시하는 `target/` 계열 폴더에 쓴다.
- 아래 과거 항목의 `tracking/`, `docs/history/` 언급은 당시 기록이므로 그대로 둔다.

## 2026-12-13: 일회용 파일 정리

- `docs/development/testing/Ecosystem/results/`와 `docs/development/case-studies/results/`의 날짜별 실행 결과를 지웠다. 결론은 [Ecosystem 테스트 케이스](testing/Ecosystem/Test-Cases.md)와 [단독 Codex 실험](case-studies/workload-experiments.md)에 요약했다.
- 위 결과를 만들던 `tools/case-studies/`와 `Test/audit_ecosystem_001_015.py`, `ci.yml`로 대체된 `ci/m0-workflow.yml.template`, 끝난 구조 기획안을 지웠다.
- `Test/scripts/m3-product-parity.ps1`은 `tools/product-tests/`로 옮겼다. `Test/`에는 이제 git이 무시하는 `.runs/`만 생길 수 있다.
- `plugness-iac/evidence/`에는 `check-m1-corpus.mjs`가 읽는 파일 4개만 남겼다. 나머지 189개는 `tracking/iac-evidence/`로 옮겨 릴리스 자산에 넣는다.
- 릴리스 자산은 로컬 사용자 이름을 `user`로 가린 뒤 묶는다.

### 남은 일

- GitHub 저장소를 만든 뒤: `OWNER` 자리 표시 교체, `CODEOWNERS`, 행동 강령 신고 연락처, 비공개 취약점 신고 활성화, DCO 검사 앱 설치.
- 운영 문서 통합, 레퍼런스 분할, `architecture.md`·`release.md`·`errors.md` 작성.
- `tools/product-tests/`의 마일스톤 이름 정리와 `cargo test` 흡수, `xtask` 통합 여부, 남은 `ci/*.template` 정리.
- 공개 crate·패키지 이름의 선점 여부 확인.

## 2026-12-12: 검증 증거를 릴리스 자산으로

구조 기획안 5단계, 결정 D4(A안). `tracking/`에서 저장소에 남는 것은 검토 기록(`*.md`)과 구조 카탈로그 JSON 8개다. 나머지(실행 결과 폴더, 로그, 측정 데이터, 빌드·아카이브 보고 6,282개)는 `.gitignore`가 빼고, 릴리스 때 [`tools/release/evidence-bundle.py`](https://github.com/eastlighting1/Plugness/blob/v0.1.6/tools/release/evidence-bundle.py)가 `plugness-evidence-<버전>.tar.gz` 하나로 묶는다. 해시와 구성은 [`docs/history/verification/`](https://github.com/eastlighting1/Plugness/blob/v0.1.6/docs/history/verification/0.1.0.md)에 남는다. 설명은 [tracking/README.md](https://github.com/eastlighting1/Plugness/blob/v0.1.6/tracking/README.md).

- 남길 파일의 규칙은 `source-distribution.py`의 `tracking_kept` 하나다. 증거 묶음이 이 함수를 가져다 쓰고, `test-evidence-bundle.py`가 `.gitignore`와 git의 계산 결과가 같은지 검사한다.
- 묶음은 결정적이다(정렬, mtime 0, gzip mtime 0). 같은 `tracking/`이면 같은 해시가 나온다. 안에는 파일별 SHA-256 목록 `EVIDENCE-INVENTORY.json`이 있고 `verify`가 이를 검사한다.
- 파일은 저장소 경로 그대로 `Implement/tracking/...`에 담긴다. 그래서 문서의 `tracking/<경로>` 언급은 바꾸지 않았고, `host-probes/`를 근거로 인용하는 설계 문서 4개와 `hosts/README.md`에만 자산 안내를 붙였다. 남는 검토 기록 5개의 링크 22개는 자산 안의 파일을 가리킨다.
- 도구와 CI는 계속 `tracking/`에 결과를 쓴다. 바뀐 것은 저장소에 들어가느냐뿐이다.

## 2026-12-12: 단일 Cargo workspace, spec/·conformance/

Rust workspace 네 개(`plugness`, `plugness-iac`, `plugness-onto`, `test-hosts`)를 루트 `Cargo.toml` 하나로 합치고, 스키마·계약과 적합성 자료를 한곳에 모았다(구조 기획안 4단계, 결정 D2). `fuzz/`는 libFuzzer 설정이 달라 별도 패키지로 남는다.

| 이전 위치 | 새 위치 |
| --- | --- |
| `plugness/crates/*`, `plugness-iac/crates/*`, `plugness-onto/crates/*` | `crates/*` (crate 21개, 이름은 그대로) |
| `test-hosts/` (`src`, `tests`, `Cargo.toml`, `README.md`) | `crates/test-hosts/` |
| `plugness/Cargo.toml`, `plugness-iac/Cargo.toml`, `plugness-onto/Cargo.toml` | 루트 `Cargo.toml` (`members = ["crates/*"]`) |
| 각 workspace의 `Cargo.lock` | 루트 `Cargo.lock` (네 lock의 합집합, 패키지 144개, 버전 변경 없음) |
| 각 workspace의 `target/`, `target-linux/`, `target-msrv/` | 루트 `target/`, `target-linux/`, `target-msrv/` |
| `plugness/bindings` | `bindings/` |
| `plugness/hosts`, `plugness/compat` | `hosts/`, `hosts/compat/` |
| `plugness/schema/ir` | `spec/ir/` |
| `plugness-iac/schemas` | `spec/yaml/` |
| `plugness-onto/schemas`, `shapes`, `vocabulary` | `spec/onto/`, `spec/onto/shapes/`, `spec/onto/vocabulary/` |
| `contracts/{api-operation-list,mcp-tools,parameter-bindings,parameter-catalog}.json` | `spec/api/` |
| `contracts/error-catalog.json`, `contracts/vt-report.schema.json` | `spec/errors/`, `spec/reports/` |
| `Test/conformance` | `conformance/core/` |
| `plugness/conformance/scenarios` | `conformance/scenarios/` |
| `plugness-iac/conformance`, `plugness-onto/conformance` | `conformance/yaml/`, `conformance/onto/` |

`plugness-iac/`과 `plugness-onto/`에는 preset·pack·질의·corpus·전용 도구·기록이 남는다.

함께 고친 것:

- 파일 211개에서 경로 6,831곳: 루트 기준 경로, `../` 상대 경로(`include_str!`, `CARGO_MANIFEST_DIR`, Markdown 링크, `Cargo.toml`의 `path`), 그리고 `--workspace`를 쓰던 스크립트.
- 이전 workspace 범위를 유지했다. `tools/check.mjs`, `ci/msrv.ps1`, 마일스톤 스크립트(`test-m3`~`test-m6`)와 `plugness-iac/tools/check.mjs`는 각자 다루던 crate를 `-p`로 고른다.
- `iac-packs/build.rs`, onto 도구, parity 예제처럼 제품 폴더를 기준으로 경로를 계산하던 코드. crate가 한 단계 얕아져서 `ancestors().nth(3)`로 저장소 루트를 찾던 테스트 5개와 `eval_native_source.rs`의 상위 폴더 계산도 한 단계 줄였다.
- `plugness-onto/corpus/*/index.json`이 가리키던 `conformance/fields/`를 `conformance/onto/fields/`로 바꿨다.
- 소스 아카이브 목록(`source-distribution.py`, `verify-source-archive.py`)과 CI(`.github/workflows/ci.yml`, `dependabot.yml`, `ci/m3`·`m7` 템플릿).
- `compatibility-harness.py`는 과거 소스로 이전 버전을 빌드하므로 두 구조를 모두 인식한다.
- `trace-check`는 `tracking/`의 과거 검토표에 적힌 이전 crate 경로를 새 위치로 따라간다. 검토 기록(`compatibility-matrix.json`, `M7-COVERAGE-*-review.json`)의 경로를 고치고 추적 출력을 다시 생성했다.

`tracking/`의 과거 기록, `plugness-iac/evidence/`의 봉인된 manifest, `seal-m1-evidence.mjs`는 생성 당시 경로를 그대로 둔다.

## 2026-12-12: tools/ 용도별 분류

`tools/`의 도구 116개를 용도별 하위 폴더 9개로 옮겼다(구조 기획안 3단계). `tools/check.mjs`는 CI·README·봉인된 증거가 참조하는 진입점이라 그대로 두었다. 파일 이름은 바꾸지 않았다. 폴더별 설명은 [tools/README.md](../../tools/README.md)에 있다.

| 새 위치 | 옮긴 도구 (이전 위치: `tools/<이름>`) |
| --- | --- |
| `tools/spec/` | `baseline.mjs`, `contracts.mjs`, `fault-catalog.mjs`, `generate-m7-reference.py`, `m0-coverage.mjs`, `m6-ont-catalog.py`, `operation-contract.mjs`, `parameters.mjs`, `test-trace-check.py`, `test-vt-report.py`, `trace-check`, `vt-report.py` |
| `tools/conformance/` | `author-decision-vectors.py`, `author-diagnostic-vectors.py`, `author-live-vectors.py`, `author-snapshot-vectors.py`, `conformance-compare.mjs`, `conformance-corpus.mjs`, `conformance-cross.mjs`, `conformance-cross.py`, `conformance-manifest.py`, `m0-conformance.mjs`, `m0-conformance.py`, `test-conformance-compare.mjs`, `test-conformance-normalizers.mjs`, `test-conformance-normalizers.py`, `test-decision-vectors.mjs`, `test-decision-vectors.py`, `test-reader-vectors.mjs`, `test-reader-vectors.py` |
| `tools/compat/` | `build-compatibility-package.py`, `compatibility-harness.py`, `compatibility-plan.py`, `compatibility.mjs`, `fetch-compatibility.ps1`, `package-compatibility.py`, `run-compatibility.py`, `test-compatibility-harness.py`, `test-compatibility-runner.py`, `test-compatibility.ps1` |
| `tools/release/` | `build-m3-bundle.ps1`, `build-m3-linux-runtime.sh`, `build-m7-linux-release.sh`, `build-source-clean.ps1`, `check-source-assets.py`, `ci-candidate.py`, `finalize-source-build.ps1`, `refresh-m7-release-evidence.py`, `refresh-source-timestamps.py`, `release-gate`, `source-distribution.py`, `test-ci-candidate.py`, `test-m7-release-gate.py`, `test-production-build-wrapper.ps1`, `test-source-distribution.py`, `verify-ci-release.py`, `verify-production-build.ps1`, `verify-source-archive.py` |
| `tools/audit/` | `dependency-audit.mjs`, `license-notices.mjs`, `licenses.mjs`, `security-patches.mjs` |
| `tools/bench/` | `m7-frontend-performance.py`, `m7-performance.py`, `m7-runtime-performance.mjs`, `measure-m7-reader.mjs`, `measure-reader-content-reads.py`, `probe-m7-reader-release.mjs`, `test-m7-performance.py` |
| `tools/product-tests/` | `probe-m2-linux-fs.rs`, `run-fault-closure.py`, `run-m5-linux.ps1`, `test-m2-linux-final-delta.sh`, `test-m2-linux-native-runtime.sh`, `test-m2-linux.sh`, `test-m3-linux-native.sh`, `test-m3-linux.sh`, `test-m3.ps1`, `test-m4-bindings.mjs`, `test-m4-bindings.py`, `test-m4-linux.sh`, `test-m4-product.mjs`, `test-m4.ps1`, `test-m5-bindings.py`, `test-m5-linux-checkpoint.sh`, `test-m5-linux-claude.sh`, `test-m5-linux-cleanup.sh`, `test-m5-linux-final.sh`, `test-m5-linux-storage.sh`, `test-m5-linux.sh`, `test-m5-product.mjs`, `test-m5.ps1`, `test-m6-bindings.py`, `test-m6-linux-fuzz.sh`, `test-m6-linux.sh`, `test-m6-product.mjs`, `test-m6.ps1`, `test-m7-demo.ps1`, `test-m7-examples.mjs`, `test-m7-linux-product.py`, `test-m7-linux-runtime.sh`, `test-m7-linux.sh`, `test-m7-node-open.mjs`, `test-m7-terminology.py` |
| `tools/case-studies/` | `audit-ecosystem-integrations.py`, `audit-ecosystem-stories.mjs`, `build-case-study-docs.py`, `codex-case-study-probe.py`, `codex-inventory-observe.py`, `collect-case-study-results.py`, `collect-story-model-evidence.mjs`, `run-codex-case-studies.py`, `summarize-ecosystem-audit.py`, `validate-story-corrections.mjs` |
| `tools/dev/` | `dev-link.ps1`, `prepare-check-python.py` |

함께 고친 것:

- 각 도구의 저장소 루트 계산을 한 단계 깊게 고쳤다(Python `parents[1]` → `parents[2]`, Node `dirname`·`'..'`·`new URL('../')`, Node 바인딩 import, PowerShell `$PSScriptRoot '..'`). 다른 폴더로 간 형제 도구 호출(`product-tests/test-m6.ps1` → `audit/licenses.mjs`)도 고쳤다.
- 저장소 전체에서 `tools/<이름>` 참조 123곳(CI 템플릿, 문서, Rust 테스트, 생성 코드 머리말, 도구 상호 호출).
- `trace-check`와 `release-gate`는 확장자가 없어 2단계 경로 수정에서 빠졌었다. `docs/` 경로와, 생성 문서가 `docs/development/`로 내려간 데 맞춰 링크 깊이(`../` → `../../`)를 고쳤다.
- `trace-check`의 입력인 검토 기록 `tracking/M7-COVERAGE-NFR-review.json`의 도구 경로 4곳을 고쳤다.
- `trace-check` 출력(`traceability.md`, `inspections.md`, `test-gaps.md`, `tracking/M7-COVERAGE.json`)과 `tracking/baseline.json`, `tracking/m0-requirement-coverage.json`을 다시 생성했다. 추적 출력은 이전 생성 이후의 코드 변경도 반영한다(예: 자동 검증 산출물이 연결된 요구사항 656 → 670).
- `tracking/`의 그 밖의 과거 기록과 `plugness-iac/evidence/`의 봉인된 manifest는 생성 당시 경로를 그대로 둔다.

## 2026-12-12: 독자별 문서 구조

`docs/`를 읽는 사람에 따라 `user/`, `reference/`, `operations/`, `design/`, `development/`, `history/`로 나눴다(구조 기획안 2단계). 파일 내용은 바꾸지 않고 위치와 경로만 고쳤다.

| 이전 위치 | 현재 위치 |
| --- | --- |
| `docs/contracts` | `docs/design/contracts` |
| `docs/Glossary.md` | `docs/design/Glossary.md` |
| `docs/Philosophy.md` | `docs/design/Philosophy.md` |
| `docs/rfcs` | `docs/design/rfcs` |
| `docs/SRS-Annexes` | `docs/design/SRS-Annexes` |
| `docs/SRS.md` | `docs/design/SRS.md` |
| `docs/case-studies` | `docs/development/case-studies` |
| `docs/inspections.md` | `docs/development/inspections.md` |
| `docs/repository-layout.md` | `docs/development/repository-layout.md` |
| `docs/test-gaps.md` | `docs/development/test-gaps.md` |
| `docs/testing` | `docs/development/testing` |
| `docs/traceability.md` | `docs/development/traceability.md` |
| `plugness/M2-runtime.md` | `docs/history/M2-runtime.md` |
| `plugness/M3-hosts.md` | `docs/history/M3-hosts.md` |
| `plugness/M4-runtime.md` | `docs/history/M4-runtime.md` |
| `docs/WBS.md` | `docs/history/WBS.md` |
| `docs/guides/m7-operations.md` | `docs/operations/handover-and-recovery.md` |
| `docs/guides/m5-operations.md` | `docs/operations/runtime-operations.md` |
| `docs/guides/reference.md` | `docs/reference/cli-and-schema.md` |
| `docs/case-studies/stories` | `docs/user/case-studies` |
| `docs/guides/ecosystem` | `docs/user/ecosystem` |
| `docs/guides/m6-ontology-depth.md` | `docs/user/ontology-advanced.md` |
| `docs/guides/ontology.md` | `docs/user/ontology.md` |
| `docs/guides/presets.md` | `docs/user/presets.md` |
| `docs/guides/yaml.md` | `docs/user/yaml.md` |

함께 고친 것:

- 저장소 안 Markdown의 상대 링크(30개 파일, 4,337개 링크)와 본문에 적힌 저장소 경로(명세·테스트 설계 등 172곳).
- 도구·테스트·생성 JSON이 참조하는 경로(`tools/`, `Test/`, `eval/`, `contracts/`, `ci/`, `plugness-iac/`, `plugness-onto/`, `.github/`의 88곳). `eval/fixtures.sha256`은 `eval/author_fixture_manifest.py`로 다시 만들었다.
- `tracking/baseline.json`, `tracking/m0-requirement-coverage.json`을 `tools/spec/baseline.mjs`, `tools/spec/m0-coverage.mjs`로 다시 만들었다. 경로 외의 요구사항·케이스 목록은 같다. 커버리지 후보 줄 번호는 이전 생성 이후의 코드 변경을 반영한다.
- `docs/**/results/`의 증거 원본(JSON, 로그)과 해시 목록은 바꾸지 않았다. 결과 보고서 Markdown 4개의 상대 링크만 새 위치로 고쳤다(해시 목록 대상이 아님).
- `tracking/`의 과거 기록은 생성 당시 경로를 그대로 둔다.

## 2026-12-04: 루트 문서를 docs/로

### 이동 규칙

| 이전 위치(Implement 기준) | 현재 위치 |
| --- | --- |
| 루트 SRS.md / WBS.md / Philosophy.md / Glossary.md | `docs/`의 같은 파일명 |
| SRS-Annexes/ | `docs/SRS-Annexes/` |
| guides/ | `docs/guides/` |
| rfcs/ | `docs/rfcs/` |
| contracts/*.md | `docs/contracts/` |
| Test/Test-Cases.md / Test/Test-Scenarios.md | `docs/testing/` |
| Test/cases/ / Test/scenarios/ / Test/Ecosystem/ | `docs/testing/`의 같은 하위 폴더 |

과거 검증 로그·서명·해시·아카이브는 생성 당시 경로를 기록할 수 있습니다. 해당 증거의 원문을 현재 실행 결과인 것처럼 고쳐 쓰지 않습니다. 위 표로 현재 소스 위치를 찾습니다. 현재 구조를 읽는 baseline 및 계약 생성 도구의 경로는 새 위치를 사용합니다. 생성 카탈로그 갱신은 제품 재검증이나 출시 판정 갱신을 의미하지 않습니다.

### 유지한 위치

Rust workspace, Python/Node binding, vendor의 상대 경로는 유지합니다. 실행 fixture와 script는 `Test/`, JSON 계약은 `contracts/`에 남습니다. 소스·fixture에 밀접한 README와 평가 task.md는 해당 데이터 옆에 둡니다. `tracking/` 문서는 증거와 결합된 개발 기록이므로 일반 제품 문서와 합치지 않습니다.

### 생성물과 배포

`dist/`, `artifacts/`, toolchain, build target, 런타임 테스트 폴더와 언어 캐시는 소스와 구분합니다. 이번 정리에서 기존 생성물이나 검증 증거를 삭제하지 않았습니다. `.gitignore`는 새 Git 추가 대상에서 생성물을 제외합니다. 이미 추적된 파일의 추적을 제거하는 기능은 아닙니다.

소스 아카이브는 `tools/release/source-distribution.py`의 명시적 디렉터리 목록으로 구성합니다. 문서는 `docs/`로 포함하며 local run·cache를 제외합니다. `tracking/`은 기존 정책대로 선택된 구조 카탈로그와 루트 Markdown만 포함합니다. 과거 기록에 언급된 모든 실행 로그를 배포한다는 뜻은 아닙니다.

PyPI/Node 배포의 진입점은 각 binding 디렉터리입니다. 배포 이름·버전·게시 여부·릴리스 승인 상태는 폴더 이동으로 변경하지 않습니다.
