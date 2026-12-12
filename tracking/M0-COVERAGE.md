# M0 requirement trace inventory

`m0-requirement-coverage.json`은 WBS 3.1, 3.2.1–3.2.4, 3.3의 **717개 requirement를 빠짐없이 나열한 검토 대장**이다. 구현 완료 대장이나 완료율이 아니다. 원본 WBS 및 baseline은 변경하지 않는다.

## 생성 및 검사

workspace 루트에서:

```text
node Implement/tools/m0-coverage.mjs
node Implement/tools/m0-coverage.mjs --check
```

도구는 `tracking/baseline.json`의 정의 ID/위치를 사용하고 WBS dictionary의 Requirements claimed 셀에서 selector와 개수를 직접 추출한다. 정확한 ID는 단일 requirement로, family는 마지막 숫자 구간을 제외한 이름으로 매칭한다. `CON-`, `IR-`, `CHK-`의 후행 하이픈도 처리한다. 각 selector의 실제 ID 수가 WBS 선언 개수와 다르면 실패한다. baseline의 규범 source hash가 현재 파일과 다른 경우에도 실패한다.

| WBS | 추출 requirement 수 |
| --- | ---: |
| 3.1 | 18 |
| 3.2.1 | 406 |
| 3.2.2 | 87 |
| 3.2.3 | 41 |
| 3.2.4 | 118 |
| 3.3 | 47 |

`--check`는 같은 입력에서 생성할 JSON과 저장된 JSON의 정확한 일치를 검사한다. 규범·WBS·baseline hash, 검토 보고서 hash/원문행, 검색 대상 파일 hash/라인 또는 추출 결과가 달라지면 drift가 발생한다. 이것은 새 코드의 수용 시험이 아니다. 변경 후 재생성하고 증거를 다시 검토해야 한다.

## JSON의 의미

- `requirements`: 모든 ID, 소속 WBS, baseline 위치와 원문행, candidate 목록, 별도 검증 기록 연결. baseline의 `definitions`에는 일부 cross-reference 행도 포함되므로 모든 위치가 독립 정의라는 뜻은 아니다.
- `reviewStatus`: 보고서에 실제 검토 행이 있고 명시적 U/unreviewed 상태가 아니면 `reviewed-with-scoped-evidence`. 이는 **범위를 명시한 검토 근거가 연결되었다는 뜻이며 요구사항 전체 수용 완료가 아니다.** `acceptanceStatus`는 별도로 `not-certified-by-this-inventory`를 유지한다. 누락 또는 명시적 미검토 행은 `unreviewed`로 남는다.
- `reviewedScope`: 해당 검토 보고서의 상대 경로, 파일 SHA-256, 1-based 행 번호와 **표의 Markdown 행 전체를 원문 그대로** 저장한다. 원문에 남은 partial/후속 통합 조건을 도구가 pass 또는 complete로 바꾸지 않는다. 파일 hash는 보고서 서문·status legend·실행 기록까지 연결한다.
- `reviewDocuments` / `reviewIntegrity`: 아래 네 보고서의 18+406+246+47행과 고유 ID 717개를 검사한다. 중복/소속 밖 ID는 즉시 거부한다. 누락/명시적 미검토는 생성 JSON에 남기고 명령을 실패시킨다. `--check`도 같은 무결성 검사를 통과해야 한다.
- `candidates`: source/test/fixture의 정확한 ID 토큰 문자 일치만 수집한다. `candidate-only`이므로 테스트 실행 또는 해당 요구 전체 충족을 뜻하지 않는다. inline unit test와 구현 코드는 source 파일 안에서 구분하지 않는다.
- `verifiedMappings`: 직접 실행·확인한 좁은 검증만 별도로 기록한다. 현재 IR-23/IR-26의 한 nested canonical golden vector에 대한 Windows 실행 기록 한 건이다. 모든 hash 입력, set 정렬, Linux 동등성 또는 두 requirement 전체 충족을 검증한 것이 아니다.
- `sha256AtExecution`: 검증 시 확인한 구현·테스트·fixture hash를 고정한다. 생성 시 자동 갱신하지 않는다. 파일이 변경되면 `unchanged` 및 `currentEvidenceFilesUnchanged`가 false가 된다. true도 dependency/compiler/실행 환경 전체가 동일하다는 뜻은 아니다. 새로운 실행 증거 없이 날짜·결과·hash를 갱신해서는 안 된다.
- `scannedFiles`: 검색 범위 파일의 hash. `inputs`: WBS/baseline/규범 파일 hash. 실행 코드 변경에 따른 stale candidate 위치를 `--check`로 감지할 수 있다.

2026-12-01의 formatVersion 2는 다음 보고서를 연결한다. 전체 717개 행은 검토 범위가 연결된 상태이며, 완료율은 산출하지 않는다.

| 보고서 | 소속 WBS | 검토 행 |
| --- | --- | ---: |
| M0-31-ACCEPTANCE.md | 3.1 | 18 |
| M0-321-ACCEPTANCE.md | 3.2.1 | 406 |
| M0-322-324-ACCEPTANCE.md | 3.2.2–3.2.4 | 246 |
| M0-33-ACCEPTANCE.md | 3.3 | 47 |

`verifiedMappings`의 기존 실행 결과/실행 시 hash는 이 보고서 연계 작업에서 변경하지 않았다. 보고서가 새 실행 증거를 기술해도 과거 golden 실행 기록을 자동으로 최신 실행으로 재명명하지 않는다.

검색 범위는 `plugness/crates`, `tools`, `Test/conformance`의 `.rs/.mjs/.py/.json`이다. target/node_modules/.git 및 생성기 자신은 제외한다. 주석/문자열도 candidate가 되며, `IR-23–26` 같은 범위에서 생략된 ID를 확장하지 않는다. ID 표기 없이 구현한 코드나 검색 범위 밖의 문서는 수집하지 않는다. **candidate가 없다고 미구현으로 판정하거나, candidate가 있다고 완료로 판정하지 않는다.** 규범행 전체를 저장하므로 이후 사람이 하위 조건 단위로 검토할 수 있다.

## 이번 실제 검증

2026-11-30 Windows x64, rustc 1.94.1에서 아래 명령을 실행했다.

```text
cargo test --manifest-path Implement/plugness/Cargo.toml --offline --locked -p plugness-ir --test m0_conformance ir23_ir26_composed_nested_utf16_golden_has_independent_digest -- --exact
```

결과: `1 passed; 0 failed; 3 filtered out`. 병렬 작업으로 테스트 파일이 변경된 뒤 이 명령을 다시 직접 실행하고 증거 hash를 갱신했다. 구현 canonicalizer, 독립 digest를 단언하는 테스트, JSON golden fixture를 직접 확인한 뒤 기록했다. 컴파일 중 OneDrive incremental cache hard-link 실패 경고가 있었고 copy fallback으로 실행은 성공했다.

생성 및 `--check` 실행도 성공했다. JSON에 의도적으로 줄바꿈을 추가했을 때 drift 거부를 확인하고 원본을 복원했다. 병렬 구현으로 검색 대상이 변경되어 재생성한 뒤 `--check`를 다시 통과했다. 마지막 확인 시 검색 파일은 288개였다. 수치는 inventory 크기이며 완료율이 아니다. Rust 1.85 MSRV, Linux, 나머지 전체 수용 조건은 이 기록으로 인증하지 않는다.

2026-12-01 보고서 연계 후 생성과 `--check`가 717 requirement / 717 고유 검토행 / 검색 파일 303개로 성공했다. 추가로 파일을 수정하지 않는 메모리 내 read/write 대체로 보고서의 행 누락, 명시적 U 상태, 중복 ID를 각각 주입했다. 세 경우 모두 거부되었고, 누락/U의 생성 결과에는 해당 requirement가 `unreviewed`로 유지됨을 확인했다. 검색 파일 수는 이후 구현 추가에 따라 변한다.
