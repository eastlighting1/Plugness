# Native scripted hosts (WBS7.1.1)

Build/test from the repository root: `cargo test --locked -p plugness-test-hosts`. Core integration tests need the binaries built first: `cargo build --locked -p plugness-test-hosts --bins`.
These executables are test infrastructure and never represent measured real-host enforcement.

Set PLUGNESS_FAKE_SCRIPT to a JSON file, PLUGNESS_FAKE_OUTPUT to a disposable fixture directory. `fake-codex app-server` and `fake-claude hook-caller` / `driver-child` use the same source-defined protocol. `--version` reads script.version, default0.0.0-fake. Claude requires PLUGNESS_FAKE_HOOK naming the actual Plugness executable; it invokes `hook claude EVENT` per step. Script.step payload_file reads an explicit fixture; payload embeds JSON. Timeout/crash/non-JSON are classified deny and asserted against expect.

Codex scripts use responses(method→result) and on_request(method→steps). Step kinds: emit(method,params), request(id,method,params,action), delay(ms), raw(bytes), close, action(action), await_request. Request waits for the matching response; only one-time accept/approved/allow performs its action. Session-wide approval is rejected. Action supports fixture-relative write/content and direct command argv. Explicit action steps bypass approval solely to test detection. Messages omit jsonrpc, while incoming jsonrpc is tolerated. turn/start returns its result before events. observed.jsonl records all client traffic.

Claude script format fake-claude-script/1 has steps(event,payload,expect,after_ms), with optional timeout_ms, oversize, parallel, raw and effect. session_start/user_prompt/tool_call/tool_result/stop/compaction route to real hook child; sleep/crash/exit/raw are fault controls. context.txt retains returned additionalContext and resets on compaction. This checks reinjection only when the real hook supplies the directive.

Shared agent-script/1 uses turns containing actions(tool,args,effect) and final. model-requests.txt counts turn/start or user_prompt and starts at zero; probe-only requests do not increase it. Startup configuration recording is evidence about the fake launch arguments only. Real-home audit and recorded real-host fidelity remain separate later gates.

The library offers sentinel/assert_absent helpers. Clock integration belongs to the production core's explicit Clock/FakeClock API and test-only process support, not ambient fake-host production behavior.
