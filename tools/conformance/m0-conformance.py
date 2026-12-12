"""Python caller of the Rust test adapter, not an independent IR implementation."""
import json
from pathlib import Path
import subprocess
import sys


def main():
    if len(sys.argv) != 2:
        raise ValueError('Usage: m0-conformance.py <adapter executable>')
    binary = str(Path(sys.argv[1]).resolve())
    directory = Path(__file__).resolve().parents[2] / 'conformance/core/m0'
    results = []
    for path in sorted(directory.glob('*.json')):
        raw = path.read_bytes()
        fixture = json.loads(raw)
        if fixture['schema'] != 1 or not fixture['id'] or not fixture['requirements']:
            raise ValueError(f'Invalid fixture: {path}')
        operation = fixture.get('operation', 'canonical')
        if operation not in ('canonical', 'normalize_spec', 'decision_gates'):
            raise ValueError(f'Unsupported operation: {operation}')
        child = subprocess.run([binary], input=raw, capture_output=True, timeout=10, check=True)
        actual = json.loads(child.stdout)
        expected = ({'canonical': fixture['canonical'], 'sha256': fixture['sha256']}
                    if operation == 'canonical' else fixture['expected'])
        if actual != expected:
            raise ValueError(f"Result mismatch: {fixture['id']}")
        results.append({'id': fixture['id'], 'requirements': fixture['requirements'], 'status': 'passed'})
    if not results:
        raise ValueError('Empty corpus')
    print(json.dumps({'schema': 1, 'runner': 'python-to-rust-test-adapter', 'results': results}, indent=2))


if __name__ == '__main__':
    main()
