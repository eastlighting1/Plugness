// FR-OPS-01/03 shared operation vocabulary, not an implementation dispatcher.
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
const root = new URL('../../', import.meta.url);
const source = readFileSync(new URL('docs/design/SRS.md', root), 'utf8');
const row = id => {
  const rows = source.split(/\r?\n/).filter(line => line.startsWith(`| ${id} |`));
  if (rows.length !== 1) throw new Error(`Missing/ambiguous ${id}`);
  return rows[0];
};
const ops = row('FR-OPS-01');
const tools = row('FR-OPS-03');
const names = text => [...text.matchAll(/`([^`]+)`/g)].map(match => match[1]);
const operations = names(ops);
const agentTools = names(tools);
if (new Set(operations).size !== operations.length || new Set(agentTools).size !== 11 || agentTools.length !== 11) throw new Error('Invalid operation vocabulary');
const output = JSON.stringify({ schema: 1, source: 'docs/design/SRS.md', requirements: ['FR-OPS-01', 'FR-OPS-03'],
  sourceRowsSha256: createHash('sha256').update(`${ops}\n${tools}\n`).digest('hex'),
  operations: operations.map(name => ({ name, pattern: name.endsWith('.*') })), agentTools,
  scope: 'Vocabulary only. Wildcards are not authorization. Each concrete method needs a handler and authenticated context; no execution or parity is certified.' }, null, 2) + '\n';
const target = new URL('spec/api/api-operation-list.json', root);
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8') !== output) throw new Error('Operation vocabulary drift');
} else writeFileSync(target, output);
console.log(`Shared operation vocabulary: ${operations.length} entries; ${agentTools.length} agent tools.`);
