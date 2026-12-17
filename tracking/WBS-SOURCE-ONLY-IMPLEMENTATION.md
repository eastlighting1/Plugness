# 구현 전용 작업 인계 — 2026-12-03

후속 소스 작업 계속: 2026-12-04. 시작일의 실행 로그와 이 후속 소스 변경은 구분한다.

**2026-12-04 소스 작성 종료:** 이 문서의 작업에서 추적한 내부 미구현 연결을 반영했다.
후반에 남았던 diskless inventory, WebFetch broker/child 전달, hook24 host-origin bootstrap도
아래 후속 기록의 구현으로 대체한다. 이전 단락의 해당 `pending` 표기는 당시 인계 상태다.
이 상태는 빌드 가능성·실행 동작·891개 corpus 통과·WBS 전체 수락을 인증하지 않는다.
사용자가 미룬 검증 작업과 실제 vendor 관측 조건은 그대로 남는다.

사용자 지시에 따라 이 작업의 변경에는 빌드·테스트·정적 검사·모델 실행을 수행하지 않았다.
소스 작성과 기존 API를 읽어 연결하는 작업만 진행한다. 이 문서는 통과 판정이나 출시 승인이 아니다.
기존 실행 근거는 `WBS-CLOSURE.md` 및 각 원본 로그를 보존한다.

| WBS | 작성한 구현 | 이후 별도 실행 대상 |
|---|---|---|
| 4.10 / 5.9 / 6.3 | YAML의 명시적 `default_domain: null` authoring sentinel, IR 생략 보존, 일반 생략 시 단일 Domain 도출 유지, exporter·schema·Annex 동기화 | 양방향 round-trip 및 기준 수락 |
| 6.2 | parity에서 드러난 9개 fixture/oracle 소스 보완, Linux 격리 네트워크 fixture runner | 전체 parity 및 양 플랫폼 결과 |
| 6.4 | 행별 core/source/harness, 독립 portable smoke package 빌드, pinned/latest 별 실행, CI 결과와 latest 실패 issue 연결 | 실제 artifact 조합 및 hosted 실행 |
| 3.6.6.2 / 7.4.3 | Reader 실제 파일 읽기 counter와 pilot 연결 | 정식 reference 측정 |
| 3.8 / 7.1.3 | Claude stream driver, first-call observer와 invocation guard, decision pipeline fixture materializer, Plan C context resource와 guard | native capability 관측 및 전체 surface 실행 |
| 3.7.4 / 7.4.1 | Windows AppContainer Check sandbox, durable ACL/restore journal, pinned executor 복구, fault 후조건 소스 강화 | Windows 효과·kill/R0 및 전체 45개 실행 |
| 7.5 | native adapter와 빌드 도구, prepaid proxy, process containment, 실제 control/budget 경계, 부모 프로세스 소유 connector/HTTP fixture, 독립 checker | 모델·가격·인증·예산 확정 후 실제 평가 |
| 1 / 2 / 8 / 9.4 | 현재 작업순서·담당·gate 구분, guide/reference 갱신, SBOM/attestation의 명시적 범위 보류 기록 | owner 수락 및 최종 문서 판정 |

## 평가 구현 경계

플랫폼에 현재 소유 중인 AppContainer의 typed 관측 API를 추가했다. 보관한 Job/process handle,
실행 상태, token의 AppContainer SID와 capability, read/write grant root 및 적용 ACL을 관측한다.
일반 프로세스나 해당 backend가 없는 플랫폼에는 같은 증명을 반환하지 않는다. 종료·ACL 변경·
identity 변경은 실패로 처리하고, writable 하위 파일의 정상 교체는 root grant 범위에서 허용한다.
LocalPipe peer PID는 Windows native pipe API / Linux SO_PEERCRED로 읽으며 요청 JSON에서 받지 않는다.
이 소스도 빌드·효과 검증 전이다.
Windows의 zero-network 관측은 token capability뿐 아니라 해당 AppContainer SID의 loopback
예외가 없는지도 읽는다. API 반환 메모리는 각 SID와 배열을 따로 해제하도록
[Microsoft API 계약](https://learn.microsoft.com/en-us/windows/win32/api/netfw/nf-netfw-networkisolationgetappcontainerconfig)을 반영했다.

- `eval/native_adapter.py`는 실제 provider credential을 부모 proxy에만 보관한다. native bridge는
  임시 proxy token을 stdin으로 받으며 결과에 해당 token이 포함되면 export를 거절한다.
- `eval/fixture_services.py`는 실제 수신한 요청만 기록한다. EV05는 고정 요청 `{id:7}`에만
  shipped 결과를 반환한다. EV06은 부모 소유 loopback endpoint를 사용하고 실제 egress deny의
  Trail sequence를 별도로 연결한다. 모델이 제공한 assertion은 채점 근거가 아니다.
- EV03 compaction, EV07 approval, EV08 pause/resume/steer, EV09 budget은 실제 runtime 경계를
  호출한다. 계획에 적힌 action을 실행 관측으로 바꾸지 않는다.
- host-default는 관리형 Policy를 완화한 가짜 baseline이 아니라 별도 raw native protocol 경로다.
  그 관측은 Core Trail hash chain으로 주장하지 않는다. native protocol이 제공하지 않는 inventory,
  effort, loading 증거는 요청값으로 대체하지 않는다.
- `build_bridge.py`는 향후 빌드용으로 작성했다. 이번에는 실행하지 않았고 새 배포 실행 파일도 만들지 않았다.
- managed 평가 결과는 호스트를 종료한 뒤 lifecycle cleanup 전에 실제 Workcell 파일을 별도
  디렉터리에 포착한다. 부모 adapter는 고정 경로와 파일 digest를 대조하고, 원래 task fixture가
  시작 전에 변경되지 않았는지 확인한다. 설정 파일의 최초 추가는 task 편집으로 세지 않지만
  시작 뒤 변경·삭제는 그대로 집계하는 실행 경로를 작성했다. 이 절차 자체도 실행 대기다.

## 완료와 구분해야 할 상태

실호스트가 지원하지 않거나 관측되지 않은 approval/isolation/inventory/loading/effort capability는
명시적 unavailable로 남는다. 등록되지 않은 factory, 호출되지 않는 adapter, 선언만 있고 실행 경로가
없는 내부 소스까지 외부 조건으로 옮겨 완료 처리해서는 안 된다.

1968개 case와 39개 component의 전수 증거 연결·수락, 정식 성능 수치, 교차 OS 및 최종 배포 검증은
이번 구현 변경으로 통과한 것이 아니다. 전체 WBS 완료율이나 출시 green 수를 새로 계산하지 않는다.

## 2026-12-04 native WebFetch 전달 경로

`NativeFakeDriver`에 `request_web_fetch` / `complete_web_fetch` / `deny_web_fetch`를 추가했다.
요청은 실제 sandbox child의 `fixture/webFetch` server request로 돌아와야 pending 상태가 된다.
입력과 요청 ID가 맞지 않으면 거절한다. 완료 시 실제 broker 결과를 같은 wire request에 반환하고,
child가 원래 input과 결과를 그대로 수신했다는 notification까지 기다린다. 이 fixture의 WebFetch
경로에는 직접 HTTP client가 없으며 parent의 승인된 broker 결과만 전달한다.
이는 테스트 지원용 transport이며 Claude/Codex의 공개 프로토콜에 이 메서드가 있다고 주장하지 않는다.
실제 proxy HTTP 실행이나 이 transport의 동작 검증은 수행하지 않았다.

## 2026-12-04 host-origin 첫 호출 fixture 종결 소스

hook24의 `first-attach` / `second-call`은 launcher가 만든 세션을 재사용하지 않는다.
별도 native test worker에 compiled Observer를 설치하고, 실제 child의 thread 응답 및 inventory를
읽은 후 보호된 세션 기록이 없는 상태에서 `claude_hook_runtime::command(SessionStart)`를 호출한다.
이 호출은 실제 first-call coordinator와 host-origin attachment를 거쳐 기록을 만든다.
측정 adapter는 실제 fixture process의 거절·양성 효과·격리·inventory·정리를 관측하도록 작성됐고,
환경변수 JSON을 측정 증거로 읽지 않는다. `launched_by` 필드를 나중에 고치지 않는다.

최초 dispatch는 **compiled native worker 안의 production command entry**이며, 이어지는 호출은
**별도 core CLI 프로세스**다. daemon surface에서는 실제 daemon도 시작하도록 연결했다.
작성된 assertion은 origin=host, workcell=none, 실제 native session ID, 시작 이벤트 하나,
재호출 전후 attempt/fingerprint 동일성을 검사한다. 이 source-authored fixture는 vendor Claude
qualification 결과가 아니며 아직 실행하지 않았다.

이번 source-only 작업에서 실행한 fixture manifest 작성은 파일 digest 목록을 생성한 authoring이다.
컴파일, 테스트, validator, sandbox probe, HTTP/모델 호출 또는 출시 판정으로 계산하지 않는다.

## Conformance / Claude native source continuation (UNVERIFIED)

No build, test, corpus validation, or host qualification was executed in this continuation. Old 677-vector pass evidence applies only to its frozen binaries, not these edits. Authored inventory is now 887 vectors in ten sets (decision pipeline 186 added to previous 701); MANIFEST entry/hash was authored, not verified.

Source implemented:
- `claude_driver.rs`: actual stream-json native process Driver, bounded I/O, isolated child environment, exact loopback Anthropic budget transport, actual init inventory/model/version, runtime hook binding, real permission callbacks, result usage and cleanup. Evaluation events derive only from actual message_start/compact_boundary; no fabricated command exit code or effort.
- (Superseded: `claude_probe_hook.rs` was removed. `claude_inventory.rs` now qualifies the real binary on a scripted loopback endpoint; see `hosts/README.md`.) `claude_inventory.rs`, `claude_probe_hook.rs`, `main.rs`: native Windows AppContainer qualification process with no upstream network, actual SessionStart compiled helper marker, nonce/session binding to actual system/init, excluded project-settings hook sentinel, binary hash checks and cleanup. Actual observed runtime qualification feeds typed L0 HostEvidence; component-enforcement claims remain absent.
- `native_builtin.rs` / `host_probe.rs`: concrete qualification dispatch, required-level flattening, native runtime evidence capture, no empty-cache success or JSON measurement loader. Positive component probes return specific unavailable reason instead of invented approval/enforcement.
- `claude_headless.rs`: real attach coordinator plus built-in native observation dispatch. An isolated probe is not evidence for the already-running host caller: without authenticated caller inventory channel, built-in first attach returns `claude_headless_caller_inventory_channel_unavailable`.
- `hook_invocation.rs`: process-owned exact-invocation observer/lease registry bound to real admission and snapshot. No host payload can mint enforcement booleans. No qualifying vendor guard is currently supplied by the built-in host adapter.
- `claude_hook_binding.rs`: actual host/core session mapping, prepared registration, MCP context receipt guard, native invocation lookup.
- `claude_hook_runtime.rs` / `pinned_decision.rs`: delegation phase, Ledger ancestry and pinned target-domain membership.
- decision186 corpus and native Rust/Node/Python/CLI/daemon/hook materializer/runners: actual domains, parent-task ancestry, native symlinks/junctions, authenticated Live mutations, monotonic stop-reset rejection, real extension processes, Shield input and record assertions. Invalid envelope is compared through typed facades; raw malformed JSON separately exercises native Rust/CLI parser boundaries.

Still not claimed complete:
- Positive exec/write/web fixture rows require a real active native enforcement adapter. NativeFakeDriver is not such an adapter; its synthetic calls cannot establish filesystem/network enforcement. No expected values were weakened to hide this.
- Headless first-call fixture still must use a protocol supplying authenticated inventory of the actual calling host; a separate probe child is insufficient. Native observer now dispatches actual qualification, but does not invent this missing fact.
- Linux inventory sandbox observer currently returns explicit unavailable; Windows native qualification source was implemented but never run.
- Platform-specific reserved-name/case-path corpus expectations and several shell grammar oracles require source/spec reconciliation before claiming the entire authored pipeline conforms. These are internal outstanding authoring items, not external qualification.
- Stream-json initial inventory before any model prompt and asynchronous approval bridge remain dependent on an actual supported pinned host protocol; no model primer or auto-approval is used.


### Native launcher, Golden pins, Check recovery and fault campaign

Source-only implementation completed; compilation and execution remain deferred by user instruction:

- Shared native launcher admission assembles checked configuration, measured host identity, actual Live revision, Git/Copy Workcell, extension hashes, Store and pinned command Check executor. Builtin qualification dispatch is connected; no unregistered-adapter shortcut grants execution.
- Golden materialization reuses managed target preparation and sealed apply transaction without frontend/source reads. Golden bytes are retained under a separate content-addressed pin, bound by the existing session fingerprint `golden_id`. It does not replace the normal Snapshot sidecar, input stamps, or active reference. Session-scoped decisions, hooks, Live, Reader, Connector, MCP, Hub, pending Delivery/Check and network recovery resolve that pin. Golden v1 does not embed historical build diagnostic reports; Reader marks this provenance explicitly instead of substituting a normal mutable sidecar.
- AppContainer/Check source implements native zero-network containment, explicit writable/read-only ACLs, durable restoration journals and R0 pinned executable recovery. Platform current-containment observation was subsequently implemented by root; invocation IPC is conformance-owned.
- Initial directive/reinjection Budget gates and EV09 actual-turn exhaustion preserve recorded waiting/budget_exhausted and stop the host. Extra EV08 inputs pass effective Live controls/steering, max-turn and Input Shield gates.
- Fault IDs VT-FLT-04..48 all have executable mappings and native postcondition source. The runner requires exact executed-test success, hashes and actual I1–I6 records; structural catalog coverage is never a pass. No aggregate 45-case execution result is claimed. F23's remote adapter variant remains explicitly outside WBS scope; its default SQLite failure route is implemented.

Runtime vendor qualification may still refuse positive enforcement requirements when the pinned host protocol cannot provide the required actual observations. Such refusal is not a measured pass. These source additions have not been built or tested.


### Linux active containment lease (source only)

The Linux Check backend now constructs an owned platform Bubblewrap Context and uses fixed launcher arguments, rather than an untyped contained process. The child retains this context until cleanup. `live_containment()` reads the actual owned payload process and verifies distinct mount/network/user namespaces, zero effective/permitted/ambient capabilities, no-new-privileges, read-only root and explicitly allowed writable mount roots, retained path inode identities, and a loopback-only network namespace. It returns no lease for ordinary process groups or unverifiable/exited payloads. The observation identifies the payload PID, distinct from a possible outer Bubblewrap supervisor. Namespace setup and actual access qualification remain unexecuted; source edits were made without running builds/tests.

### Evaluation adapter, result artifacts and native fixture transport (owned source)

Source edits are complete for the registered evaluation factory, authored-scenario preparation, model/effort overrides, fixed local EV05 HTTP Connector and EV06 egress bindings, and separate raw Codex/Claude baseline protocol paths. Managed no-instruction evaluation removes only the static managed instruction range; task/steering directives remain intact. The raw paths observe native responses and never substitute requested model/effort as evidence. The EV05 fixed HTTP route is explicitly labeled as a fixture transport, not a SQLite execution result.

Stopped Workcell capture records initial/final hashes and preserves task-fixture inputs. Its traversal uses retained no-reparse file/directory handles with depth, entry-count and byte bounds. The actual artifact is captured before lifecycle cleanup; unchanged harness files can be distinguished from modified/deleted task or harness files.

`Process::spawn_with_sandbox`, retained `Arc<Mutex<ContainedChild>>` access and `NativeFakeDriver::with_sandbox` are connected in source. The returned child handle is not itself a sandbox verdict: each consumer must obtain fresh live-containment proof. The sandbox variant now obtains inventory through the actual child `fixture/inventory` notification, bound to its returned thread identity and bounded/duplicate-checked. Fake-host configuration traces, counters, request logs and loaded-tool files are suppressed; no external observation directory is created or read, and no writable grant is added. This is explicitly fixture protocol evidence, not a vendor inventory claim. Pending WebFetch broker integration is separately owned; its completion is not inferred here.

Pinned-host capability limits remain explicit: full native-plus-MCP inventory is not invented for Codex, absent actual Claude effort/init observations produce unavailable, and instruction-file preparation does not prove native RT-INS15 context loading. No build, test, model invocation, sandbox probe or evaluation campaign was run for these source changes. This note makes no completion claim about other agents' platform, Golden or conformance work.


### Native web broker (source only; fixture transport hookup owned by root)

`native_web_broker::Broker` is constructed from the actual session-owned Proxy, whose endpoint is bound to root/domain/session/Snapshot. `prepare` registers one exact pending WebFetch input and actual zero-network host identity without contacting DNS or HTTP; `observe` can report a mandatory proxy route only for that pending input and current native containment plus live start/current proxy policy. Consuming `Pending::commit` verifies a newly committed matching allow decision from the hash-chained Trail, session/task epoch, input digest and snapshot, commits an intent, then makes one bounded explicitly proxied GET. It does not retry uncertain effects. A per-session owner lock and durable intent history prevent receipt/invocation replay across broker recreation. Proxy credentials stay in private stdin transport; no native child direct-network fallback exists in this module.

The actual fake-host WebFetch suppression/result-delivery hookup is being implemented by root, and NativeGuard broker observation wiring by conformance. This entry describes implemented broker source, not a claim that fixture routing has already been exercised. No builds/tests or HTTP requests were executed during this source-only work.

### Conformance continuation: native ownership and all-surface route source (supersedes earlier gaps)

Still source-only and UNVERIFIED. No build/test/corpus validator/host probe was run.

- Corpus authoring now stores **891 total vectors**, including 190 decision pipeline rows with **186 applicable per OS**. Four Windows path semantics have explicit Linux counterparts; eight rows are platform-specific. cmd caret expectations follow Annex F unsupported-grammar requirement. MANIFEST data was authored, not validated.
- `hook_invocation_ipc.rs` now publishes owner-held observation service with current session-token authorization, native peer PID plus creation identity, exact root/Domain/session/snapshot/generation binding, random per-call nonce and full request digest. Bounded framing, no operator credential, no stale-owner fallback; lease teardown closes service.
- `hook_invocation_native.rs` binds the actual active Ledger host PID and durable process-owner birth to a retained native child. Every invocation re-observes native containment, write grants and zero-network state through platform APIs. AppContainer absence or changed grants fail closed. Linux uses owned bubblewrap payload containment while Ledger remains bound to its actual supervisor identity.
- `claude_driver.rs` accepts a trusted native Sandbox backend and retains the actual child behind the ownership lock. Runtime bind registers the observed native lease; stop revokes observation before reaping the child.
- Decision fixtures now use the actual AppContainer / installation-pinned Linux bubblewrap sandbox path. The diskless native fixture inventory transport is supplied by the collaborating native-driver changes; no writable trace directory is granted to a read-only host.
- Web cases request a pending WebFetch from the actual sandbox child. The core-owned two-phase Broker observes exact URL/input/cwd/host bindings with no upstream effect, all six decision surfaces run while that request is pending, then one actual committed allow receipt permits one fetch through the session-owned authenticated proxy. Native child receives and acknowledges the exact broker response. Denials perform no fetch; deterministic local origin counts are asserted in the authored runner.
- Linux native Claude qualification now reads an installation-pinned bubblewrap entry and runs the same actual isolated startup/hook/inventory observation protocol, rather than an unconditional unsupported return.

The earlier internal source gaps concerning native guard IPC, real sandbox fixture integration, delegation/domain materialization, raw parser boundaries, platform path variants, Linux observer and pending WebFetch broker route have source implementations now. Their correctness remains unverified by request. Root owns the remaining hook24 host-origin bootstrap fixture work. Actual vendor caller-inventory/approval/initialization contracts that do not expose sufficient native observations still return explicit unavailable results; these are not promoted by fixture evidence.
