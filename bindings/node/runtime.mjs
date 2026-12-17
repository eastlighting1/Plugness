import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync} from 'node:fs';
import {homedir} from 'node:os';
import {dirname, isAbsolute, join} from 'node:path';
import {fileURLToPath} from 'node:url';

const resolve = createRequire(import.meta.url).resolve;
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

// The native runtime discovers siblings. Never modify a shared npm installation.
function collect() {
  const files = new Map();
  const source = fileURLToPath(new URL('./bin/', import.meta.url));
  for (const item of ['plugness.exe', 'frontends.lock', 'hosts/claude.yaml', 'hosts/codex.yaml'])
    files.set(item, readFileSync(join(source, item)));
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
    const names = [lock, 'plugness-frontend-' + frontend + '.exe'];
    if (frontend === 'onto') names.push('plugness-onto.exe');
    for (const file of names) files.set(file, readFileSync(join(bin, file)));
  }
  // Operator-pinned interpreters for Check commands. A project cannot name them.
  const checks = process.env.PLUGNESS_CHECK_EXECUTABLES;
  if (checks) {
    if (!isAbsolute(checks)) throw new Error('PLUGNESS_CHECK_EXECUTABLES must be an absolute path');
    files.set('check-executables.lock', readFileSync(checks));
  }
  return files;
}

function cache() {
  if (process.platform === 'win32')
    return join(process.env.LOCALAPPDATA || join(homedir(), 'AppData', 'Local'), 'plugness', 'runtime');
  return join(process.env.XDG_CACHE_HOME || join(homedir(), '.cache'), 'plugness', 'runtime');
}

// Files that `apply` writes name this executable, so its path must outlive the
// command. The directory name is the digest of its contents: every command and
// project of one installed version shares it, and another version gets its own.
export function prepareRuntime() {
  const files = collect();
  const digests = [...files].map(([name, bytes]) => [name, sha256(bytes)]);
  const parent = cache();
  const target = join(parent, sha256(JSON.stringify(digests)).slice(0, 32));
  const intact = () => digests.every(([name, digest]) => {
    try {
      return sha256(readFileSync(join(target, name))) === digest;
    } catch (error) {
      if (error.code === 'ENOENT') return false;
      throw error;
    }
  });
  if (!intact()) {
    mkdirSync(parent, {recursive: true, mode: 0o700});
    const draft = mkdtempSync(join(parent, 'new-'));
    try {
      mkdirSync(join(draft, 'hosts'));
      for (const [name, bytes] of files) writeFileSync(join(draft, name), bytes, {mode: 0o700});
      try {
        renameSync(draft, target);
      } catch (error) {
        // Another command may have finished first. Anything else is damage.
        if (!intact()) {
          rmSync(target, {recursive: true, force: true, maxRetries: 3});
          renameSync(draft, target);
        }
      }
    } finally {
      rmSync(draft, {recursive: true, force: true, maxRetries: 3});
    }
  }
  return join(target, 'plugness.exe');
}
