"""Create an isolated, pinned Windows CPython Check runtime from an existing installation.

No network/download, user installation mutation, or source-project mutation.
The interpreter's normal `python -m ...` argument semantics are preserved.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import zipfile


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def prepare(source, runtime, bundle):
    source = source.resolve(strict=True)
    runtime = runtime.resolve()
    bundle = bundle.resolve(strict=True)
    if not source.is_dir() or not bundle.is_dir() or runtime.exists():
        raise ValueError('source/bundle must exist; choose a new runtime directory')
    if runtime == source or source in runtime.parents:
        raise ValueError('runtime must not modify the source installation')
    dlls = sorted(source.glob('python3[0-9][0-9].dll'))
    if len(dlls) != 1:
        raise ValueError('one CPython 3.x version DLL is required')
    version = dlls[0].stem.removeprefix('python')
    names = ['python.exe', dlls[0].name, 'python3.dll', 'vcruntime140.dll', 'vcruntime140_1.dll']
    for name in names:
        path = source / name
        if not path.is_file() or path.is_symlink():
            raise ValueError('required ordinary runtime file missing')
    # No source interpreter code is executed while packaging.
    runtime.mkdir(parents=True, exist_ok=False)
    for name in names:
        shutil.copyfile(source / name, runtime / name)
    (runtime / 'DLLs').mkdir()
    for path in sorted((source / 'DLLs').iterdir()):
        if path.is_symlink() or not path.is_file():
            raise ValueError('unsupported runtime dependency entry')
        shutil.copyfile(path, runtime / 'DLLs' / path.name)
    exclusions = {'site-packages', '__pycache__', 'test', 'tests', 'idlelib',
                  'tkinter', 'turtledemo', 'ensurepip'}
    with zipfile.ZipFile(runtime / f'python{version}.zip', 'w', zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
        for path in sorted((source / 'Lib').rglob('*')):
            relative = path.relative_to(source / 'Lib')
            if exclusions.intersection(relative.parts) or path.is_dir():
                continue
            if path.is_symlink() or not path.is_file():
                raise ValueError('unsupported stdlib dependency entry')
            archive.write(path, relative.as_posix())
    # Keep provenance/license outside the access-granted runtime file list.
    if (source / 'LICENSE.txt').is_file():
        shutil.copyfile(source / 'LICENSE.txt', runtime / 'LICENSE.txt')
    runtime_files = sorted(path for path in runtime.rglob('*')
                           if path.is_file() and path.name not in {'python.exe', 'LICENSE.txt'})
    if len(runtime_files) > 128:
        raise ValueError('runtime exceeds exact file grant limit')
    pinned = lambda path: {'path': str(path), 'sha256': digest(path)}
    inventory = {
        'schema': 2,
        'platform': 'windows-x64',
        'sandbox': {'kind': 'appcontainer', 'executable': None},
        'executables': {'python': pinned(runtime / 'python.exe')},
        'runtime_files': [pinned(path) for path in runtime_files],
        'environment': {'SystemRoot': os.environ['SystemRoot'],
                        'WINDIR': os.environ.get('WINDIR', os.environ['SystemRoot']),
                        'PYTHONDONTWRITEBYTECODE': '1'},
    }
    lock = bundle / 'check-executables.lock'
    if lock.exists():
        raise ValueError('existing installation lock must be reviewed rather than overwritten')
    lock.write_text(json.dumps(inventory, indent=2) + '\n', encoding='utf-8')
    return {'runtime': str(runtime), 'lock': str(lock), 'files': len(runtime_files) + 1,
            'bytes': sum(path.stat().st_size for path in runtime.rglob('*') if path.is_file())}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', type=Path, required=True)
    parser.add_argument('--runtime', type=Path, required=True)
    parser.add_argument('--bundle', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(prepare(args.source, args.runtime, args.bundle)))
