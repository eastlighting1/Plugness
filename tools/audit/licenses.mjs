// Exact locked dependency declaration allowlist, not a distribution notice audit.
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
const manifest = process.argv[2] ?? fileURLToPath(new URL('../../Cargo.toml', import.meta.url));
const result = spawnSync('cargo', ['metadata', '--manifest-path', manifest, '--offline', '--locked', '--format-version', '1'], { encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 });
if (result.error) throw result.error;
if (result.status !== 0) throw new Error(result.stderr);
// For OR expressions select the permissive branch; AND obligations remain.
const selected = new Map([
  ['Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT', 'MIT'],
  ['MIT', 'MIT'], ['MIT OR Apache-2.0', 'MIT'], ['Apache-2.0 OR MIT', 'MIT'],
  ['MIT/Apache-2.0', 'MIT'], ['BSD-2-Clause OR Apache-2.0 OR MIT', 'MIT'],
  ['MIT OR Apache-2.0 OR LGPL-2.1-or-later', 'MIT'], ['Unlicense OR MIT', 'MIT'],
  ['BSD-3-Clause', 'BSD-3-Clause'], ['Zlib', 'Zlib'], ['Unicode-3.0', 'Unicode-3.0'],
  ['Zlib OR Apache-2.0 OR MIT', 'MIT'],
  ['(MIT OR Apache-2.0) AND Unicode-3.0', 'MIT AND Unicode-3.0'],
  // libfuzzer-sys: preserve the additional NCSA obligation; test tooling only.
  ['(MIT OR Apache-2.0) AND NCSA', 'MIT AND NCSA'],
]);
const packages = JSON.parse(result.stdout).packages;
for (const pkg of packages) {
  if (!selected.has(pkg.license)) throw new Error(`Unreviewed license: ${pkg.name}@${pkg.version}: ${pkg.license}`);
  if (pkg.source === null && !pkg.manifest_path.replaceAll('\\', '/').includes('/vendor/') && pkg.license !== 'MIT OR Apache-2.0') throw new Error(`Workspace license drift: ${pkg.name}`);
}
console.log(`Dependency license declarations checked: ${packages.length} packages. Release notices remain a separate gate.`);
