# 운영 및 인수인계 가이드

> 언어: [English](../en/operations.md) | **한국어** ([통합 운영 가이드](../ko/operations.md)) | [简体中文](../zh-CN/operations.md)

`plugness` 실행 파일, 두 프런트엔드 바이너리, `frontends.lock`, 호스트 manifest는 항상 같은 번들에서 사용합니다. 설정을 변경하기 전에 `plugness doctor --json`으로 빌드·도구·호스트 상태를 확인하고 `plugness plan --host codex` 또는 `plugness plan --host claude` 결과를 저장해 두세요.

- 전체 명령과 리소스 필드: [CLI·스키마 레퍼런스](../reference/cli-and-schema.md)
- 네트워크·Knowledge·Watch 운영: [런타임 운영 가이드](runtime-operations.md)
- 온톨로지 추론·감사 질의: [Ontology 추론·감사 가이드](../ko/ontology-advanced.md)

## 작성 수준 0–3

- **수준 0**: `plugness init --preset starter`로 시작합니다.
- **수준 1**: 목적에 맞는 프리셋(`readonly`, `reviewer`, `code-worker`, `net-closed`, `shield-basic`, `multi-agent`)을 선택합니다.
- **수준 2**: `Blueprint`, `Policy`, `Check`, `Brief`를 직접 작성하고 `plugness validate`로 검증합니다.
- **수준 3**: YAML `rules:` 축약 문법이나 온톨로지 클래스 규칙·불변식·감사 질의를 활용합니다.

단계별 예제는 [YAML 사용자 가이드](../ko/yaml.md)와 [Ontology 사용자 가이드](../ko/ontology.md)에 있습니다. 작성 수준 0–3은 보안 강제 수준 `L0`–`L3`과 별개입니다.

## 계획과 실측 판독

- `plan` 출력의 **Required**는 설정에 선언한 최소 강제 수준이고, **Achievable**은 선택한 호스트 계약에서 달성 가능한 수준입니다. 기제 이름과 probe 상태도 함께 확인하세요.
- 선언만으로 측정 통과가 인정되지 않습니다. `plugness doctor --probe --host HOST --require L2`로 실제 차단 동작을 확인하고, `measured` 기록을 현재 바이너리·manifest·설정 지문과 함께 보관합니다.
- 결과가 `failed` 또는 `unknown`이라면 요구 수준을 낮춰 우회하지 말고 실패한 통제의 보완 절차를 수행하세요. 항목별 G0 근거와 조건은 [gate register](../../tracking/M5-GATE-REGISTER.md)에서 확인할 수 있습니다.
- 계획과 실측을 모두 통과한 구성을 `plugness apply`로 적용하고 `plugness drift`로 관리 파일의 변경을 감시합니다. 호스트 버전, 실행 파일, manifest, 설정 중 하나라도 바뀌면 과거 실측 기록은 더 이상 유효하지 않습니다.
- `on_unavailable: reject_assignment`로 인한 거절은 정상적인 fail-closed 동작이며 실행 성공이 아닙니다.

## 장애 조사와 복구

문제 발생 시 다음 순서로 원인을 좁혀 나갑니다.

1. `plugness ledger show TASK`로 작업 상태와 대기 사유를 확인합니다.
2. `plugness trail query --domain DOMAIN --task TASK`로 판정 순서를 조회합니다.
3. `plugness trail verify --domain DOMAIN`으로 해시 체인 무결성을 검증합니다.
4. `plugness explain --rule RULE --session SESSION`과 `plugness explain PLG-nnnn`으로 상세 원인을 분석합니다.

복구 시에는 아래 원칙을 지킵니다.

- Trail 검증이 실패하면 마지막으로 신뢰할 수 있는 외부 head와 대조하고, 복구 전에 원본 증거를 보존합니다. 손상된 로그를 임의로 고쳐 검증을 통과시키지 마세요.
- 세션의 스냅샷, Run Fingerprint, 호스트 정보, Brief 지문을 함께 보관하면 당시 실행 구성을 정확히 재구성할 수 있습니다.
- 예산 대기는 승인된 예산 변경 후 재개합니다. Approval 요청은 ID와 사유를 확인한 뒤 `plugness approve` 또는 `plugness deny`로 처리합니다.
- 실행 여부가 불명확한 Connector 쓰기는 기존 idempotency key와 status query로 결과를 확정하며, 새 키로 재전송하지 않습니다.
- Check 실패는 `unchecked_items`와 함께 반환되며 재시도 한도 안에서 수정을 요청합니다. Check 통과와 최종 수락은 별개이며, 자동 수락은 Check 설정에 따릅니다.
- 강제 종료 뒤 남은 Knowledge pin은 보수적으로 유지됩니다. 사용 중인 스냅샷, Workcell, SQLite DB, lock 파일을 임의로 삭제하지 말고 프로세스 종료와 소유권을 먼저 확인한 뒤 정리 정책을 적용하세요.

## 재현 가능한 fake-host 시연

```powershell
pwsh -File tools/product-tests/test-m7-demo.ps1 -Bundle BUNDLE
```

이 스크립트는 실제 YAML·온톨로지 프런트엔드가 생성한 스냅샷을 동일한 synthetic fake-host 생명주기에 넣어 스냅샷 일치, Brief 주입 및 compaction 후 재주입, `findings`/`evidence`/`unchecked_items` 출력 검사, 수락 완료, 원문 보존, Trail 검증을 확인합니다. 이 결과는 합성 테스트 관측이며 실제 호스트 격리나 모델의 문서 이해도를 대체하지 않습니다.

## 릴리스 판단

실제 호스트 G0 실측, 유료 모델 평가(`eval/`), 고정·최신 배포 조합, 장시간 fuzz, 성능 게이트는 각각 별도의 실행 근거가 필요합니다. 로컬 검사 통과와 릴리스 게이트 판정은 구분해 [M7 acceptance ledger](../../tracking/M7-ACCEPTANCE.md)에 기록하며, 미실행 항목은 0 실패로 간주하지 않고 `not_run`으로 유지합니다.
