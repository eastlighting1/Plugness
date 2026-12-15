# 단일 Codex 개발 하네스 구성 예제

이 디렉터리를 프로젝트 root로 사용한다. [HC01 구성 순서](../../docs/development/case-studies/hc01-code-harness.md)와 함께 읽는다.

```text
plugness.yaml                  Domain, Workcell, Class
.plugness/blueprints/           Agent 정의와 Tool Port·경계·검사 참조
.plugness/briefs/               작업 입력 템플릿
.plugness/policies/             행동 정책
.plugness/shields/              입력·출력 검사
.plugness/checks/               완료 조건과 검사 명령
task.yaml                      실행별 Boot Brief 값
src/                           하네스가 수정할 시험용 코드
tests/                         고정 회귀 검사
```

2026-12-10 CLI의 `validate`에서 6개 리소스가 성공했다. `model`은 예제의 명시 값이며 실제 계정/runtime에서 접근 가능한 모델로 지원 프로필을 구성해야 한다. Python 3가 검사 환경에 필요하다. 독립된 예제 디렉터리에서 `mode: auto`, `base_commit: none`으로 복사 모드를 의도한다.

배포 bundle의 `plugness`를 사용한다.

```powershell
plugness --root <이-디렉터리의-절대경로> --json validate
```

아래는 admission 구현이 완성된 뒤 사용할 실행 진입점이다. **현재 성공하는 명령으로 제시하는 것이 아니다.**

```powershell
plugness --root <이-디렉터리의-절대경로> --json run implementer --brief task.yaml --host codex --timeout 120s
```

단일 구현자(implementer) 흐름의 실제 관리 실행 기록은 [codex-native-managed-run.md](../../docs/development/case-studies/codex-native-managed-run.md)에 있습니다. 실행 전 호스트 manifest·admission 조건은 [Codex 시작 차단 원인과 해결안](../../docs/development/case-studies/codex-startup-resolution.md)을 참고하며, `tools: []`로 바꾸거나 실제 inventory 검사를 생략해 제한을 우회하지 않습니다.

`src/totals.py`는 배송비를 수량만큼 더하는 의도적인 결함을 가진다. 회귀의 `test_three`는 수정 전 실패해야 한다. 테스트를 변경해 성공시키거나 예제 소스를 미리 고치면 하네스 검증 입력이 달라진다. 실제 운영에서는 테스트 무결성과 검사 실행 환경도 고정한다.

`Read/apply_patch`는 저작용 도구 이름, `allowed_paths`는 최종 diff 검사다. Codex의 실제 이름 매핑·내장 도구 집행 수준·OS 쓰기 경계를 확인하기 전에는 강제가 완성됐다고 해석하지 않는다.
