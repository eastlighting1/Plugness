# Delegation task types

2026-12-11 소스 계약. 이전 배포 바이너리에는 자동 적용되지 않는다.

Agent의 `plugness_delegate` / `task.delegate` 요청은 최상위 `task_type`으로 작업 유형을 전달한다. 문법은 `^[a-z][a-z0-9_-]{0,63}$`다. `task.task_type`은 받지 않는다.

| 유효 Blueprint의 대상별 `delegate[].task_types` | 허용 요청 |
|---|---|
| 비어 있지 않은 목록 | 최상위 타입이 존재하고 목록에 포함되어야 한다 |
| 누락 또는 빈 목록 | 타입이 없는 기존 요청만 허용한다 |

허용 목록 검사는 캐시 조회와 자식 생성보다 먼저 수행한다. 타입은 저장된 작업 계약의 `task_type`, 생성 Brief의 `Task type`, Agent 위임 감사 이벤트에 보존한다. 타입을 포함한 계약이 캐시 키의 입력이 된다. 계약 수정으로 타입을 변경할 수 없다.

인증된 운영자 CLI/Node의 명시적 Blueprint 제출은 Main Agent의 위임 권한과 다르다. 운영자는 타입을 생략할 수 있고 지정했다면 문법 검증 후 계약과 Brief에 보존한다. CLI 옵션은 `--task-type`이다. 이 옵션은 Intent Router를 호출하거나 worker provider를 연결하지 않는다.

작업 유형은 선언된 분류를 대조하는 권한 조건이다. `bugfix`라고 적은 목표가 의미상 버그 수정인지 판별하지는 않는다. 도구·Domain·scope·예산·결과 검사를 함께 적용해야 한다.

회귀 검증: `crates/plugness-core/tests/docs_story_audit.rs`. 실제 MCP 스키마를 통과한 요청을 코어 서비스로 전달하고, 누락·형식 오류·목록 밖 타입의 무효과 거부와 허용 타입의 저장·Brief·감사 기록을 확인한다. 이 테스트의 서비스 호출은 고정 세션 fixture이며 실제 모델의 인증·실행 성공을 의미하지 않는다.
