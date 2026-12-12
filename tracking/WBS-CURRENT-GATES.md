# 현재 gate·검토 상태

이 파일은 과거 M5/M7 register의 후속 상태를 연결한다. 2026-12-03 구현 전용 단계이며 어떤 미실행 gate도 통과로 바꾸지 않는다. 구현 진행 허용과 원 WBS의 최종 수락은 별개다.

| Gate | 현재 구현/준비 | 다음 판정 / 역할 |
|---|---|---|
| G0-01~03 | Claude hooks·daemon·payload·headless 경로 후속 구현 | 정확한 vendor version의 timeout/context/usage/격리, HST |
| G0-04 | delegated authority·inventory admission·session factory | 실제 vendor delegation과 금지 도구 관측, HST/SEC |
| G0-05~06 | Codex native transport·approval·resume·recovery 및 launcher 연결 | 실제 approval/inventory/옵션 격리, HST/SEC |
| G0-07 | Windows process containment 및 AppContainer Check backend 후속 구현 | filesystem/network 경계 및 실제 L2/L3 측정, SEC |
| G0-08 | version-bound doctor zero-model probe·compiled observer 계약 | 각 component의 실제 측정. sandbox 하나를 approval/inventory로 승격하지 않음, HST |
| G0-09 | apply-files hook/MCP 설정 경로 | optional vendor plugin 설치 실험. apply fallback과 분리, HST |
| G0-10 | 실제 Node/Python/CLI/daemon Reader 및 연산 연결 | 현재 source의 전체 vector/양 OS, COR/TST |
| G0-11 | fixed-schema gateway·native fixture | 실제 vendor 유효/무효 MCP 호출, HST |
| G0-12 | IPC/원자 교체/path 및 복구 구현 | 원 조건의 반복·다른 사용자·명령 matrix, COR/SEC |
| G0-13 | one-shot/daemon 경로 및 측정 도구 | 실제 host 및 정식 측정 조건, TST/HST |
| G0-14 | YAML parser/positions/fuzz harness | 지정 기간 fuzz, TST |
| G0-15~17 | ontology graph/shapes/canonicalization/query 및 origin 구현 | 최종 source의 parser/span/canonical/query campaign, FRN/TST |
| G0-18 | source-bound bundle·lock 및 package 도구 | WBS 보류 packaging 범위와 정식 수락 조건을 구분해 판정, COR/PM |
| G0-19 | locked source distribution·MSRV 경로 | 새 source의 양 OS clean build 및 독립 repo pinning, COR |

M5 register의 “M6 query work remains” 등 문구는 당시 checkpoint의 상태다. 현재 query 구현을 미구현으로 해석하지 않는다. 실제 실험을 하지 않은 상태는 `unmeasured`; 모든 prescribed plan이 실패했다는 `fail_all_plans`와 다르다. 실패 실험이 없는 gate에 형식적으로 CR 종료를 만들어 넣지 않는다.

## 공식 검토를 기다리는 기록

`rfcs/README.md`의 owner 결정 절차를 유지한다. `M7-COVERAGE-CR-001.md`, M3 parity 계약 질문, 새 default_domain 표현 결정, Reader의 서비스 준비와 pure projection 경계는 구현 판단과 공식 baseline 수락을 구분해서 관리한다. 기존 ADR에 이미 근거가 있는 rule strictness/Shield flag/net-fence 해석은 `WBS-scenario-reconciliation.md`를 따른다. 이 문서는 owner의 kept/reversed 결정을 대행하지 않는다.

1,968개 case inventory 및 필수 추적 연결의 최종 검토는 다음 검증 단계다. 코드에 요구사항 이름이 존재한다는 이유로 모든 절차·기대 결과를 검증했다고 판정하지 않는다.
