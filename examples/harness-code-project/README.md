# 단일 Codex 개발 하네스 구성 예제

이 디렉터리를 프로젝트 루트로 사용합니다. 구성 순서는 [HC01 구성 가이드](../../docs/development/case-studies/hc01-code-harness.md)를 함께 참고하세요.

```text
plugness.yaml                  Domain, Workcell, Class
.plugness/blueprints/          Agent 정의와 Tool Port·경계·검사 참조
.plugness/briefs/              작업 입력 템플릿
.plugness/policies/            행동 정책
.plugness/shields/             입력·출력 검사
.plugness/checks/              완료 조건과 검사 명령
task.yaml                      실행별 Boot Brief 값
src/                           하네스가 수정할 시험용 코드
tests/                         고정 회귀 검사
```

## 사전 준비

- Python 3 (회귀 테스트 실행에 필요)
- 배포 패키지 또는 번들의 `plugness` 실행 파일
- 실제 호스트 실행 시 `plugness.yaml`의 `model` 값을 계정에서 사용 가능한 모델로 지정해야 합니다.

이 예제는 독립된 디렉터리에서 복사 모드(`workcell.mode: auto`, `base_commit: none`)로 동작하도록 구성되어 있습니다.

## 검증 및 실행

```sh
# 설정 검증
plugness --root <이-디렉터리의-절대경로> --json validate

# Codex로 단일 구현자 실행
plugness --root <이-디렉터리의-절대경로> --json run implementer --brief task.yaml --host codex --timeout 120s
```

단일 구현자(`implementer`) 흐름의 실제 실행 기록은 [codex-native-managed-run.md](../../docs/development/case-studies/codex-native-managed-run.md)에 있습니다. 실행 전 호스트 manifest와 admission 조건은 [Codex 시작 차단 원인과 해결안](../../docs/development/case-studies/codex-startup-resolution.md)을 참고하세요. `tools: []`로 바꾸거나 실제 inventory 검사를 생략해 제한을 우회하지 마세요.

## 의도된 결함과 검증 주의 사항

- `src/totals.py`에는 배송비를 수량만큼 중복 합산하는 의도적인 버그가 들어 있습니다.
- 회귀 테스트 `test_three`는 수정 전에는 반드시 실패해야 합니다. 테스트 기대값을 바꾸거나 예제 소스를 미리 고치면 하네스 검증 입력이 달라집니다.
- `Read`와 `apply_patch`는 저작용 도구 이름이며 `allowed_paths`는 최종 diff를 검사합니다. Codex의 실제 도구 매핑과 OS 쓰기 경계는 `plugness doctor --probe --host codex`로 직접 확인하세요.
