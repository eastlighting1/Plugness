# Plugness로 프로젝트 하네스를 구성하기

이 Case Study의 주인공은 업무를 맡기는 최종 사용자가 아니라 **프로젝트에 하네스를 붙이는 개발자**다. Domain·Workcell·Tool Port를 출발점으로 단일 Agent, 데이터 접근, 다중 Agent, 운영 통제를 어떻게 조합하는지 보여준다.

| 사례 | 만들 하네스 | 추가하는 구성 |
|---|---|---|
| [HC01 프로젝트 개발 하네스](hc01-code-harness.md) | 격리된 공간에서 코드 수정 후 검사·납품 | Domain → Workcell → Blueprint/Class/Tool Port → Brief → Fence/Policy/Shield → Check/Artifact/Ledger/Trail |
| [HC02 사내 데이터 조사 하네스](hc02-data-harness.md) | 제한된 내부 API·문서 접근 | Connector → Broker → Egress/Web → Knowledge/Cache → Context |
| [HC03 개발팀 하네스](hc03-team-harness.md) | Main·구현자·검토자의 협업과 복구 | Handle/Dispatch/Link/Hub → Router/Dispatcher/Scaler → Shared Workspace/Volume |
| [HC04 운영 가능한 하네스](hc04-operated-harness.md) | 실행 중 통제·승인·예산·인수 | Live/Control → Human Attach/Budget/Watch → 재개·Delivery·감사 |

## 직접 볼 수 있는 프로젝트

[harness-code-project](../../../examples/harness-code-project/README.md)는 HC01의 실제 파일 예제다. Project, Blueprint, Brief, Policy, Shield, Check와 시험용 소스·테스트를 포함한다. 현재 CLI 설정 검증은 통과했다. 의도적으로 결함이 있는 소스는 모델이 고칠 입력이다.

설정 순서와 실행 순서는 다르다. 먼저 Domain/Workcell 규칙과 Agent·도구·검사 계약을 **선언**한다. 요청이 들어오면 Runner가 task에 결합된 Workcell과 실제 Agent Instance를 **생성**한다. 실제 Tool Port와 집행 수준의 검증은 첫 모델 입력 전에 끝나야 한다.

## 전체 기능과 현재 지원 상태

[구성 대응표](harness-composition-map.md)는 구성 요소 35개와 세부 요소 95개를 네 사례에 연결한다. 각 기능이 YAML 필드인지, Core 서비스인지, SDK adapter인지도 구분한다. 35개 이름을 하나씩 실행하는 절차로 설명하지 않는다.

**2026-12-11 HC01의 실제 Codex 관리 실행이 완료됐다.** Native factory·인증 gateway를 거쳐 모델이 소스를 수정했고, 기존 테스트 3개와 Shield를 통과해 Artifact 납품·Ledger `done`·정리까지 CLI exit 0으로 확인했다. [Native 관리 실행 기록](codex-native-managed-run.md)에 실제 증거와 패치를 보존했다. 초기 [원인·수정 위치·해결 순서](codex-startup-resolution.md)는 조사 이력이다. 이 결과를 HC02–HC04의 확장 구성이나 전체 기능의 실행 성공으로 확대하지 않는다.

기존 [업무 입력 예제](workload-experiments.md)와 [단독 Codex 실험](workload-experiments.md#실제로-되는가)은 보조 자료로 남긴다. 그것들은 하네스 구성을 설명하는 이 네 사례의 대체물이 아니다.
