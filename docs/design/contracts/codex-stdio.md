# Codex stdio framing

WBS 3.9.2, IF-HOST-24/26 foundation. `core::codex_stdio` reads exactly one LF-terminated frame from a BufRead and delegates strict envelope classification to the pure Codex wire module. It preserves buffered subsequent frames, treats only boundary EOF as clean disconnect, rejects truncated or oversized frames, and bounds allocation before copying. Output is fully encoded before write_all and flush. A failed write/flush does not count as successful protocol delivery; initialized readiness must only be acknowledged after the notification write succeeds.

These are blocking I/O primitives, not a supervised child driver. The caller must enforce deadlines, drain stderr separately, close on malformed/oversized frames rather than attempting suffix resynchronization, and kill/reap a failed child. Clean disconnect is not proof that prior external actions rolled back. The fake-child integration proves stdio framing and handshake sequencing only; no real Codex capability or tool inventory measurement is claimed.

Stored Codex 0.118.0 nonexperimental schemas expose no complete loaded-tool report. MCP server tool status cannot stand in for the full builtin/dynamic/MCP inventory required by session admission. Obtaining that evidence and the startup deadline remain host-gate work.
