"""Build the native evaluation executable beside an existing matching bundle.

This command builds only; it never runs a host, model, or evaluation.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--commit', required=True, help='Exact source revision, 40 hexadecimal digits')
    parser.add_argument('--target-dir', type=Path, required=True)
    args = parser.parse_args()
    if not re.fullmatch(r'[0-9a-fA-F]{40}', args.commit):
        parser.error('commit must be an exact revision')
    source = Path(__file__).resolve().parents[1] / 'plugness'
    bundle = args.bundle.resolve(strict=True)
    if not bundle.is_dir() or not (bundle / 'frontends.lock').is_file():
        parser.error('existing bundle with frontends.lock required')
    env = dict(os.environ, PLUGNESS_GIT_COMMIT=args.commit.lower())
    subprocess.run(['cargo', 'build', '--locked', '--release', '-p', 'plugness-core',
                    '--example', 'eval-host-bridge', '--target-dir', str(args.target_dir.resolve())],
                   cwd=source, env=env, check=True)
    name = 'eval-host-bridge' + ('.exe' if os.name == 'nt' else '')
    binary = args.target_dir.resolve() / 'release' / 'examples' / name
    target = bundle / name
    shutil.copy2(binary, target)
    metadata = {'schema': 1, 'executable': name, 'source_commit': args.commit.lower(),
                'sha256': hashlib.sha256(target.read_bytes()).hexdigest(),
                'validation': 'not_run', 'model_invocations': 0}
    (bundle / 'eval-host-bridge.build.json').write_text(json.dumps(metadata, indent=2) + '\n', encoding='utf-8')
    print(json.dumps(metadata))


if __name__ == '__main__':
    main()
