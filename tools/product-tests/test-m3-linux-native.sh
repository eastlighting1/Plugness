#!/usr/bin/env bash
# Execute freshly built artifacts at their compiled paths; all mutable runtime
# fixtures live on native Linux tmpfs, not the Windows Docker bind mount.
set -euo pipefail
mkdir -p /work/crates/plugness-core /work/target/debug
cp /reference/test-hosts/target-linux/debug/fake-codex /work/target/debug/fake-codex
cp /reference/test-hosts/target-linux/debug/fake-claude /work/target/debug/fake-claude
chmod 700 /work/target/debug/fake-codex /work/target/debug/fake-claude
cd /work/plugness
"$1" --exact golden_source_free_child_compaction_delivery_and_cleanup
"$1" --exact shared_run_coordinator_uses_native_driver_and_delivery_for_source_and_golden
"$2"
"$3"
"$4" --exact apply_files::tests::shim_mode_uses_no_follow_bound_handle_and_rejects_links
"$4" --ignored --exact host_probe::tests::native_web_url_deny_and_disabled_loopback_connection_repeat_five
