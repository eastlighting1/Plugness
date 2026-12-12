"""Evidence bundle: tracking/ splits into repository records and the release asset, deterministically."""
import fnmatch, hashlib, importlib.machinery, importlib.util, subprocess, tarfile, tempfile, unittest
from pathlib import Path
loader = importlib.machinery.SourceFileLoader('evidence', str(Path(__file__).with_name('evidence-bundle.py')))
spec = importlib.util.spec_from_loader(loader.name, loader); m = importlib.util.module_from_spec(spec); loader.exec_module(m)

def tree(root):
    files = {
        'tracking/README.md': b'# records\n', 'tracking/baseline.json': b'{}\n', 'tracking/M7-performance.json': b'{"ms":1}\n',
        'tracking/run.log': b'ok\n', 'tracking/host-probes/claude/a.json': b'[]\n', 'tracking/host-probes/tool.exe': b'MZ',
        'tracking/m3-product-abc/result.json': b'{}\n', 'tracking/cleanup-1/x.txt': b'x\n',
    }
    for name, data in files.items():
        path = root / name; path.parent.mkdir(parents=True, exist_ok=True); path.write_bytes(data)

class Bundle(unittest.TestCase):
    def test_partition_keeps_records_and_drops_binaries_and_scratch(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory); tree(root)
            self.assertEqual([p.relative_to(root).as_posix() for p in m.evidence(root)],
                             ['tracking/M7-performance.json', 'tracking/host-probes/claude/a.json', 'tracking/run.log'])

    def test_build_is_deterministic_and_verifies(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory); tree(root)
            first, second = root / 'a.tar.gz', root / 'b.tar.gz'
            m.build(first, root); m.build(second, root)
            self.assertEqual(first.read_bytes(), second.read_bytes())
            inventory = m.read(first)
            self.assertEqual(len(inventory), 3)
            digest = hashlib.sha256(first.read_bytes()).hexdigest()
            text = m.summary('0.0.0', first.name, digest, inventory)
            summary = root / 'summary.md'; summary.write_text(text, encoding='utf-8')
            self.assertEqual(m.recorded_digest(summary), digest)

    def test_account_name_is_redacted_in_utf8_and_utf16(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory); tree(root)
            original = b'{"p":"C:\\\\Users\\\\Someone\\\\x"}'
            (root / 'tracking/a.json').write_bytes(original)
            (root / 'tracking/b.txt').write_bytes('C:\\Users\\someone\\x'.encode('utf-16'))
            archive = root / 'a.tar.gz'; m.build(archive, root, names=['someone'])
            rows = {row['path']: row for row in m.read(archive)}
            with tarfile.open(archive) as stream:
                for name in ('tracking/a.json', 'tracking/b.txt'):
                    data = stream.extractfile('Implement/' + name).read().lower()
                    self.assertNotIn(b'someone', data); self.assertNotIn('someone'.encode('utf-16-le'), data)
            self.assertEqual(rows['tracking/a.json']['redacted_from_sha256'], hashlib.sha256(original).hexdigest())
            self.assertNotIn('redacted_from_sha256', rows['tracking/run.log'])

    def test_repository_split_matches_source_distribution_and_gitignore(self):
        shipped = {p.relative_to(m.ROOT).as_posix() for p in m.source_distribution.sources() if p.relative_to(m.ROOT).parts[0] == 'tracking'}
        top = [p for p in (m.ROOT / 'tracking').iterdir() if p.is_file()]
        self.assertEqual(shipped, {p.relative_to(m.ROOT).as_posix() for p in top if m.kept(p)})
        sample = sorted(shipped)[:20] + [p.relative_to(m.ROOT).as_posix() for p in m.evidence()[:20]]
        ignored = subprocess.run(['git', 'check-ignore', '--no-index', '--stdin'], cwd=m.ROOT, input='\n'.join(sample).encode(), capture_output=True).stdout.decode().split()
        for name in sample:
            self.assertEqual(name in ignored, name not in shipped, name)

    def test_bundle_is_what_git_would_track_without_the_tracking_rule(self):
        # The bundle mirrors the repository-wide ignore rules; git computes the same set independently.
        lines = (m.ROOT / '.gitignore').read_text(encoding='utf-8').splitlines()
        rules = [line for line in lines if 'tracking' not in line]
        with tempfile.TemporaryDirectory() as directory:
            excludes = Path(directory) / 'exclude'; excludes.write_text('\n'.join(rules) + '\n', encoding='utf-8')
            listed = subprocess.run(['git', '-c', 'core.quotepath=off', 'ls-files', '--others', '--exclude-from=' + str(excludes), '-z', '--', 'tracking'],
                                    cwd=m.ROOT, capture_output=True, check=True).stdout.decode('utf-8').split('\0')
        expected = sorted(name for name in listed if name
                          and Path(name).suffix.lower() not in m.BINARY_SUFFIXES
                          and not m.kept(m.ROOT / name)
                          and not (name.count('/') > 1 and any(fnmatch.fnmatchcase(name.split('/')[1], pattern) for pattern in m.SCRATCH_DIRS)))
        self.assertEqual([p.relative_to(m.ROOT).as_posix() for p in m.evidence()], expected)

if __name__ == '__main__':
    unittest.main()
