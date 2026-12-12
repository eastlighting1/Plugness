"""Refresh Cargo freshness metadata after deterministic (epoch-mtime) tar updates."""
import argparse, hashlib, json, os, tarfile, time
from pathlib import Path
ap=argparse.ArgumentParser();ap.add_argument('before');ap.add_argument('after');ap.add_argument('root');ap.add_argument('--report',required=True);args=ap.parse_args()
def inventory(path):
    with tarfile.open(path) as archive:
        return {row['path']:row['sha256'] for row in json.load(archive.extractfile('Implement/SOURCE-INVENTORY.json'))}
before,after=inventory(args.before),inventory(args.after)
root=Path(args.root).resolve();changes=[]
for name,digest in after.items():
    if before.get(name)==digest: continue
    path=(root/name).resolve()
    if not path.is_relative_to(root):raise ValueError('Inventory path escapes source')
    if hashlib.sha256(path.read_bytes()).hexdigest()!=digest:raise ValueError(f'Staged bytes mismatch: {name}')
    os.utime(path,ns=(time.time_ns(),time.time_ns()));changes.append(name)
Path(args.report).write_text(json.dumps({'schema':1,'reason':'Deterministic tar mtimes are zero; force Cargo to observe changed source bytes after archive overlay','changed_files':changes,'removed_files':sorted(set(before)-set(after))},indent=2),encoding='utf-8')
print(f'Refreshed freshness metadata for {len(changes)} changed source files; source bytes unchanged')
