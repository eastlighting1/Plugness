// Deliberately narrower than tools/check.mjs: no Windows native claims on Linux.
import { spawnSync } from 'node:child_process';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const manifest = resolve(root, 'Cargo.toml');
const mode = process.argv[2];
if (!['pure', 'portable'].includes(mode)) {
  console.error('Usage: node Implement/ci/verify.mjs pure|portable');
  process.exit(2);
}
function cargo(args) {
  const result = spawnSync('cargo', [...args, '--manifest-path', manifest, '--offline', '--locked'], {
    cwd: root, stdio: 'inherit', env: { ...process.env, CARGO_INCREMENTAL: '0' },
  });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}
cargo(['test', '-p', 'plugness-types', '-p', 'plugness-ir']);
if (mode === 'portable') {
  // All 17 test functions use portable process/filesystem APIs. Native Windows
  // pipe/ACL/Workcell suites are intentionally not included or silently skipped.
  cargo(['test', '-p', 'plugness-core', '--features', 'test-fixtures', '--test', 'frontend_process']);
}
