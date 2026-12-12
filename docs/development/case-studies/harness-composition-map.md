# 하네스 구성 사례와 전체 기능 대응

35개 구성 요소는 35개의 YAML kind가 아니다. 설정 필드·Core 서비스·SDK adapter·프로젝트 확장·Backend가 함께 구현한다. 아래는 **어디에 구성하고 언제 쓰는지**를 연결한 표다. 현재 전체 Codex 기동 완료를 뜻하지 않는다.

| 기능 | 구성 위치·실행 책임 | 사용하는 구성 사례 |
|---|---|---|
| F01 Agent Domain | Project.domains/default_domain + 모든 실행 identity | HC01, HC03, HC04 |
| F02 Workcell | Project.workcell + Brief.base_commit + Runner 생성/정리 | HC01, HC03 |
| F03 Tool Port | Blueprint.tools + managed Codex 설정 + 실제 inventory 대조 | HC01, HC03 |
| F04 Agent Handle | Blueprint.handle + Ledger CAS 매핑 | HC01, HC03, HC04 |
| F05 Dispatch Table | Blueprint.delegate + 실제 위임 함수 | HC03 |
| F06 Web Gate | Blueprint.web/fence.net + Codex P2 | HC02 |
| F07 Egress Proxy | Egress 리소스 + 실제 Proxy/네트워크 격리 | HC02 |
| F08 Private Connector | Connector 리소스 + 프로젝트 Connector 코드 | HC02 |
| F09 Agent Link | Blueprint.links + 직접 호출/응답 adapter (공백 있음) | HC03 |
| F10 Agent Hub | Operations.hub + queue/receiver | HC03 |
| F11 Tool Fence | Blueprint.fence + 실제 sandbox 측정 | HC01, HC02 |
| F12 Action Policy | Policy 리소스 + Blueprint.policy + SDK/Connector 경계 | HC01, HC02 |
| F13 Input Shield | Shield.input + 사용자/외부 결과 입력 경계 | HC01, HC02 |
| F14 Output Shield | Shield.output + Delivery 전 검사 | HC01, HC02 |
| F15 Credential Broker | Blueprint.secrets + Broker Backend + 환경 allowlist | HC02 |
| F16 Agent Blueprint | Blueprint 파일 + snapshot/hash | HC01, HC02, HC03, HC04 |
| F17 Boot Brief | Brief 템플릿 + 실행별 values | HC01, HC03, HC04 |
| F18 Agent Class | Project.classes + Blueprint.class | HC01, HC03, HC04 |
| F19 Agent Instance | native launcher/Runner + 실제 Codex thread | HC01, HC03, HC04 |
| F20 Intent Router | Operations 라우팅 + 요청 선택 | HC03 |
| F21 Work Dispatcher | Operations.dispatch + Ledger claim/lease | HC03 |
| F22 Result Cache | Cache 리소스 + Blueprint.cache | HC02, HC03 |
| F23 Agent Scaler | Operations.scale + 실제 worker 관리 | HC03 |
| F24 Output Check | Check 리소스 + Blueprint.check | HC01, HC04 |
| F25 Working Context | Context 조립/압축 후 재주입 | HC02, HC03, HC04 |
| F26 Session Volume | 세션 ID/checkpoint 저장·resume | HC03, HC04 |
| F27 Shared Workspace | Blueprint.shared + 파일 권한/append-only | HC03, HC04 |
| F28 Artifact Store | Artifact Backend + Delivery 소유 업로드 | HC01, HC02, HC03, HC04 |
| F29 Task Ledger | Ledger Backend + Core 상태 전이 | HC01, HC03, HC04 |
| F30 Knowledge Index | Knowledge 리소스 + Blueprint.knowledge | HC02, HC04 |
| F31 Agent Watch | Watch 리소스 + usage/상태 수집 | HC04 |
| F32 Action Trail | Trail Backend + 모든 경계 기록·verify | HC01, HC02, HC03, HC04 |
| F33 Agent Control | 인증된 Control + Live 저장·소비 경계 | HC03, HC04 |
| F34 Human Attach | 승인 큐 + Project.approvals.timeout | HC03, HC04 |
| F35 Budget Guard | Budget 리소스 + Blueprint.budget + turn/claim gate | HC03, HC04 |

## 95개 세부 요소의 구성 위치

분류표의 검색·기억·평가·입출력 확장은 프로젝트 Backend/확장 코드의 역할도 포함한다. 사례에서 해당 책임을 설명한 것과 구현·실행한 것은 구분한다.

| ID | 세부 요소 | 구성 사례 | 관측 조건 |
|---|---|---|---|
| H001 Instruction Sources | HC01, HC04 | system, developer, user 지시는 권한이 서로 다르다. 출처를 잃으면 지시의 권한을 판단할 수 없다. |
| H002 Instruction Resolver | HC01, HC04 | 우선순위는 출처와 범위로 미리 고정한다. 같은 순위의 충돌은 오류로 드러낸다. |
| H003 Prompt Template | HC01, HC04 | 같은 골격은 같은 지시 구조를 만든다. 바뀌는 부분만 변수로 둔다. |
| H004 Role / Task Definition | HC01, HC04 | 범위가 없으면 Agent는 맡지 않은 작업을 한다. Main Agent 절의 역할 정의가 이 항목에 대응한다. |
| H005 Dynamic Instruction Injection | HC01, HC04 | 추가한 지시는 출처와 시점을 기록한다. Steering 지시가 이 항목의 예다. |
| H006 Context Assembly | HC02, HC03 | 조립 순서와 구분자를 고정한다. 데이터를 지시로 착각하지 않도록 경계를 표시한다. Input Shield가 이 경계를 감싼다. |
| H007 Context Selection | HC02, HC03 | 관련 없는 자료는 판단을 흐린다. 선택 기준을 명시한다. |
| H008 Context Packing | HC02, HC03 | 중요한 정보가 중간에 묻히면 모델이 놓친다. 배치 순서는 중요도를 따른다. |
| H009 Window Management | HC02, HC03 | 한도를 넘으면 오래된 정보부터 밀려난다. 빠진 정보를 기록한다. |
| H010 Compression / Summarization | HC02, HC03 | 압축은 확률적이어서 손실이 생긴다. 잃으면 안 되는 정보는 압축 대상에서 뺀다. |
| H011 Context Provenance | HC02, HC03 | 출처가 있어야 오래되었거나 신뢰할 수 없는 정보를 걸러낸다. 출처가 없는 내용은 근거로 쓰지 않는다. |
| H012 Working / Session Memory | HC03, HC04 | 세션이 끝나면 사라지는 것이 원칙이다. Session Volume이 이 기능을 맡는다. |
| H013 Long-term Memory | HC03, HC04 | 검증된 정보만 저장한다. 잘못된 장기 기억은 반복해서 피해를 준다. |
| H014 User / Entity Memory | HC03, HC04 | 개인정보가 섞이기 쉽다. 접근 권한과 삭제 절차를 함께 정한다. |
| H015 Memory Read | HC03, HC04 | 관련 없는 기억은 Context를 낭비한다. 조회 조건을 명시한다. |
| H016 Memory Write | HC03, HC04 | 모든 정보를 저장하면 잡음이 쌓인다. 쓰기 전에 검증하고 출처를 남긴다. |
| H017 Memory Update / Consolidation | HC03, HC04 | 병합하면 모순이 생길 가능성이 있다. 원본을 보존해서 정리를 되돌린다. |
| H018 Memory Retention / Forgetting | HC03, HC04 | 오래된 기억은 현재와 어긋난다. 사용자 요청에 따라 삭제한다. |
| H019 Query Generation | HC02 | 모호한 질의는 검색 결과를 흩어 놓는다. 생성된 질의를 기록한다. |
| H020 Query Expansion / Rewrite | HC02 | 확장은 재현율을 높이고 정밀도를 낮춘다. 확장 규칙을 고정한다. |
| H021 Search / Vector Retrieval | HC02 | 인덱스 버전을 세션에 고정한다. 결과가 바뀌지 않게 한다. |
| H022 Hybrid Retrieval | HC02 | 한 방식이 놓친 자료를 다른 방식이 찾는다. 결합 가중치는 Blueprint에 고정한다. |
| H023 Reranking | HC02 | 재정렬 기준과 임계값을 명시한다. |
| H024 Document / Chunk Selection | HC02 | 조각을 잘못 자르면 문맥이 깨진다. 조각마다 원문 위치를 남긴다. |
| H025 Retrieval Result Normalization | HC02 | 정규화하면서 출처를 지우면 안 된다. 출처가 없으면 Citation Check를 수행할 수 없다. |
| H026 Model Client / Adapter | HC01, HC04 | 모델을 바꿔도 상위 계층은 같은 방식으로 호출한다. 'SDK 비교와 참조 구조' 절이 어댑터별 차이를 설명한다. |
| H027 Request Builder | HC01, HC04 | 같은 입력은 같은 요청 구조를 만든다. |
| H028 Inference Configuration | HC01, HC04 | 설정이 다르면 같은 모델도 결과가 다르다. 설정을 Run Fingerprint에 남긴다. |
| H029 Structured Output Binding | HC01, HC04 | 응답 형식이 계약이 되면 후속 단계가 파싱 오류 없이 동작한다. Output Check의 형식 검사와 짝을 이룬다. |
| H030 Streaming Handler | HC01, HC04 | 스트림이 끊기면 부분 결과가 남는다. 부분 결과를 완료된 결과로 취급하지 않는다. |
| H031 Cancellation / Interruption | HC01, HC04 | 중단 뒤에도 결과가 도착할 가능성이 있다. 중단 뒤의 결과는 검토 대상으로 분리한다('작업 위임과 실행 관리' 절). |
| H032 Tool Registry | HC01, HC02 | 목록에 없는 도구는 호출하지 않는다. 세션 시작 시 목록을 고정한다. |
| H033 Tool Schema | HC01, HC02 | 모호한 스키마는 모델이 인자를 잘못 채우게 한다. 호출 전에 스키마를 검증한다. |
| H034 Tool Adapter | HC01, HC02 | 어댑터마다 오류 방식이 다르다. 표준 형태로 통일한다. |
| H035 Tool Executor | HC01, HC02 | 실행 전에 Action Policy 판정을 거친다. 판정 없이 실행하면 권한 통제가 무력해진다. |
| H036 Sandbox / Execution Environment | HC01, HC02 | 격리 수준은 집행 수준(D11)으로 측정한다. 격리가 없으면 피해가 호스트 전체로 번진다. |
| H037 Result Normalization | HC01, HC02 | 정규화 과정에서 원본을 버리면 검증 근거가 사라진다. 원본과 정규화본을 함께 보존한다. |
| H038 Tool Error Mapping | HC01, HC02 | 오류 종류마다 재시도, 대안, 중단을 다르게 정한다. 같은 오류를 다르게 번역하면 복구가 어긋난다. |
| H039 Planner | HC03, HC04 | 계획은 실행 전에 기록한다. 계획이 바뀌면 변경 이력을 남긴다. Main Agent 절의 작업 분해가 여기에 대응한다. |
| H040 Model Router | HC03, HC04 | 선택 기준을 고정한다. 그래야 비용과 품질을 예측한다. |
| H041 Tool Router / Dispatcher | HC03, HC04 | 도구 선택을 모델에만 맡기지 않는다. Dispatch Table로 허용 범위를 제한한다. |
| H042 Agent Loop | HC03, HC04 | 반복 횟수와 무진전 조건을 정한다. 무한 루프를 막는다(Output Check). |
| H043 State Machine | HC03, HC04 | 정의되지 않은 전이는 거부한다. 프로젝트는 상태 기계를 바꾸지 않는다(D4). |
| H044 Workflow / DAG Executor | HC03, HC04 | 의존 관계를 어기면 준비되지 않은 입력으로 작업이 실행된다. '작업 위임과 실행 관리' 절의 실행 순서를 따른다. |
| H045 Parallelism / Scheduling | HC03, HC04 | 병렬화는 조정 비용을 늘린다. 독립성이 낮은 작업은 병렬로 실행하지 않는다. |
| H046 Human-in-the-loop | HC03, HC04 | 승인 시간이 지나면 거부로 처리한다(Human Attach). |
| H047 Retry | HC03, HC04 | 재시도 횟수와 간격에 상한을 둔다. 재시도 전에 상태를 확인한다. |
| H048 Fallback | HC03, HC04 | 대체 경로는 원래 권한 범위를 넘지 않는다. 권한이 넓어지면 승인을 받는다. |
| H049 Recovery / Resume | HC03, HC04 | 재개는 Task Ledger와 Session Volume의 기록에서 출발한다. 기록과 실제 상태가 다르면 먼저 대조한다('결과 검증과 실패 복구' 절). |
| H050 Policy Engine | HC01, HC02 | 같은 입력과 같은 규칙은 같은 판정을 낸다(D1). |
| H051 Input Guardrail | HC01, HC02 | 모든 입력을 검사한다(규칙 1). |
| H052 Instruction / Prompt Guardrail | HC01, HC02 | 데이터 안의 명령형 문장을 지시로 취급하지 않는다. 출처 태그로 데이터와 지시를 구분한다. |
| H053 Tool / Action Guardrail | HC01, HC02 | 도구 호출 전에 Action Policy 판정을 거친다. 판정 기록을 Action Trail에 남긴다. |
| H054 Data Guardrail | HC01, HC02 | 비밀값은 Agent의 Context에 넣지 않는다(Credential Broker). |
| H055 Output Guardrail | HC01, HC02 | 전달 직전에 검사한다. 검사 뒤에 내용을 바꾸면 다시 검사한다. |
| H056 Schema Validator | HC01, HC02, HC04 | 형식 검사는 내용 검사의 전제다. 형식이 맞아도 내용이 맞다는 보장은 없다. |
| H057 Constraint / Invariant Check | HC01, HC02, HC04 | 불변 조건을 명시적으로 나열한다. 암묵적 조건은 검사하지 않는다. |
| H058 Tool Result Validator | HC01, HC02, HC04 | 성공을 반환해도 값이 비정상일 가능성이 있다. 값의 범위와 형식을 검사한다. |
| H059 Grounding Check | HC01, HC02, HC04 | 근거가 없는 주장은 환각일 가능성이 높다. 주장마다 근거 위치를 연결한다. |
| H060 Citation Check | HC01, HC02, HC04 | 원문과 대조해야 인용의 정확성을 확인한다. |
| H061 Output Verifier | HC01, HC02, HC04 | 요청 조건을 체크리스트로 나눈다. 전체 인상으로 판단하지 않는다. |
| H062 Consistency Check | HC01, HC02, HC04 | 부분 결과를 통합할 때 특히 중요하다('결과 검증과 실패 복구' 절). |
| H063 Evaluator / Critic | HC01, HC02, HC04 | 평가자는 생성자와 다른 기준을 쓴다. 같은 기준으로 자기 결과를 평가하면 검증이 되지 않는다. |
| H064 Authentication | HC01, HC02, HC03 | 확인되지 않은 주체는 거부한다(D2). |
| H065 Authorization | HC01, HC02, HC03 | 누구인지 아는 것과 할 수 있는지 아는 것은 다르다. |
| H066 Permission Scoping | HC01, HC02, HC03 | 필요 이상의 권한은 사고 범위를 넓힌다. 위임 계약의 허용 범위가 이 원칙을 구체화한다. |
| H067 Credential / Secret Management | HC01, HC02, HC03 | 비밀값을 로그와 Context에 남기지 않는다. 회전 절차를 미리 정한다. |
| H068 Tenant / Data Isolation | HC01, HC02, HC03 | 공유 캐시와 공유 메모리가 격리를 깨는 경로가 되기 쉽다. Domain 경계를 모든 저장소에 적용한다. |
| H069 Delegation / Approval | HC01, HC02, HC03 | 위임은 원래 권한을 넘지 않는다. 범위가 넓어지면 승인을 받는다. |
| H070 Token Budget | HC03, HC04 | 예산을 넘으면 다음 turn을 시작하지 않는다. |
| H071 Cost Budget | HC03, HC04 | 단가표 버전을 기록해서 비용을 재현한다. Budget Guard가 이 항목을 집행한다. |
| H072 Timeout / Deadline | HC03, HC04 | 시간 초과는 실패로 처리한다. 상한 뒤의 결과는 자동으로 통합하지 않는다('작업 위임과 실행 관리' 절). |
| H073 Rate Limit | HC03, HC04 | 외부 서비스의 제한을 지킨다. 제한에 걸리면 간격을 두고 기다린다. |
| H074 Concurrency Limit | HC03, HC04 | Agent Scaler의 목표 수 계산이 이 값을 따른다. 세션 중에는 축소만 허용한다(P3). |
| H075 Quota | HC03, HC04 | 한도가 언제 바닥나는지 미리 파악해서 계획을 조정한다. |
| H076 Backpressure / Load Control | HC03, HC04 | 밀린 요청을 무한히 쌓지 않는다. 대기열 상한을 둔다. |
| H077 Logging | HC04 | 로그에 민감정보를 남기지 않는다. |
| H078 Tracing | HC04 | 여러 Agent를 거치는 요청은 추적 식별자로 묶는다. |
| H079 Metrics | HC04 | 지표 이름과 단위를 버전에 고정한다. 바뀌면 시계열 비교가 깨진다. |
| H080 Audit Log | HC04 | 해시 체인으로 변조를 감지한다(Action Trail). 추가만 허용한다(D6). |
| H081 Error Reporting | HC04 | 오류 보고에 재현 입력과 버전을 함께 담는다. |
| H082 Replay / Debugging | HC04 | 재생에는 입력, 설정 스냅샷, 변경 버전이 모두 필요하다. Run Fingerprint가 이 재현성의 기초다. |
| H083 Input Adapter | HC02, HC04 | 변환 뒤에도 원래 채널 정보를 남긴다. |
| H084 Input Normalization | HC02, HC04 | 정규화 전후를 구분해서 기록한다. |
| H085 Session / Channel Adapter | HC02, HC04 | 세션 식별자가 섞이면 다른 사용자의 대화가 합쳐진다. Domain과 세션 ID로 격리한다. |
| H086 Output Formatter | HC02, HC04 | 형식을 바꾸면서 내용을 바꾸지 않는다. 변환 전후를 같은 Validation으로 검사한다. |
| H087 Artifact Renderer | HC02, HC04 | 렌더링 결과가 원본 데이터와 같은지 확인한다. 출처를 함께 표시한다. |
| H088 Output Streaming | HC02, HC04 | 중간 출력은 아직 검증되지 않았다. 최종 Output Guardrail 전까지 확정 결과로 표시하지 않는다. |
| H089 Response Delivery | HC02, HC04 | 전달 전에 Agent Handle과 Domain을 대조한다. 전달 전에 Output Shield 검사를 필수로 수행한다. |
| H090 Runtime Configuration | HC04 | 같은 코드도 설정이 다르면 결과가 다르다. 설정 병합 순서를 고정한다(D8). |
| H091 Feature Flags | HC04 | 플래그로 보안 경계를 완화하지 않는다. 완화는 다음 세션부터 적용한다('실행 중 구성 변경 모델' 절). |
| H092 Component Configuration | HC04 | 설정은 Blueprint에 정의한다. Live Config에서는 허용 범위만 바꾼다. |
| H093 Versioning | HC04 | 버전을 Run Fingerprint에 기록해 실행과 연결한다. |
| H094 Experiment / A-B Assignment | HC04 | 실험 기록을 남긴다. 실험 구성은 보안 경계를 낮추지 않는다. |
| H095 Rollout / Rollback | HC04 | 되돌릴 수 있는 단위로 배포한다. 되돌린 뒤에도 이전 실행의 기록을 보존한다. |
