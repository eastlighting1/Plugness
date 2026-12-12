"""Rebuild each row's harness in its own verified source tree.

Cargo test binaries embed fixture paths. Copying their executable alone is not
portable. This builder retains the extracted tree for the whole matrix run.
"""
import hashlib
import json
import os
import re
import subprocess
import tarfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]


def digest(path):
    h = hashlib.sha256()
    with Path(path).open('rb') as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()


def extract(archive, destination, expected):
    archive, destination = Path(archive), Path(destination)
    if digest(archive) != expected:
        raise ValueError('source archive hash mismatch')
    if destination.exists():
        raise ValueError('fresh harness source directory required')
    with tarfile.open(archive, 'r:*') as source:
        members = source.getmembers()
        if len(members) > 100_000 or sum(m.size for m in members) > 1024**3:
            raise ValueError('source archive limit')
        seen = set()
        for member in members:
            path = PurePosixPath(member.name)
            key = member.name.casefold()
            if (not path.parts or path.parts[0] != 'Implement'
                    or path.is_absolute() or '..' in path.parts
                    or '\\' in member.name or ':' in member.name
                    or key in seen or not (member.isfile() or member.isdir())):
                raise ValueError('unsafe source archive member')
            seen.add(key)
        destination.mkdir(parents=True)
        source.extractall(destination, members=members, filter='data')
    return destination / 'Implement'


def build(archive, expected, destination, smoke, *, online=False):
    destination = Path(destination).resolve()
    if not destination.is_relative_to(ROOT) or destination == ROOT:
        raise ValueError('harness output must remain below Implement')
    if set(smoke) != {'ET-BPT', 'ET-POL', 'ET-TRL'}:
        raise ValueError('three smoke targets required')
    for value in smoke.values():
        if not re.fullmatch(r'[a-z][a-z0-9_]*', value['target']) or not value['filter']:
            raise ValueError('explicit Cargo smoke target/filter required')
    source = extract(archive, destination, expected)
    env = dict(os.environ)
    env.pop('CARGO_TARGET_DIR', None)
    env.update(CARGO_INCREMENTAL='0', CARGO_BUILD_JOBS='1',
               CARGO_PROFILE_DEV_DEBUG='0', CARGO_PROFILE_TEST_DEBUG='0')
    logs = destination / 'build-logs'
    logs.mkdir()
    commands = []

    # Releases before the single workspace keep one Cargo workspace per product.
    unified = (source / 'crates').is_dir() and (source / 'Cargo.toml').is_file()
    target = source / 'target' if unified else source / 'plugness/target'

    def cargo(workspace, arguments, name):
        if unified and workspace == 'test-hosts':
            arguments = ['-p' if a == '--workspace' else a for a in arguments]
            arguments.insert(arguments.index('-p') + 1, 'plugness-test-hosts')
        manifest = source / 'Cargo.toml' if unified else source / workspace / 'Cargo.toml'
        argv = ['cargo', *arguments, '--locked', '--manifest-path', str(manifest)]
        if not online:
            argv.append('--offline')
        log = logs / (name + '.log')
        with log.open('wb') as output:
            result = subprocess.run(argv, cwd=source, env=env, stdout=output,
                                    stderr=subprocess.STDOUT, timeout=3600)
        commands.append({'argv': argv, 'exit_code': result.returncode,
                         'log': str(log), 'log_sha256': digest(log)})
        (destination / 'build.json').write_text(json.dumps(commands, indent=2), encoding='utf-8')
        if result.returncode:
            raise ValueError(f'harness build failed: {name}')
        return log

    cargo('test-hosts', ['build', '--workspace', '--bins'], 'native-host-fixtures')
    cargo('plugness-iac', ['build', '-p', 'iac-protocol', '--bin', 'plugness-frontend-yaml'], 'yaml-fixture')
    cargo('plugness', ['build', '-p', 'plugness-core', '--all-features', '--examples', '--bins'], 'core-fixtures')
    cargo('plugness', ['build', '-p', 'plugness-conformance', '--example', 'validate_vectors'], 'validator')
    # The native Reader and Hook conformance cases share the session test target.
    targets = sorted({v['target'] for v in smoke.values()} | {'session_e2e', 'frontend_process'})
    arguments = ['test', '-p', 'plugness-core', '--all-features', '--no-run', '--message-format=json']
    for target in targets:
        arguments.extend(['--test', target])
    log = cargo('plugness', arguments, 'smoke-fixtures')
    executables = {}
    for line in log.read_text(encoding='utf-8', errors='replace').splitlines():
        try:
            message = json.loads(line)
        except ValueError:
            continue
        if (message.get('reason') == 'compiler-artifact' and message.get('executable')
                and message.get('target', {}).get('kind') == ['test']):
            executables[message['target']['name']] = str(Path(message['executable']).resolve(strict=True))
    if not set(targets) <= set(executables):
        raise ValueError('Cargo omitted requested test executable')
    suffix = '.exe' if os.name == 'nt' else ''
    examples = target / 'debug/examples'
    result = {key: str((examples / (name + suffix)).resolve(strict=True)) for key, name in
              [('rust_runner', 'conformance_vectors'), ('reader_rust', 'reader_vectors'),
               ('validator', 'validate_vectors'), ('runtime', 'scenario-runtime')]}
    result.update(source_root=str(source), session_tests=executables['session_e2e'],
                  frontend_tests=executables['frontend_process'],
                  hook_core=str((target / 'debug' / ('plugness' + suffix)).resolve(strict=True)),
                  smoke_source_sha256=expected,
                  smoke={name: {'executable': executables[value['target']], 'filter': value['filter']}
                         for name, value in smoke.items()}, build_commands=commands)
    result['harness_sha256'] = {key: digest(value) for key, value in result.items()
                                if key in ('rust_runner', 'reader_rust', 'validator', 'runtime', 'session_tests', 'frontend_tests', 'hook_core')}
    return result
