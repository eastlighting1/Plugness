# Network qualification prerequisite

Build frontend_process tests and plugness-test-frontend with `test-fixtures` on each qualified host. Supply a controlled TCP endpoint via `PLUGNESS_FRONTEND_NETWORK_ENDPOINT` and an output path via `PLUGNESS_NETWORK_CONTROL_PROOF`.

1. In a network-enabled control job run `--ignored --exact parity_frontend_faults::network_control_endpoint_is_reachable`. Archive its proof and ensure the endpoint remains healthy.
2. Transfer that proof unchanged into an OS-enforced no-network job. Set `PLUGNESS_PARITY_NETWORK_REPORT`; run `--ignored --exact parity_frontend_faults::frontend_network_attempt_is_blocked_by_no_network_job`.
3. Archive both process exits, proof, observation, and the host/network isolation configuration. A missing positive control, endpoint outage, or absent isolation configuration is not a pass.

The fake frontend reads `fake-mode.json`, attempts the TCP connection itself, and writes its attempted/connected observation. Only the explicit isolated-job test may qualify the eleventh mode. This is not executed by the ordinary local corpus sweep.

## Local Docker execution

`pwsh -File Implement/ci/run-parity-network-linux.ps1` builds the current Linux frontend_process harness from the locked local Cargo cache, starts a controlled endpoint on a dedicated Docker bridge, verifies connectivity before and after, and runs the frontend probe with `--network none`. No external endpoint or account is required. Docker must be running, the pinned Rust image and registry must be cached, and the shared target-linux build directory must be idle. The script records build artifacts, endpoint inspection, both controls, isolation output and cleanup in a fresh tracking directory. It is implemented but has not been executed after the instruction to defer verification.
