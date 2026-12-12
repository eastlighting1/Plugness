// Node caller of the actual Rust library adapter, not an independent IR engine.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { resolve } from 'node:path';
const binary = process.argv[2];
if (!binary) throw new Error('Usage: node m0-conformance.mjs <adapter executable>');
const directory = fileURLToPath(new URL('../../conformance/core/m0/', import.meta.url));
const results = [];
for (const file of readdirSync(directory).filter(name => name.endsWith('.json')).sort()) {
  const raw = readFileSync(resolve(directory, file), 'utf8');
  const fixture = JSON.parse(raw);
  assert.equal(fixture.schema, 1);
  assert.ok(fixture.id && fixture.requirements.length);
  const operation = fixture.operation ?? 'canonical';
  assert.ok(['canonical', 'normalize_spec', 'decision_gates'].includes(operation), `unsupported ${operation}`);
  const child = spawnSync(resolve(binary), [], { input: raw, encoding: 'utf8', timeout: 10000, maxBuffer: 2 * 1024 * 1024 });
  if (child.error) throw child.error;
  assert.equal(child.status, 0, child.stderr);
  const expected = operation === 'canonical' ? { canonical: fixture.canonical, sha256: fixture.sha256 } : fixture.expected;
  assert.deepEqual(JSON.parse(child.stdout), expected, fixture.id);
  results.push({ id: fixture.id, requirements: fixture.requirements, status: 'passed' });
}
assert.ok(results.length > 0);
console.log(JSON.stringify({ schema: 1, runner: 'node-to-rust-test-adapter', results }, null, 2));
