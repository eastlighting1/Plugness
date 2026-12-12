#!/usr/bin/env bash
# Reuse the frozen v4 binaries while keeping mutable fixtures on native Linux.
# /reference is the read-only Implement tree; /work is tmpfs. The existing
# target-linux directory is mounted read-only at its original absolute path.
set -euo pipefail
mkdir -p /work/crates/plugness-core /work/target/debug
cp /reference/test-hosts/target-linux/debug/fake-codex /work/target/debug/fake-codex
cp /reference/test-hosts/target-linux/debug/fake-claude /work/target/debug/fake-claude
cp /work/target-linux/debug/plugness-test-codex /tmp/plugness-test-codex
chmod 700 /work/target/debug/fake-codex /work/target/debug/fake-claude /tmp/plugness-test-codex
export PLUGNESS_TEST_CODEX_EXE=/tmp/plugness-test-codex
cd /work/plugness
rustc --version
git --version
result=0
echo '=== Frozen v4 session preflight, native Linux fixtures ==='
/work/target-linux/debug/deps/session_preflight-aca2b59a38c39c2a --nocapture || result=1
echo '=== Frozen v4 session E2E, native Linux fixtures ==='
/work/target-linux/debug/deps/session_e2e-7b508fc362509b32 --nocapture || result=1
exit "$result"
