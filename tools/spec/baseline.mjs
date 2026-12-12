// WBS 1.1, 2.1, 7.6: reproducible inventory, not an implementation coverage claim.
import { readFileSync, readdirSync, mkdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join, relative } from 'node:path';
import { createHash } from 'node:crypto';

const root = dirname(dirname(dirname(fileURLToPath(import.meta.url))));
const read = path => readFileSync(join(root, path), 'utf8');
const rows = text => text.split(/\r?\n/).filter(line => line.startsWith('|')).map(line =>
  line.slice(1, -1).split(/(?<!\\)\|/).map(cell => cell.trim()));
const wbs = read('docs/history/WBS.md');
const outline = wbs.split('### 3.2 Outline (all levels)')[1].split('## 4 ')[0];
const elements = rows(outline).filter(row => /^\d+(\.\d+)*$/.test(row[0])).map(row => ({
  id: row[0], name: row[1].replaceAll('**', '').trim(), repository: row[2],
  milestone: row[3], lead: row[5], status: 'not-started',
}));
const ids = new Set(elements.map(item => item.id));
if (ids.size !== elements.length || !ids.size) throw new Error('Missing or duplicate WBS elements');
const leaves = elements.filter(item => !elements.some(other => other.id.startsWith(item.id + '.')));
const definitions = rows(wbs.split('## 4 ')[1].split('## 6 ')[0]);
for (const item of leaves) {
  const row = definitions.find(row => row[0] === item.id);
  if (!row) throw new Error(`Missing dictionary entry: ${item.id}`);
  // Main dictionary has 9 cells; component dictionary has 8 cells.
  const predecessorCell = row[5];
  item.predecessors = predecessorCell.match(/\b\d+(?:\.\d+)+\b/g) ?? [];
  for (const id of item.predecessors) if (!ids.has(id)) throw new Error(`Unknown predecessor ${id}`);
}
const files = ['docs/design/SRS.md', ...readdirSync(join(root, 'docs/design/SRS-Annexes')).filter(f => f.endsWith('.md')).sort().map(f => `docs/design/SRS-Annexes/${f}`)];
const sources = files.map(path => ({ path, sha256: createHash('sha256').update(readFileSync(join(root, path))).digest('hex') }));
const requirements = new Map();
for (const path of files) {
  read(path).split(/\r?\n/).forEach((line, index) => {
    if (!line.startsWith('|') && !line.startsWith('#')) return;
    // Definition IDs only: references in prose are not additional requirements.
    let cells = line.startsWith('#')
      ? [...line.matchAll(/\(((?:IF|RT)-[A-Z]+-\d+)\)/g)].map(match => match[1])
      : line.slice(1, -1).split(/(?<!\\)\|/).map(cell => cell.trim());
    if (cells[0] === 'ID') cells = [...cells.slice(1).join(' ').matchAll(/\bIF-[A-Z]+-\d+\b/g)].map(match => match[0]);
    for (const cell of cells) {
      const match = cell.replaceAll('`', '').replaceAll('**', '').match(/^((?:FR|NFR|DR|RS|IF|YF|OF|RT|VT)-[A-Z0-9]+-\d+|(?:IR|CHK|CON|EI)-\d+)(?: \(T\d+\))?$/);
      if (!match) continue;
      const id = match[1];
      const locations = requirements.get(id) ?? [];
      locations.push({ path, line: index + 1 });
      requirements.set(id, locations);
    }
  });
}
const cases = readdirSync(join(root, 'docs/development/testing/cases')).filter(f => f.endsWith('.md')).sort().flatMap(file =>
  rows(read(`docs/development/testing/cases/${file}`)).filter(row => /^TC-[A-Z]+-\d+$/.test(row[0])).map(row => ({
    id: row[0], title: row[1], trace: row[2], source: `docs/development/testing/cases/${file}`, status: 'not-automated',
  })));
if (new Set(cases.map(item => item.id)).size !== cases.length) throw new Error('Duplicate test case ID');
const coverageTable = wbs.split('### 9.1')[1].split('### 9.2')[0];
for (const match of coverageTable.matchAll(/\| `([^`]+)` \| (\d+) \|/g)) {
  const actual = [...requirements.keys()].filter(id => id.replace(/-\d+$/, '') === match[1]).length;
  if (actual !== Number(match[2])) throw new Error(`Requirement family ${match[1]}: WBS ${match[2]}, extracted ${actual}`);
}
const inventory = { formatVersion: 1, sources, elements, workPackages: leaves,
  requirements: [...requirements].sort(([a], [b]) => a.localeCompare(b, 'en')).map(([id, locations]) => ({ id, locations })), cases };
const output = JSON.stringify(inventory, null, 2) + '\n';
const target = join(root, 'tracking/baseline.json');
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8') !== output) throw new Error('Baseline drift: run node Implement/tools/spec/baseline.mjs');
} else {
  mkdirSync(dirname(target), { recursive: true });
  writeFileSync(target, output);
}
console.log(`${relative(root, target)}: ${elements.length} elements, ${leaves.length} work packages, ${requirements.size} requirement IDs, ${cases.length} cases`);
