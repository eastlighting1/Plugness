// Requirement trace inventory only: lexical candidates are not acceptance evidence.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, extname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHash } from 'node:crypto';

const root = dirname(dirname(dirname(fileURLToPath(import.meta.url))));
const read = path => readFileSync(join(root, path), 'utf8');
const hash = path => createHash('sha256').update(readFileSync(join(root, path))).digest('hex');
const compare = (a, b) => a < b ? -1 : a > b ? 1 : 0;
const baseline = JSON.parse(read('tracking/baseline.json'));
for (const source of baseline.sources) {
  if (hash(source.path) !== source.sha256) throw new Error(`Stale baseline source: ${source.path}`);
}
const wbs = read('docs/history/WBS.md');
const selected = ['3.1', '3.2.1', '3.2.2', '3.2.3', '3.2.4', '3.3'];
const rows = wbs.split(/\r?\n/).filter(line => line.startsWith('|'))
  .map(line => line.slice(1, -1).split(/(?<!\\)\|/).map(cell => cell.trim()));
const ids = new Set(baseline.requirements.map(item => item.id));
if (ids.size !== baseline.requirements.length) throw new Error('Duplicate baseline IDs');
const packages = selected.map(id => {
  const definitions = rows.filter(row => row[0] === id && row[4].includes('`'));
  if (definitions.length !== 1) throw new Error(`Expected one dictionary row: ${id}`);
  const row = definitions[0];
  const claims = [...row[4].matchAll(/`([^`]+)`\s*\((\d+)\)/g)].map(([, selector, count]) => {
    const matches = baseline.requirements.filter(item => ids.has(selector)
      ? item.id === selector
      : item.id.replace(/-\d+$/, '') === selector.replace(/-$/, ''));
    if (matches.length !== Number(count)) throw new Error(`${id} ${selector}: expected ${count}, found ${matches.length}`);
    return { selector, expectedCount: Number(count), requirementIds: matches.map(item => item.id).sort(compare) };
  });
  if (!claims.length) throw new Error(`No claims: ${id}`);
  return { id, claims };
});
const wanted = new Set(packages.flatMap(pkg => pkg.claims.flatMap(claim => claim.requirementIds)));
const reviewSpecs = [
  { path: 'tracking/M0-31-ACCEPTANCE.md', packages: ['3.1'], count: 18 },
  { path: 'tracking/M0-321-ACCEPTANCE.md', packages: ['3.2.1'], count: 406 },
  { path: 'tracking/M0-322-324-ACCEPTANCE.md', packages: ['3.2.2', '3.2.3', '3.2.4'], count: 246 },
  { path: 'tracking/M0-33-ACCEPTANCE.md', packages: ['3.3'], count: 47 },
];
const reviewedScopes = new Map();
const reviewProblems = [];
const reviewDocuments = reviewSpecs.map(spec => {
  const sha256 = hash(spec.path);
  const allowed = new Set(packages.filter(pkg => spec.packages.includes(pkg.id))
    .flatMap(pkg => pkg.claims.flatMap(claim => claim.requirementIds)));
  const found = new Set();
  read(spec.path).split(/\r?\n/).forEach((markdown, index) => {
    if (!markdown.startsWith('|')) return;
    const cells = markdown.slice(1, -1).split(/(?<!\\)\|/).map(cell => cell.trim());
    // Parse only an entire ID in the first cell, optionally a Markdown link or
    // inline code. Mentions elsewhere in the row never create review evidence.
    const id = cells[0].replace(/^\[([^\]]+)\]\([^)]*\)$/, '$1').replace(/^`([^`]+)`$/, '$1');
    if (!/^[A-Z]+(?:-[A-Z0-9]+)*-\d+$/.test(id)) return;
    if (!allowed.has(id)) throw new Error(`Unexpected review ID ${id} in ${spec.path}`);
    if (reviewedScopes.has(id)) throw new Error(`Duplicate review ID ${id} in ${spec.path}`);
    found.add(id);
    // A source explicitly retaining U/unreviewed cannot be promoted by linking
    // it. Other status prose is retained verbatim without interpreting acceptance.
    const explicitlyUnreviewed = /^(?:U(?:\s*[;/]|$)|unreviewed(?:[- /;]|$)|not[- ]reviewed(?:[ /;]|$))/i.test(cells[1] ?? '');
    reviewedScopes.set(id, {
      path: spec.path, sha256, line: index + 1, markdown,
      declaredReview: explicitlyUnreviewed ? 'unreviewed' : 'reviewed-with-scoped-evidence',
      meaning: 'Verbatim review row; evidence limitations and downstream conditions remain those of its source document, not full acceptance.',
    });
  });
  const missing = [...allowed].filter(id => !found.has(id)).sort(compare);
  if (found.size !== spec.count || missing.length) reviewProblems.push({ path: spec.path, expectedCount: spec.count, actualCount: found.size, missing });
  return { ...spec, sha256, actualCount: found.size };
});
if (wanted.size !== 717) throw new Error(`Expected 717 scoped requirements, found ${wanted.size}`);
const walk = directory => readdirSync(join(root, directory), { withFileTypes: true }).sort((a, b) => compare(a.name, b.name))
  .flatMap(entry => {
    const path = `${directory}/${entry.name}`;
    if (entry.isDirectory()) return ['target', 'node_modules', '.git'].includes(entry.name) ? [] : walk(path);
    return entry.isFile() && ['.rs', '.mjs', '.py', '.json'].includes(extname(path)) ? [path] : [];
  });
const files = ['crates/plugness-conformance', 'crates/plugness-core', 'crates/plugness-ir', 'crates/plugness-platform', 'crates/plugness-types', 'tools', 'conformance/core'].flatMap(walk)
  .filter(path => path !== 'tools/spec/m0-coverage.mjs').sort(compare);
const candidates = new Map([...wanted].map(id => [id, []]));
for (const path of files) {
  const matches = new Map();
  read(path).split(/\r?\n/).forEach((line, index) => {
    for (const match of line.matchAll(/(?<![A-Za-z0-9_-])(?:[A-Z]+(?:-[A-Z0-9]+)*-\d+)(?![A-Za-z0-9_-])/g)) {
      if (!wanted.has(match[0])) continue;
      const lines = matches.get(match[0]) ?? new Set();
      lines.add(index + 1);
      matches.set(match[0], lines);
    }
  });
  for (const [id, lines] of matches) candidates.get(id).push({
    path, lines: [...lines], status: 'candidate-only',
    kind: path.includes('/tests/') ? 'test-file' : path.startsWith('conformance/') ? 'fixture' : 'source-or-tool',
    method: 'exact-id-token-text-match',
  });
}
// Historical executed evidence is intentionally fixed, never refreshed by regeneration.
// A changed evidence file invalidates its applicability until a human reruns/reviews it.
const verifiedMappings = [{
  id: 'canonical-nested-windows-2026-11-30', requirementIds: ['IR-23', 'IR-26'],
  scope: 'partial: nested UTF-16 canonical ordering/escaping and independent fixed digest for one vector; not all hash inputs or set ordering',
  command: 'cargo test --manifest-path Implement/Cargo.toml --offline --locked -p plugness-ir --test m0_conformance ir23_ir26_composed_nested_utf16_golden_has_independent_digest -- --exact',
  observedResult: '1 passed; 0 failed; 3 filtered out', platform: 'Windows x64', rustc: '1.94.1',
  evidence: [
    ['crates/plugness-ir/src/canonical.rs', '29c9eda0ec3a4d6641e7efb952a1a62a6d731f933d062e1a303d48f11180d964'],
    ['crates/plugness-ir/tests/m0_conformance.rs', 'a9c8612fc7bf6be5c688e14704f379effcbae58146710ad40f2378a68f15058c'],
    ['conformance/core/m0/canonical-nested.json', 'adc55a8a465a3aeacd25fee8398f380181ed299d616da5bffc824edf0f2af302'],
  ].map(([path, sha256AtExecution]) => ({ path, sha256AtExecution, unchanged: hash(path) === sha256AtExecution })),
}].map(mapping => ({ ...mapping, currentEvidenceFilesUnchanged: mapping.evidence.every(item => item.unchanged) }));
const requirements = baseline.requirements.filter(item => wanted.has(item.id)).map(item => ({
  id: item.id,
  packages: packages.filter(pkg => pkg.claims.some(claim => claim.requirementIds.includes(item.id))).map(pkg => pkg.id),
  definitions: item.locations.map(location => ({ ...location, text: read(location.path).split(/\r?\n/)[location.line - 1] })),
  reviewStatus: reviewedScopes.get(item.id)?.declaredReview === 'reviewed-with-scoped-evidence'
    ? 'reviewed-with-scoped-evidence' : 'unreviewed',
  reviewedScope: reviewedScopes.get(item.id) ?? null,
  acceptanceStatus: 'not-certified-by-this-inventory',
  candidates: candidates.get(item.id),
  verifiedMappingIds: verifiedMappings.filter(mapping => mapping.requirementIds.includes(item.id)).map(mapping => mapping.id),
})).sort((a, b) => compare(a.id, b.id));
const result = {
  formatVersion: 2,
  meaning: 'Verbatim scoped review rows, separate lexical candidates and historical executed mappings; reviewed does not mean full acceptance or completion.',
  inputs: ['docs/history/WBS.md', 'tracking/baseline.json', ...baseline.sources.map(source => source.path)].map(path => ({ path, sha256: hash(path) })),
  scan: { roots: ['crates/plugness-conformance', 'crates/plugness-core', 'crates/plugness-ir', 'crates/plugness-platform', 'crates/plugness-types', 'tools', 'conformance/core'], extensions: ['.rs', '.mjs', '.py', '.json'],
    excluded: ['target', 'node_modules', '.git', 'tools/spec/m0-coverage.mjs'],
    limitations: ['Comments/strings and embedded tests are not interpreted.', 'Ranges, compressed IDs, semantic coverage without an ID, and artifacts outside scan roots are not inferred.', 'No candidates does not establish missing implementation.', 'Candidate references do not establish correctness or executed tests.'] },
  reviewDocuments,
  reviewIntegrity: { expectedCount: 717, uniqueReviewedRows: reviewedScopes.size,
    unreviewedIds: requirements.filter(item => item.reviewStatus === 'unreviewed').map(item => item.id), problems: reviewProblems },
  scannedFiles: files.map(path => ({ path, sha256: hash(path) })), packages, requirements, verifiedMappings,
};
const target = 'tracking/m0-requirement-coverage.json';
const output = JSON.stringify(result, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (read(target) !== output) throw new Error('M0 trace inventory drift; run node Implement/tools/spec/m0-coverage.mjs and review changes');
} else writeFileSync(join(root, target), output);
console.log(`M0 trace inventory: ${requirements.length} requirements, ${reviewedScopes.size} scoped review rows, ${files.length} scanned files; no completion rate.`);
if (reviewProblems.length || reviewedScopes.size !== 717 || result.reviewIntegrity.unreviewedIds.length) {
  throw new Error(`Incomplete scoped review inventory: ${JSON.stringify(result.reviewIntegrity)}`);
}
