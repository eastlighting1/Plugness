// Deterministic local corpus packaging manifest; publication is separate.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
const root = new URL('../../', import.meta.url);
const directory = new URL('conformance/core/m0/', root);
const design = new URL('docs/design/', root);
const specification = ['SRS.md', ...readdirSync(new URL('SRS-Annexes/', design)).filter(name => name.endsWith('.md')).map(name => `SRS-Annexes/${name}`)]
  .map(name => readFileSync(new URL(name, design), 'utf8')).join('\n');
const known = new Set(specification.match(/\b[A-Z]+(?:-[A-Z0-9]+)?-\d+\b/g));
const ids = new Set();
const files = readdirSync(directory).filter(name => name.endsWith('.json')).sort().map(name => {
  const bytes = readFileSync(new URL(name, directory));
  const value = JSON.parse(bytes);
  if (value.schema !== 1 || typeof value.id !== 'string' || ids.has(value.id)) throw new Error(`Invalid/duplicate fixture ${name}`);
  ids.add(value.id);
  if (!Array.isArray(value.requirements) || !value.requirements.length || value.requirements.some(id => !known.has(id))) throw new Error(`Unknown requirement in ${name}`);
  const operation = value.operation ?? 'canonical';
  if (!['canonical', 'normalize_spec', 'decision_gates'].includes(operation)) throw new Error(`Unknown operation in ${name}`);
  if (operation === 'canonical' ? typeof value.canonical !== 'string' || !/^[a-f0-9]{64}$/.test(value.sha256) : !value.expected) throw new Error(`Missing expected result in ${name}`);
  return { path: name, id: value.id, operation, requirements: value.requirements, sha256: createHash('sha256').update(bytes).digest('hex') };
});
if (!files.length) throw new Error('Empty corpus');
const output = JSON.stringify({ schema: 1, corpus: 'm0', version: '1.0.0', files }, null, 2) + '\n';
const target = new URL('conformance/core/m0-manifest.json', root);
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8') !== output) throw new Error('Conformance corpus manifest drift');
} else writeFileSync(target, output);
console.log(`${fileURLToPath(target)}: ${files.length} versioned executable fixtures`);
