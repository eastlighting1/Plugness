# 첨부 §9 세부 요소 전수 대응

95개 세부 요소를 사례의 실행 절차에 연결한다. 이름이 연결됐다는 것은 설계 범위가 빠지지 않았다는 뜻이며 실행 통과율이 아니다. 실제 Plugness+Codex 검증은 공통 admission 차단 상태다.

| ID | 절·요소 | 사례 | 관측 기준 |
|---|---|---|---|
| H001 | 9.1 Instruction Sources | CS01, CS03 | system, developer, user 지시는 권한이 서로 다르다. 출처를 잃으면 지시의 권한을 판단할 수 없다. |
| H002 | 9.1 Instruction Resolver | CS01, CS03 | 우선순위는 출처와 범위로 미리 고정한다. 같은 순위의 충돌은 오류로 드러낸다. |
| H003 | 9.1 Prompt Template | CS01, CS03 | 같은 골격은 같은 지시 구조를 만든다. 바뀌는 부분만 변수로 둔다. |
| H004 | 9.1 Role / Task Definition | CS01, CS03 | 범위가 없으면 Agent는 맡지 않은 작업을 한다. Main Agent 절의 역할 정의가 이 항목에 대응한다. |
| H005 | 9.1 Dynamic Instruction Injection | CS01, CS03 | 추가한 지시는 출처와 시점을 기록한다. Steering 지시가 이 항목의 예다. |
| H006 | 9.2 Context Assembly | CS05, CS06 | 조립 순서와 구분자를 고정한다. 데이터를 지시로 착각하지 않도록 경계를 표시한다. Input Shield가 이 경계를 감싼다. |
| H007 | 9.2 Context Selection | CS05, CS06 | 관련 없는 자료는 판단을 흐린다. 선택 기준을 명시한다. |
| H008 | 9.2 Context Packing | CS05, CS06 | 중요한 정보가 중간에 묻히면 모델이 놓친다. 배치 순서는 중요도를 따른다. |
| H009 | 9.2 Window Management | CS05, CS06 | 한도를 넘으면 오래된 정보부터 밀려난다. 빠진 정보를 기록한다. |
| H010 | 9.2 Compression / Summarization | CS05, CS06 | 압축은 확률적이어서 손실이 생긴다. 잃으면 안 되는 정보는 압축 대상에서 뺀다. |
| H011 | 9.2 Context Provenance | CS05, CS06 | 출처가 있어야 오래되었거나 신뢰할 수 없는 정보를 걸러낸다. 출처가 없는 내용은 근거로 쓰지 않는다. |
| H012 | 9.3 Working / Session Memory | CS05 | 세션이 끝나면 사라지는 것이 원칙이다. Session Volume이 이 기능을 맡는다. |
| H013 | 9.3 Long-term Memory | CS05 | 검증된 정보만 저장한다. 잘못된 장기 기억은 반복해서 피해를 준다. |
| H014 | 9.3 User / Entity Memory | CS05 | 개인정보가 섞이기 쉽다. 접근 권한과 삭제 절차를 함께 정한다. |
| H015 | 9.3 Memory Read | CS05 | 관련 없는 기억은 Context를 낭비한다. 조회 조건을 명시한다. |
| H016 | 9.3 Memory Write | CS05 | 모든 정보를 저장하면 잡음이 쌓인다. 쓰기 전에 검증하고 출처를 남긴다. |
| H017 | 9.3 Memory Update / Consolidation | CS05 | 병합하면 모순이 생길 가능성이 있다. 원본을 보존해서 정리를 되돌린다. |
| H018 | 9.3 Memory Retention / Forgetting | CS05 | 오래된 기억은 현재와 어긋난다. 사용자 요청에 따라 삭제한다. |
| H019 | 9.4 Query Generation | CS06 | 모호한 질의는 검색 결과를 흩어 놓는다. 생성된 질의를 기록한다. |
| H020 | 9.4 Query Expansion / Rewrite | CS06 | 확장은 재현율을 높이고 정밀도를 낮춘다. 확장 규칙을 고정한다. |
| H021 | 9.4 Search / Vector Retrieval | CS06 | 인덱스 버전을 세션에 고정한다. 결과가 바뀌지 않게 한다. |
| H022 | 9.4 Hybrid Retrieval | CS06 | 한 방식이 놓친 자료를 다른 방식이 찾는다. 결합 가중치는 Blueprint에 고정한다. |
| H023 | 9.4 Reranking | CS06 | 재정렬 기준과 임계값을 명시한다. |
| H024 | 9.4 Document / Chunk Selection | CS06 | 조각을 잘못 자르면 문맥이 깨진다. 조각마다 원문 위치를 남긴다. |
| H025 | 9.4 Retrieval Result Normalization | CS06 | 정규화하면서 출처를 지우면 안 된다. 출처가 없으면 Citation Check를 수행할 수 없다. |
| H026 | 9.5 Model Client / Adapter | CS01, CS02, CS03 | 모델을 바꿔도 상위 계층은 같은 방식으로 호출한다. 'SDK 비교와 참조 구조' 절이 어댑터별 차이를 설명한다. |
| H027 | 9.5 Request Builder | CS01, CS02, CS03 | 같은 입력은 같은 요청 구조를 만든다. |
| H028 | 9.5 Inference Configuration | CS01, CS02, CS03 | 설정이 다르면 같은 모델도 결과가 다르다. 설정을 Run Fingerprint에 남긴다. |
| H029 | 9.5 Structured Output Binding | CS01, CS02, CS03 | 응답 형식이 계약이 되면 후속 단계가 파싱 오류 없이 동작한다. Output Check의 형식 검사와 짝을 이룬다. |
| H030 | 9.5 Streaming Handler | CS01, CS02, CS03 | 스트림이 끊기면 부분 결과가 남는다. 부분 결과를 완료된 결과로 취급하지 않는다. |
| H031 | 9.5 Cancellation / Interruption | CS01, CS02, CS03 | 중단 뒤에도 결과가 도착할 가능성이 있다. 중단 뒤의 결과는 검토 대상으로 분리한다('작업 위임과 실행 관리' 절). |
| H032 | 9.6 Tool Registry | CS01, CS02, CS07 | 목록에 없는 도구는 호출하지 않는다. 세션 시작 시 목록을 고정한다. |
| H033 | 9.6 Tool Schema | CS01, CS02, CS07 | 모호한 스키마는 모델이 인자를 잘못 채우게 한다. 호출 전에 스키마를 검증한다. |
| H034 | 9.6 Tool Adapter | CS01, CS02, CS07 | 어댑터마다 오류 방식이 다르다. 표준 형태로 통일한다. |
| H035 | 9.6 Tool Executor | CS01, CS02, CS07 | 실행 전에 Action Policy 판정을 거친다. 판정 없이 실행하면 권한 통제가 무력해진다. |
| H036 | 9.6 Sandbox / Execution Environment | CS01, CS02, CS07 | 격리 수준은 집행 수준(D11)으로 측정한다. 격리가 없으면 피해가 호스트 전체로 번진다. |
| H037 | 9.6 Result Normalization | CS01, CS02, CS07 | 정규화 과정에서 원본을 버리면 검증 근거가 사라진다. 원본과 정규화본을 함께 보존한다. |
| H038 | 9.6 Tool Error Mapping | CS01, CS02, CS07 | 오류 종류마다 재시도, 대안, 중단을 다르게 정한다. 같은 오류를 다르게 번역하면 복구가 어긋난다. |
| H039 | 9.7 Planner | CS03, CS04, CS05 | 계획은 실행 전에 기록한다. 계획이 바뀌면 변경 이력을 남긴다. Main Agent 절의 작업 분해가 여기에 대응한다. |
| H040 | 9.7 Model Router | CS03, CS04, CS05 | 선택 기준을 고정한다. 그래야 비용과 품질을 예측한다. |
| H041 | 9.7 Tool Router / Dispatcher | CS03, CS04, CS05 | 도구 선택을 모델에만 맡기지 않는다. Dispatch Table로 허용 범위를 제한한다. |
| H042 | 9.7 Agent Loop | CS03, CS04, CS05 | 반복 횟수와 무진전 조건을 정한다. 무한 루프를 막는다(Output Check). |
| H043 | 9.7 State Machine | CS03, CS04, CS05 | 정의되지 않은 전이는 거부한다. 프로젝트는 상태 기계를 바꾸지 않는다(D4). |
| H044 | 9.7 Workflow / DAG Executor | CS03, CS04, CS05 | 의존 관계를 어기면 준비되지 않은 입력으로 작업이 실행된다. '작업 위임과 실행 관리' 절의 실행 순서를 따른다. |
| H045 | 9.7 Parallelism / Scheduling | CS03, CS04, CS05 | 병렬화는 조정 비용을 늘린다. 독립성이 낮은 작업은 병렬로 실행하지 않는다. |
| H046 | 9.7 Human-in-the-loop | CS03, CS04, CS05 | 승인 시간이 지나면 거부로 처리한다(Human Attach). |
| H047 | 9.7 Retry | CS03, CS04, CS05 | 재시도 횟수와 간격에 상한을 둔다. 재시도 전에 상태를 확인한다. |
| H048 | 9.7 Fallback | CS03, CS04, CS05 | 대체 경로는 원래 권한 범위를 넘지 않는다. 권한이 넓어지면 승인을 받는다. |
| H049 | 9.7 Recovery / Resume | CS03, CS04, CS05 | 재개는 Task Ledger와 Session Volume의 기록에서 출발한다. 기록과 실제 상태가 다르면 먼저 대조한다('결과 검증과 실패 복구' 절). |
| H050 | 9.8 Policy Engine | CS02, CS07, CS08 | 같은 입력과 같은 규칙은 같은 판정을 낸다(D1). |
| H051 | 9.8 Input Guardrail | CS02, CS07, CS08 | 모든 입력을 검사한다(규칙 1). |
| H052 | 9.8 Instruction / Prompt Guardrail | CS02, CS07, CS08 | 데이터 안의 명령형 문장을 지시로 취급하지 않는다. 출처 태그로 데이터와 지시를 구분한다. |
| H053 | 9.8 Tool / Action Guardrail | CS02, CS07, CS08 | 도구 호출 전에 Action Policy 판정을 거친다. 판정 기록을 Action Trail에 남긴다. |
| H054 | 9.8 Data Guardrail | CS02, CS07, CS08 | 비밀값은 Agent의 Context에 넣지 않는다(Credential Broker). |
| H055 | 9.8 Output Guardrail | CS02, CS07, CS08 | 전달 직전에 검사한다. 검사 뒤에 내용을 바꾸면 다시 검사한다. |
| H056 | 9.9 Schema Validator | CS01, CS06, CS08 | 형식 검사는 내용 검사의 전제다. 형식이 맞아도 내용이 맞다는 보장은 없다. |
| H057 | 9.9 Constraint / Invariant Check | CS01, CS06, CS08 | 불변 조건을 명시적으로 나열한다. 암묵적 조건은 검사하지 않는다. |
| H058 | 9.9 Tool Result Validator | CS01, CS06, CS08 | 성공을 반환해도 값이 비정상일 가능성이 있다. 값의 범위와 형식을 검사한다. |
| H059 | 9.9 Grounding Check | CS01, CS06, CS08 | 근거가 없는 주장은 환각일 가능성이 높다. 주장마다 근거 위치를 연결한다. |
| H060 | 9.9 Citation Check | CS01, CS06, CS08 | 원문과 대조해야 인용의 정확성을 확인한다. |
| H061 | 9.9 Output Verifier | CS01, CS06, CS08 | 요청 조건을 체크리스트로 나눈다. 전체 인상으로 판단하지 않는다. |
| H062 | 9.9 Consistency Check | CS01, CS06, CS08 | 부분 결과를 통합할 때 특히 중요하다('결과 검증과 실패 복구' 절). |
| H063 | 9.9 Evaluator / Critic | CS01, CS06, CS08 | 평가자는 생성자와 다른 기준을 쓴다. 같은 기준으로 자기 결과를 평가하면 검증이 되지 않는다. |
| H064 | 9.10 Authentication | CS01, CS02, CS07 | 확인되지 않은 주체는 거부한다(D2). |
| H065 | 9.10 Authorization | CS01, CS02, CS07 | 누구인지 아는 것과 할 수 있는지 아는 것은 다르다. |
| H066 | 9.10 Permission Scoping | CS01, CS02, CS07 | 필요 이상의 권한은 사고 범위를 넓힌다. 위임 계약의 허용 범위가 이 원칙을 구체화한다. |
| H067 | 9.10 Credential / Secret Management | CS01, CS02, CS07 | 비밀값을 로그와 Context에 남기지 않는다. 회전 절차를 미리 정한다. |
| H068 | 9.10 Tenant / Data Isolation | CS01, CS02, CS07 | 공유 캐시와 공유 메모리가 격리를 깨는 경로가 되기 쉽다. Domain 경계를 모든 저장소에 적용한다. |
| H069 | 9.10 Delegation / Approval | CS01, CS02, CS07 | 위임은 원래 권한을 넘지 않는다. 범위가 넓어지면 승인을 받는다. |
| H070 | 9.11 Token Budget | CS03, CS04 | 예산을 넘으면 다음 turn을 시작하지 않는다. |
| H071 | 9.11 Cost Budget | CS03, CS04 | 단가표 버전을 기록해서 비용을 재현한다. Budget Guard가 이 항목을 집행한다. |
| H072 | 9.11 Timeout / Deadline | CS03, CS04 | 시간 초과는 실패로 처리한다. 상한 뒤의 결과는 자동으로 통합하지 않는다('작업 위임과 실행 관리' 절). |
| H073 | 9.11 Rate Limit | CS03, CS04 | 외부 서비스의 제한을 지킨다. 제한에 걸리면 간격을 두고 기다린다. |
| H074 | 9.11 Concurrency Limit | CS03, CS04 | Agent Scaler의 목표 수 계산이 이 값을 따른다. 세션 중에는 축소만 허용한다(P3). |
| H075 | 9.11 Quota | CS03, CS04 | 한도가 언제 바닥나는지 미리 파악해서 계획을 조정한다. |
| H076 | 9.11 Backpressure / Load Control | CS03, CS04 | 밀린 요청을 무한히 쌓지 않는다. 대기열 상한을 둔다. |
| H077 | 9.12 Logging | CS03, CS08 | 로그에 민감정보를 남기지 않는다. |
| H078 | 9.12 Tracing | CS03, CS08 | 여러 Agent를 거치는 요청은 추적 식별자로 묶는다. |
| H079 | 9.12 Metrics | CS03, CS08 | 지표 이름과 단위를 버전에 고정한다. 바뀌면 시계열 비교가 깨진다. |
| H080 | 9.12 Audit Log | CS03, CS08 | 해시 체인으로 변조를 감지한다(Action Trail). 추가만 허용한다(D6). |
| H081 | 9.12 Error Reporting | CS03, CS08 | 오류 보고에 재현 입력과 버전을 함께 담는다. |
| H082 | 9.12 Replay / Debugging | CS03, CS08 | 재생에는 입력, 설정 스냅샷, 변경 버전이 모두 필요하다. Run Fingerprint가 이 재현성의 기초다. |
| H083 | 9.13 Input Adapter | CS02, CS08 | 변환 뒤에도 원래 채널 정보를 남긴다. |
| H084 | 9.13 Input Normalization | CS02, CS08 | 정규화 전후를 구분해서 기록한다. |
| H085 | 9.13 Session / Channel Adapter | CS02, CS08 | 세션 식별자가 섞이면 다른 사용자의 대화가 합쳐진다. Domain과 세션 ID로 격리한다. |
| H086 | 9.13 Output Formatter | CS02, CS08 | 형식을 바꾸면서 내용을 바꾸지 않는다. 변환 전후를 같은 Validation으로 검사한다. |
| H087 | 9.13 Artifact Renderer | CS02, CS08 | 렌더링 결과가 원본 데이터와 같은지 확인한다. 출처를 함께 표시한다. |
| H088 | 9.13 Output Streaming | CS02, CS08 | 중간 출력은 아직 검증되지 않았다. 최종 Output Guardrail 전까지 확정 결과로 표시하지 않는다. |
| H089 | 9.13 Response Delivery | CS02, CS08 | 전달 전에 Agent Handle과 Domain을 대조한다. 전달 전에 Output Shield 검사를 필수로 수행한다. |
| H090 | 9.14 Runtime Configuration | CS03, CS07, CS08 | 같은 코드도 설정이 다르면 결과가 다르다. 설정 병합 순서를 고정한다(D8). |
| H091 | 9.14 Feature Flags | CS03, CS07, CS08 | 플래그로 보안 경계를 완화하지 않는다. 완화는 다음 세션부터 적용한다('실행 중 구성 변경 모델' 절). |
| H092 | 9.14 Component Configuration | CS03, CS07, CS08 | 설정은 Blueprint에 정의한다. Live Config에서는 허용 범위만 바꾼다. |
| H093 | 9.14 Versioning | CS03, CS07, CS08 | 버전을 Run Fingerprint에 기록해 실행과 연결한다. |
| H094 | 9.14 Experiment / A-B Assignment | CS03, CS07, CS08 | 실험 기록을 남긴다. 실험 구성은 보안 경계를 낮추지 않는다. |
| H095 | 9.14 Rollout / Rollback | CS03, CS07, CS08 | 되돌릴 수 있는 단위로 배포한다. 되돌린 뒤에도 이전 실행의 기록을 보존한다. |

§9.11의 동시성 “축소만”과 §11.1.6/11.1.8의 “자유”는 충돌한다. CS04는 양쪽 공통인 축소를 필수로 하고, 확대 변형은 계약 충돌을 별도 기록한다. 임의로 한쪽을 삭제하지 않는다.

벡터/hybrid/rerank, 기억 병합·삭제, rate limit, 음성 입력, A/B·rollout 등은 분류표에 포함됐다는 이유만으로 현재 제품에 독립 API가 구현돼 있다고 가정하지 않는다. 각 절차의 실제 연결 및 효과가 없으면 미검증/미지원이다.
