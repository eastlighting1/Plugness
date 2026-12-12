# Supervised Codex initialization

WBS 3.9.2, IF-HOST-25 integration. `codex_handshake::initialize` combines the pure connection state with supervised process send/receive under one monotonic deadline. Every operation receives remaining time, so intermediate notifications cannot reset the deadline. Notifications before initialization are retained up to an implementation cap of 32. A pre-initialization server request receives a same-ID protocol refusal and the connection closes; no permission is granted. Readiness is acknowledged only after initialized notification write/flush succeeds.

Timeout, EOF, protocol errors, remote initialization errors and transport failures close both connection and process. The initiating error and cleanup error remain separate; a successful direct-child reap is not proof of descendant termination or reversal of external effects. This is initialization only, not inventory admission or capability measurement. The caller still supplies the authorized command and isolated configuration environment.

Synthetic child tests cover normal initialization with stderr flooding, silence timeout, invalid/truncated frames and notifications arriving often enough to expose an incorrectly reset deadline. They do not contact a real Codex host or a model.
