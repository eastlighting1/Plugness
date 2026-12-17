# 운영·인수인계·복구 통합 가이드

> 언어 : [English](../en/operations.md) | **한국어** | [简体中文](../zh-CN/operations.md)

`plugness` 실행 파일, 두 프런트엔드 바이너리, `frontends.lock`, 호스트 manifest는 항상 같은 번들에서 사용합니다.

명령은 프로젝트 루트에서 실행하거나 `--root`를 지정하며, 다중 Domain 프로젝트에서는 `--domain`을 함께 넘깁니다. `--json` 옵션을 쓰면 IPC 및 언어 바인딩과 동일한 공통 응답 봉투를 반환합니다.

```mermaid
flowchart LR
  P["계획 (plan --host)"] --> B["실측 (doctor --probe)"]
  B --> A["적용 (apply --yes)"]
  A --> M["감시 (drift, watch)"]
  M --> R["복구 (ledger, trail, resume)"]
```

전체 명령과 리소스 필드는 [CLI·스키마 레퍼런스](../reference/cli-and-schema.md)를 참고하세요.

## 1. 계획·측정·적용

호스트 설정을 바꾸기 전에 현재 상태를 점검하고 적용 계획을 저장해 둡니다. 출력에서 **Required**는 설정에 선언한 최소 강제 수준이고, **Achievable**은 선택한 호스트 계약이 제공할 수 있는 수준입니다.

```sh
plugness doctor --json
plugness plan --host codex
plugness doctor --probe --host codex --require L2
plugness apply --host codex --yes
plugness drift
```

선언만으로는 측정 통과가 인정되지 않으므로 `doctor --probe`로 실제 차단이 동작하는지 확인하세요. `measured` 기록은 현재 바이너리·manifest·설정 지문과 함께 보관합니다.

결과가 `failed` 또는 `unknown`이면 요구 수준을 낮춰 우회하지 말고 실패한 통제의 보완 계획을 수행하세요. `on_unavailable: reject_assignment`로 인한 실패는 정상적인 기본 거부 할당 거절이며 실행 성공이 아닙니다.

## 2. Knowledge 버전 관리

`.plugness/knowledge/*.yaml`에 프로젝트 상대 경로 기준으로 `Knowledge` 리소스를 선언합니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Knowledge
metadata: {name: manuals}
spec:
  sources:
    - id: manuals
      paths: ["docs/**/*.md"]
```

인덱스 빌드와 검색은 아래 명령으로 실행합니다. 특정 버전을 조회할 때는 `--index-version VERSION`을 추가하세요.

```sh
plugness knowledge build manuals
plugness knowledge search "deployment" -k 5
```

실행 중인 세션은 고정된 인덱스 버전을 유지하므로 재빌드가 진행 중인 세션을 덮어쓰지 않습니다. 인덱스가 없거나 빌드에 실패하면 빈 성공 결과를 돌려주지 않고 오류로 실패하며, 검색 결과는 Agent에 전달되기 전에 세션의 Input Shield를 거칩니다.

## 3. 지표와 알람 (Watch)

지표와 알람 상태는 `watch` 명령으로 조회합니다. `--name`은 여러 번 지정할 수 있습니다.

```sh
plugness watch --name plugness.queue.length --window 15m
```

데몬은 요청 워커와 독립적으로 Watch를 실행합니다. OTLP 내보내기는 선택 기능이며 전송에 실패해도 샘플을 버퍼에 보관할 뿐 보안 판정에는 영향을 주지 않습니다.

알람과 내보내기는 `plugness serve`가 실행 중일 때만 동작하며, 시작 시점에 읽은 설정을 사용합니다. 인덱스 빌드나 설정 조회만으로는 Watch 규칙이 활성화되지 않습니다.

## 4. 네트워크, Egress와 Private Connector

외부 웹 접근을 통제하려면 `Blueprint.spec.egress`로 Egress 리소스를 연결하고 `web: on`을 켭니다. 세션 시작 시 loopback 프록시를 생성하고 프록시 자격 증명은 호스트 실행 환경에만 전달합니다.

HTTP 프록시만으로는 OS 수준 격리를 증명할 수 없으므로 직접 우회를 막으려면 실측된 호스트 샌드박스 수준이 필요합니다.

내부 연동용 Connector 도구는 `Connector` 리소스에 선언하고 `Blueprint.spec.tools`에 `<connector>.<tool>` 이름으로 정확히 부여합니다. 별도의 `Blueprint.spec.connectors` 필드는 없습니다.

게이트웨이는 고정 스키마 검증, Policy·Live Config 적용, 고정 템플릿 실행, Input Shield 필터링을 수행하므로 고정 엔드포인트나 쿼리 템플릿을 자유 URL이나 자유 SQL 입력으로 바꾸지 마세요.

쓰기 호출은 idempotency key를 사용하며, 명시하지 않으면 Domain·task·tool·입력 digest·호출 순번으로 결정론적 생성됩니다. 실행 결과가 불명확하면 조정 상태에 들어가므로, 새 키로 재전송하지 말고 선언된 status query로 결과를 확정하세요.

## 5. 비밀값과 결과 전달

`Blueprint.spec.secrets`는 커넥터 이름을 `secret://name` 참조에 연결합니다. Credential Broker가 호출 시점에만 비밀값을 해석하며 반환·감사 데이터에서는 마스킹합니다.

파일 기반 비밀 저장소는 Workcell과 공유 저장소 바깥의 비공개 경로에 두어야 하며, 값이 누락되면 다른 소스로 폴백하지 않고 즉시 거부합니다.

Output Shield는 산출물 전달 전에 실행됩니다. 스캐너 오류, 비밀·개인정보 검출, 비허용 경로 수정이 있으면 스키마가 유효하더라도 전달을 차단합니다.

## 6. 장애 조사와 복구

문제가 발생하면 아래 순서로 원인을 좁힙니다.

```sh
# 1. 작업 상태와 대기 사유 확인
plugness ledger show TASK

# 2. 판정 순서 조회
plugness trail query --domain DOMAIN --task TASK

# 3. 해시 체인 무결성 검증
plugness trail verify --domain DOMAIN

# 4. 규칙·오류 원인 분석
plugness explain --rule RULE --session SESSION
plugness explain PLG-nnnn
```

복구 시에는 **손상된 Action Trail을 수정해 검증을 통과시키지 마세요.** 마지막 신뢰 가능한 외부 head와 비교하고 복구 전에 원본 증거를 보존합니다. 세션의 스냅샷, Run Fingerprint, 호스트, Brief 지문을 함께 보관하면 당시 실행 구성을 정확히 재구성할 수 있습니다.

중단된 세션은 아래 명령으로 재개하거나 승인 대기 요청을 처리합니다.

```sh
plugness run --resume SESSION
plugness approve <request-id>
plugness deny <request-id>
```

- **대기 상태 처리** : `waiting`은 실패가 아니며 `approval`, `input`, `budget_exhausted`, `paused` 사유를 해결하면 재개됩니다. 예산 대기는 승인된 예산 변경 후에 재개합니다.
- **강제 종료 뒤 정리** : 남은 Knowledge pin은 보수적으로 유지됩니다. 사용 중인 스냅샷, Workcell, SQLite DB, lock 파일을 임의로 삭제하지 말고 프로세스 종료와 소유권을 먼저 확인하세요.
- **어댑터 격리 점검** : `plugness backend test index|metrics|secret|scanner`로 기본 어댑터를 임시 저장소에서 점검할 수 있습니다. 프로덕션 번들에서는 fault injection이 비활성화되며 `doctor --json`으로 확인할 수 있습니다.

## 7. 운영 배포 전 점검

프로덕션에 반영하기 전에는 `plugness freeze`로 불변 Golden Image를 만들고, 대상 호스트에서 `plugness doctor --probe`로 필수 강제 수준이 실제로 측정되는지 확인합니다. 소스 빌드와 릴리스 게이트 검증 절차는 [릴리스 및 검증 절차](release.md)에서 다룹니다.

## 다음 단계

- 전체 오류 코드 대역과 원인 조사 흐름 : [오류 코드 안내 (`PLG-nnnn`)](errors.md)
- 빌드·검증·릴리스 패키징 절차 : [릴리스 및 검증 절차](release.md)
- 전체 CLI 옵션과 스키마 조회 : [CLI·스키마 레퍼런스](../reference/cli-and-schema.md)
