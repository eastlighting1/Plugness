// Local verification entry point; usable from Windows and Linux CI runners.
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = dirname(dirname(fileURLToPath(import.meta.url)));
const manifest = join(root, 'Cargo.toml');
// This entry point checks the core packages; CI tests every workspace member.
const core = ['plugness-types', 'plugness-ir', 'plugness-core', 'plugness-platform', 'plugness-conformance'].flatMap(name => ['-p', name]);
function run(command, args, capture = false, extraEnv = {}) {
  const result = spawnSync(command, args, { cwd: root, stdio: capture ? 'pipe' : 'inherit', encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
    env: { ...process.env, CARGO_INCREMENTAL: '0', CARGO_BUILD_JOBS: '1',
      CARGO_PROFILE_DEV_DEBUG: '0', CARGO_PROFILE_TEST_DEBUG: '0', ...extraEnv } });
  if (result.error) throw result.error;
  if (result.status !== 0) { if (capture) console.error(result.stderr); process.exit(result.status ?? 1); }
  return result.stdout;
}
run(process.execPath, [join(root, 'tools/spec/baseline.mjs'), '--check']);
run(process.execPath, [join(root, 'tools/spec/contracts.mjs'), '--check']);
run(process.execPath, [join(root, 'tools/spec/parameters.mjs'), '--check']);
run(process.execPath, [join(root, 'tools/compat/compatibility.mjs')]);
run(process.execPath, [join(root, 'tools/audit/licenses.mjs')]);
run(process.execPath, [join(root, 'tools/conformance/conformance-corpus.mjs'), '--check']);
run(process.execPath, [join(root, 'tools/spec/operation-contract.mjs'), '--check']);
run(process.execPath, [join(root, 'tools/spec/m0-coverage.mjs'), '--check']);
const metadata = JSON.parse(run('cargo', ['metadata', '--manifest-path', manifest, '--offline', '--locked', '--format-version', '1'], true));
// Deliberate direct-dependency allowlist. New dependencies need a purity review.
const allowed = { 'plugness-types': [], 'plugness-ir': ['plugness-types', 'serde', 'serde_json', 'sha2', 'regex', 'regex-syntax', 'url'] };
for (const [name, dependencies] of Object.entries(allowed)) {
  const pkg = metadata.packages.find(pkg => pkg.name === name && pkg.source === null);
  if (!pkg) throw new Error(`Missing pure crate ${name}`);
  for (const dependency of pkg.dependencies) {
    if (!dependencies.includes(dependency.name)) throw new Error(`Unreviewed pure-crate dependency: ${name} -> ${dependency.name}`);
  }
}
console.log('Pure-crate dependency allowlist verified (not a source-code purity proof).');
run('cargo', ['fmt', '--manifest-path', manifest, ...core, '--', '--check']);
run('cargo', ['run', '--manifest-path', manifest, '--offline', '--locked', '-p', 'plugness-ir', '--example', 'export-schema', '--', '--check']);
const adapterBuild = run('cargo', ['build', '--manifest-path', manifest, '--offline', '--locked', '-p', 'plugness-ir', '--example', 'm0-conformance', '--message-format=json'], true);
const adapter = adapterBuild.trim().split(/\r?\n/).map(line => JSON.parse(line))
  .find(event => event.reason === 'compiler-artifact' && event.target.name === 'm0-conformance' && event.executable);
if (!adapter) throw new Error('Cargo did not report the M0 test adapter executable.');
run(process.execPath, [join(root, 'tools/conformance/m0-conformance.mjs'), adapter.executable]);
if (process.env.PLUGNESS_TEST_PYTHON) {
  run(process.env.PLUGNESS_TEST_PYTHON, [join(root, 'tools/conformance/m0-conformance.py'), adapter.executable]);
} else {
  console.log('Python M0 runner NOT RUN: set PLUGNESS_TEST_PYTHON to an interpreter executable.');
}
const fixtureBuild = run('cargo', ['build', '--manifest-path', manifest, '--offline', '--locked', '-p', 'plugness-core', '--features', 'test-fixtures', '--bin', 'plugness-test-codex', '--message-format=json'], true);
const fixture = fixtureBuild.trim().split(/\r?\n/).map(line => JSON.parse(line))
  .find(event => event.reason === 'compiler-artifact' && event.target.name === 'plugness-test-codex' && event.executable);
if (!fixture) throw new Error('Cargo did not report the synthetic Codex fixture executable.');
run('cargo', ['test', '--manifest-path', manifest, '--offline', '--locked', ...core, '--features', 'plugness-core/test-fixtures,plugness-platform/test-fixtures'], false,
  { PLUGNESS_TEST_CODEX_EXE: fixture.executable });
run('cargo', ['clippy', '--manifest-path', manifest, '--offline', '--locked', ...core, '--all-targets', '--features', 'plugness-core/test-fixtures,plugness-platform/test-fixtures', '--', '-D', 'warnings']);
