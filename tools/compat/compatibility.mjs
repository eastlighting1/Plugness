// Validate the planned matrix against local contracts; does not certify releases.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const root = new URL('../../', import.meta.url);
const read = path => readFileSync(new URL(path, root), 'utf8');
const matrix = JSON.parse(read('tools/compat/compatibility-matrix.json'));
const execution = JSON.parse(read('hosts/compat/matrix.yaml'));
const defaults = read('crates/plugness-types/src/parameters/defaults.rs');
const cargo = read('Cargo.toml');
assert.equal(matrix.schema, 1);
assert.equal(matrix.requirement, 'NFR-DC-07');
for (const [key, constant] of [['apiVersion', 'API_VERSION'], ['irVersion', 'IR_VERSION']]) {
  const match = defaults.match(new RegExp(`pub const ${constant}: &str = r###"([^"]+)"###;`));
  assert.ok(match, `Missing ${constant}`);
  assert.equal(matrix[key], match[1], `${key} drift`);
}
assert.equal(matrix.frontendProtocol, Number(defaults.match(/pub const FRONTEND_PROTOCOL: u32 = (\d+);/)[1]));
assert.equal(matrix.coreVersion, cargo.match(/^version = "([^"]+)"/m)[1]);
assert.deepEqual(matrix.platforms, ['windows-x64', 'linux-x64']);
assert.deepEqual(matrix.releaseOrder, ['core-ir', 'frontends', 'core-with-frontends-lock']);
assert.deepEqual(matrix.sets.map(set => set.name), ['latest', 'pinned']);
assert.equal(matrix.executionMatrix, 'hosts/compat/matrix.yaml');
for (const set of matrix.sets) {
  const row = execution.rows.find(row => row.id === set.row);
  assert.ok(row, `Missing executable row ${set.row}`);
  assert.equal(row.kind, set.name);
  assert.equal(set.core, row.core);
  assert.equal(set.yaml, row.yaml);
  assert.equal(set.onto, row.onto);
}
console.log('Compatibility version axes agree; only run-compatibility.py results establish execution verdicts.');
