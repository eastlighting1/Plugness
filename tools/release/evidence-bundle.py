"""Verification evidence as a release asset (see docs/development/repository-layout.md).

Everything under tracking/ that the source distribution does not ship (run trees, logs, measurement
data, build reports) goes into one deterministic archive attached to the GitHub Release. The
repository keeps review records and structural catalogues (source-distribution.tracking_kept) and a
summary with the archive hash in docs/history/verification/<version>.md.

  evidence-bundle.py build --version 0.1.0 --out dist/plugness-evidence-0.1.0.tar.gz --summary docs/history/verification/0.1.0.md
  evidence-bundle.py verify dist/plugness-evidence-0.1.0.tar.gz --summary docs/history/verification/0.1.0.md

Members keep their repository paths below Implement/, so a document that names tracking/<path>
resolves inside the extracted archive. The local account name is replaced by `user`; such rows carry
`redacted_from_sha256`, the hash of the file before the replacement.
"""
import argparse, fnmatch, gzip, os, hashlib, importlib.machinery, importlib.util, io, json, re, tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
_loader = importlib.machinery.SourceFileLoader('source_distribution', str(Path(__file__).with_name('source-distribution.py')))
_spec = importlib.util.spec_from_loader(_loader.name, _loader)
source_distribution = importlib.util.module_from_spec(_spec)
_loader.exec_module(source_distribution)

INVENTORY = 'Implement/EVIDENCE-INVENTORY.json'
# Scratch folders that test and release scripts recreate on every run under tracking/; not evidence.
SCRATCH_DIRS = ['m[0-9]-product-*', 'm[0-9]-backends-*', 'm7-examples-*', 'm7-reader-*', 'closure-normalizers-*', 'cleanup-*']
# The repository-wide .gitignore rules that also apply inside evidence trees (caches, build output, runtime state).
IGNORED_DIRS = ['target', 'target-msrv', 'target-linux', 'target-check', 'node_modules', '__pycache__', '.pytest_cache', '.mypy_cache',
                '.ruff_cache', '.venv', '*.egg-info', '.we-*', '.wg-*', '.hcv-*', '.fault-*', '.daemon-*', '.process-recovery-*']
RUNTIME_STATE = {'state', 'live'}  # .plugness/state and .plugness/live
BINARY_SUFFIXES = {'.exe', '.dll', '.pdb', '.pyc', '.pyo'}

def skipped_dir(entry, top):
    if top and any(fnmatch.fnmatchcase(entry.name, pattern) for pattern in SCRATCH_DIRS):
        return True
    if any(fnmatch.fnmatchcase(entry.name, pattern) for pattern in IGNORED_DIRS):
        return True
    return entry.name in RUNTIME_STATE and entry.parent.name == '.plugness'

def kept(path, root=ROOT):
    return path.parent == root / 'tracking' and path.is_file() and (path.suffix == '.md' or path.name in source_distribution.TRACKING_CATALOGUES)

def evidence(root=ROOT):
    """Files of tracking/ that leave the repository, sorted by repository path."""
    base = root / 'tracking'
    found = []
    def walk(directory):
        for entry in sorted(directory.iterdir(), key=lambda p: p.name):
            if entry.is_symlink() or entry.is_junction():
                raise ValueError(f'Link requires explicit evidence review: {entry}')
            if entry.is_dir():
                if not skipped_dir(entry, directory == base):
                    walk(entry)
            elif entry.suffix.lower() not in BINARY_SUFFIXES and not kept(entry, root):
                found.append(entry)
    walk(base)
    return sorted(found, key=lambda p: p.relative_to(root).as_posix())

def long_path(path):
    # Evidence projects nest deeply; read past the 260-character Windows limit.
    if os.name == 'nt' and not str(path).startswith('\\\\?\\'):
        return Path('\\\\?\\' + str(path.resolve()))
    return path

def account_names():
    return sorted({name for name in (Path.home().name, os.environ.get('USERNAME'), os.environ.get('USER')) if name and len(name) > 2
                   and name.lower() not in {'root', 'user', 'runner', 'runneradmin'}})

def redact(data, names):
    """Replace the packaging account's name with `user`, in UTF-8 and UTF-16LE text. Other bytes stay as they are."""
    for name in names:
        for codec in ('utf-8', 'utf-16-le'):
            data = re.sub(re.escape(name.encode(codec)), 'user'.encode(codec), data, flags=re.IGNORECASE)
    return data

def build(out, root=ROOT, names=None):
    names = account_names() if names is None else names
    inventory = []
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode='w', format=tarfile.PAX_FORMAT) as archive:
        for path in evidence(root):
            original = long_path(path).read_bytes()
            data = redact(original, names)
            rel = redact(path.relative_to(root).as_posix().encode(), names).decode()
            info = tarfile.TarInfo('Implement/' + rel); info.size = len(data); info.mtime = 0; info.mode = 0o644
            archive.addfile(info, io.BytesIO(data))
            row = {'path': rel, 'sha256': hashlib.sha256(data).hexdigest(), 'bytes': len(data)}
            if data != original:
                row['redacted_from_sha256'] = hashlib.sha256(original).hexdigest()
            inventory.append(row)
        data = (json.dumps(inventory, ensure_ascii=False, sort_keys=True, separators=(',', ':')) + '\n').encode()
        info = tarfile.TarInfo(INVENTORY); info.size = len(data); info.mtime = 0; info.mode = 0o644
        archive.addfile(info, io.BytesIO(data))
    with open(out, 'xb') as handle, gzip.GzipFile(filename='', mode='wb', fileobj=handle, mtime=0, compresslevel=9) as stream:
        stream.write(raw.getvalue())
    return inventory

def read(archive_path):
    with tarfile.open(archive_path, 'r:gz') as archive:
        inventory = json.load(archive.extractfile(INVENTORY))
        listed = {row['path'] for row in inventory}
        members = {m.name[len('Implement/'):] for m in archive.getmembers() if m.isfile() and m.name != INVENTORY}
        if members != listed:
            raise ValueError(f'Archive members differ from inventory: {sorted(members ^ listed)[:5]}')
        for row in inventory:
            data = archive.extractfile('Implement/' + row['path']).read()
            if hashlib.sha256(data).hexdigest() != row['sha256'] or len(data) != row['bytes']:
                raise ValueError('Archive member hash mismatch: ' + row['path'])
    return inventory

def groups(inventory):
    result = {}
    for row in inventory:
        parts = row['path'].split('/')
        key = parts[1] + '/' if len(parts) > 2 else '*' + (Path(parts[1]).suffix or '(확장자 없음)')
        files, size = result.get(key, (0, 0))
        result[key] = (files + 1, size + row['bytes'])
    return sorted(result.items())

def summary(version, name, digest, inventory):
    total = sum(row['bytes'] for row in inventory)
    lines = [
        f'# 검증 증거 {version}', '',
        f'`{name}`는 `tracking/` 가운데 저장소에 두지 않는 검증 증거(실행 결과, 로그, 측정 데이터, 빌드 보고)를 묶은 릴리스 자산이다. '
        '파일은 저장소 경로 그대로 `Implement/` 아래에 있으므로, 문서가 가리키는 `tracking/<경로>`는 압축을 푼 곳에서 찾는다. '
        '저장소에는 검토 기록(`tracking/*.md`)과 구조 카탈로그 JSON만 남는다. '
        '`tracking/`이 바뀌면 해시도 바뀌므로, 릴리스 직전에 `build`를 다시 실행해 이 문서와 자산을 함께 만든다.', '',
        '| 항목 | 값 |', '| --- | --- |',
        f'| 버전 | {version} |',
        f'| 자산 이름 | `{name}` |',
        f'| SHA-256 | `{digest}` |',
        f'| 파일 | {len(inventory)}개, 압축 전 {total:,} bytes |',
        '', '확인 방법:', '', '```sh',
        f'python tools/release/evidence-bundle.py verify {name} --summary docs/history/verification/{version}.md',
        '```', '',
        '자산 안의 `Implement/EVIDENCE-INVENTORY.json`에 파일마다 SHA-256이 있다. `verify`는 자산의 해시가 이 문서와 같은지, 모든 파일이 목록의 해시와 같은지 확인한다. '
        '로컬 사용자 이름은 `user`로 가렸다. 그런 파일에는 가리기 전 해시가 `redacted_from_sha256`으로 남는다.', '',
        '## 구성', '', '| 위치 | 파일 | bytes |', '| --- | ---: | ---: |',
    ]
    lines += [f'| `tracking/{key}` | {files} | {size:,} |' for key, (files, size) in groups(inventory)]
    return '\n'.join(lines) + '\n'

def recorded_digest(summary_path):
    match = re.search(r'\| SHA-256 \| `([0-9a-f]{64})` \|', Path(summary_path).read_text(encoding='utf-8'))
    if not match:
        raise ValueError('No SHA-256 row in ' + str(summary_path))
    return match.group(1)

def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest='command', required=True)
    b = sub.add_parser('build'); b.add_argument('--version', required=True); b.add_argument('--out', required=True); b.add_argument('--summary')
    v = sub.add_parser('verify'); v.add_argument('archive'); v.add_argument('--summary')
    args = ap.parse_args()
    if args.command == 'build':
        out = Path(args.out).resolve()
        if not out.is_relative_to(ROOT / 'dist'):
            raise ValueError('Output must be below Implement/dist')
        out.parent.mkdir(parents=True, exist_ok=True)
        inventory = build(out)
        digest = hashlib.sha256(out.read_bytes()).hexdigest()
        if args.summary:
            target = Path(args.summary).resolve()
            if not target.is_relative_to(ROOT / 'docs/history/verification'):
                raise ValueError('Summary must be below docs/history/verification')
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(summary(args.version, out.name, digest, inventory), encoding='utf-8', newline='\n')
        print(json.dumps({'archive': str(out), 'sha256': digest, 'files': len(inventory), 'bytes': out.stat().st_size}))
    else:
        inventory = read(args.archive)
        digest = hashlib.sha256(Path(args.archive).read_bytes()).hexdigest()
        if args.summary and recorded_digest(args.summary) != digest:
            raise ValueError(f'Archive SHA-256 {digest} differs from {args.summary}')
        print(json.dumps({'archive': args.archive, 'sha256': digest, 'files': len(inventory), 'verified': True}))

if __name__ == '__main__':
    main()
