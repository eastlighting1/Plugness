# WBS 3.1: reviewed foundation obligations

Review date: 2026-12-01. This separates present foundation evidence from
downstream product/runtime obligations contained in the same requirement.
No requirement is accepted solely from a source search or test count.

| ID | Foundation evidence reviewed / exercised | Remaining boundary |
|---|---|---|
| NFR-DC-01 | types has no dependencies; IR direct-dependency allowlist in check.mjs; 98-source audit in M0-31-AUDIT.md | The complete future API facade and its effectful dependency graph are not yet delivered. |
| NFR-DC-02 | canonical UTF-16 ordering, exact integer range, SHA-256 golden, BTree maps, regex crate, explicitly injected clock; shared decision gate vectors | End-to-end runtime determinism needs the later drivers; Rust source inspection is not a proof over every transitive dependency. |
| NFR-DC-03 | Rust, Node, Python consume the same canonical/resource/diagnostic/decision fixtures and exact expected results | Product CLI/hook/daemon operation parity depends on their full facade paths; the test adapter is not those product modes. |
| NFR-DC-05 | Generated diagnostic registry and drift check, diagnostic semantic adapters and fixture errors | Both real frontend diagnostics remain dependent on frontend implementations. |
| NFR-PORT-01 | Windows suite, explicit Linux pure/fake-process slice and shared vectors; native frontend process containment implemented per OS | Full Linux Workcell, private-directory, socket and runtime parity is separate from the pure/frontend slice and is not implied by it. |
| NFR-PORT-02 | Existing path-confinement/reserved-name/length checks and Workcell tests | Complete Workcell setup/host acceptance belongs to its runtime package. |
| NFR-PORT-03 | Existing PowerShell tokenizer/extractor and policy tests | Actual host adapter truthfulness remains an external-host gate. |
| NFR-PORT-04 | Pure types/IR stay platform independent; native platform crate owns OS behavior | Adding further platforms is deferred by CON-2. |
| CON-1 | Core, types, IR, platform and initial YAML syntax are Rust; Node/Python callers only invoke Rust | Real frontend products and final facade bindings are subsequent work. |
| CON-2 | Windows x64 and Linux x64 are the tested target family; no macOS support is claimed | Full product-level Linux parity is not yet established. |
| CON-3 | No graphical configuration interface was introduced | Applies to future product surfaces too. |
| CON-4 | Offline locked Cargo verification; Linux test container network disabled; runtime core has no install-time downloader | Developer toolchain/image acquisition is distinct from product installation; real frontends need their own no-network acceptance. |
| CON-5 | Existing host planning/apply paths are project-local; tests use isolated roots | Complete future host-driver behavior remains subject to host acceptance. |
| CON-6 | Current stores/snapshots are local; no remote backend added | Deferred external adapters are not certified. |
| CON-7 | Pure decision::decide receives evidence and clock; test vectors verify supplied time and deterministic stages | Runtime adapters must construct trustworthy evidence. |
| CON-8 | Shared no-rule vector expects deny; malformed/stop/domain/port branches fail closed | Later adapters must preserve these outcomes. |
| CON-9 | MIT and Apache-2.0 texts added under Implement; manifests checked by licenses.mjs | Third-party binary notice packaging remains release WBS 9.2. |
| CON-10 | One core workspace; core/types/IR inherit version 0.1.0; platform now inherits the same workspace version/edition/MSRV/license | Future bindings belong to this version contract. |

## Toolchain and environment evidence

The initial audit had only stable installed. A dedicated Rust 1.85.0 toolchain
was subsequently installed below `Implement/.toolchains`, leaving the user's
normal Rust default unchanged. Pure tests passed. An actual all-target workspace
check found eight let-chain diagnostics across five core files; equivalent
Option/match code replaced them and the check then passed. See
`msrv-workspace-latest.log` and `msrv-latest.log`.

The Linux container uses a read-only source mount and cached dependency mount,
network disabled, one Cargo build job and bounded CPU/memory. Its target output
alone is writable. `linux-msrv-latest.log` records the actual result. Image tag
`rust:1.85-bookworm` resolves to Rust 1.85.1, so it must not be described as an
exact Linux 1.85.0 execution. Windows uses exact 1.85.0.

Disk exhaustion interrupted initial builds. Only verified workspace Cargo
target/incremental directories were removed; source and logs were preserved.
Verification now disables incremental/debug information and limits build jobs.
An interrupted log is not accepted as a successful test run.
