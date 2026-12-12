"""Deterministic, buildable source distribution (no binary packaging or telemetry)."""
import argparse, hashlib, io, json, os, tarfile
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
DIRS = {'bindings','ci','conformance','crates','docs','eval','fuzz','hosts','plugness-iac','plugness-onto','spec','tools','vendor'}
SKIP = {'node_modules','__pycache__','.git','.toolchains','.uv-cache','.runs','.pytest_cache','.mypy_cache','.ruff_cache','.venv'}
# Handover/acceptance prose and structural catalogues travel with source, and .gitignore keeps the same set.
# Runtime trees, logs and archive/build reports are verification evidence: see tools/release/evidence-bundle.py.
TRACKING_CATALOGUES = {'baseline.json','compatibility-matrix.json','m0-requirement-coverage.json','M6-ONT-CATALOG.json','M7-COVERAGE.json','M7-COVERAGE-PHI-review.json','M7-COVERAGE-NFR-review.json','M7-COVERAGE-terminology.json'}
def tracking_kept(path):
    return path.parent == ROOT / 'tracking' and path.is_file() and (path.suffix == '.md' or path.name in TRACKING_CATALOGUES)
def sources():
    for base in sorted(ROOT.iterdir()):
        if base.is_file() and (base.suffix == '.md' or base.name.startswith('LICENSE') or base.name in ('.gitignore', 'Cargo.toml', 'Cargo.lock')):
            yield base
        elif base.is_dir() and base.name == 'tracking':
            yield from sorted(p for p in base.iterdir() if tracking_kept(p))
        elif base.is_dir() and base.name in DIRS:
            for directory, dirs, files in os.walk(base, followlinks=False):
                dirs[:] = sorted(d for d in dirs if d not in SKIP and not d.startswith('target') and (Path(directory)/d).relative_to(ROOT).as_posix() not in {'plugness-iac/evidence','eval/planned','eval/results'})
                for name in dirs:
                    directory_path = Path(directory) / name
                    if directory_path.is_symlink() or directory_path.is_junction():
                        raise ValueError(f'Directory link requires explicit distribution review: {directory_path}')
                for name in sorted(files):
                    path = Path(directory) / name
                    if path.is_symlink(): raise ValueError(f'Symlink requires explicit distribution review: {path}')
                    if path.suffix not in {'.pyc','.exe','.dll','.pdb','.log'} and path.relative_to(ROOT).as_posix() != 'eval/report.md': yield path

def main():
    ap=argparse.ArgumentParser(); ap.add_argument('--out',required=True); args=ap.parse_args()
    out=Path(args.out).resolve()
    if not out.is_relative_to(ROOT): raise ValueError('Output must be below Implement')
    if out.exists(): raise ValueError('Output already exists')
    out.parent.mkdir(parents=True, exist_ok=True)
    inventory=[]
    with tarfile.open(out,'w',format=tarfile.PAX_FORMAT) as archive:
        for path in sorted(sources()):
            data=path.read_bytes(); rel=path.relative_to(ROOT).as_posix()
            info=tarfile.TarInfo('Implement/'+rel); info.size=len(data); info.mtime=0
            info.mode=0o755 if path.suffix=='.sh' else 0o644
            archive.addfile(info,io.BytesIO(data))
            inventory.append({'path':rel,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)})
        data=(json.dumps(inventory,ensure_ascii=False,sort_keys=True,separators=(',',':'))+'\n').encode()
        info=tarfile.TarInfo('Implement/SOURCE-INVENTORY.json'); info.size=len(data); info.mode=0o644
        archive.addfile(info,io.BytesIO(data))
    print(json.dumps({'archive':str(out),'sha256':hashlib.sha256(out.read_bytes()).hexdigest(),'files':len(inventory),'bytes':out.stat().st_size}))
if __name__=='__main__': main()
