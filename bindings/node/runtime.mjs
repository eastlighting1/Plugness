import {createRequire} from 'node:module';
import {copyFileSync, mkdirSync, readFileSync} from 'node:fs';
import {dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';

const resolve = createRequire(import.meta.url).resolve;

// The native runtime discovers siblings. Never modify a shared npm installation.
export function prepareRuntime(parent) {
  const target = join(parent, 'bin');
  mkdirSync(target);
  const source = fileURLToPath(new URL('./bin/', import.meta.url));
  mkdirSync(join(target, 'hosts'));
  for (const item of ['plugness.exe', 'frontends.lock', 'hosts/claude.yaml', 'hosts/codex.yaml']) {
    copyFileSync(join(source, item), join(target, item));
  }
  for (const [pkg, frontend] of [['plugness-iac', 'yaml'], ['plugness-onto', 'onto']]) {
    let manifest;
    try {
      manifest = resolve(pkg + '/package.json');
    } catch (error) {
      if (error.code === 'MODULE_NOT_FOUND') continue;
      throw error;
    }
    const meta = JSON.parse(readFileSync(manifest, 'utf8'));
    const bin = join(dirname(manifest), 'bin');
    const lock = frontend + '.lock';
    const entry = JSON.parse(readFileSync(join(bin, lock), 'utf8')).frontends[0];
    if (meta.name !== pkg || entry.version !== meta.version || entry.name !== frontend)
      throw new Error('Inconsistent plugin metadata for ' + pkg);
    for (const file of [lock, 'plugness-frontend-' + frontend + '.exe'])
      copyFileSync(join(bin, file), join(target, file));
    if (frontend === 'onto') copyFileSync(join(bin, 'plugness-onto.exe'), join(target, 'plugness-onto.exe'));
  }
  return join(target, 'plugness.exe');
}
