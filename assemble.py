"""Restore the matching source workspace in a clean checkout, without overwriting files."""
from pathlib import Path
import subprocess, tempfile, shutil, time
root=Path(__file__).resolve().parent
def clone(name,tag,tmp):
    # One stalled connection must not fail the job: give up on it early and try again.
    for attempt in range(1,5):
        src=Path(tmp)/str(attempt)/name
        try:
            subprocess.run(['git','-c','core.autocrlf=false','clone','--depth','1','--branch',tag,'https://github.com/eastlighting1/'+name+'.git',str(src)],check=True,timeout=120)
            return src
        except (subprocess.CalledProcessError,subprocess.TimeoutExpired) as error:
            if attempt==4: raise
            print(f'{name}: attempt {attempt} failed ({type(error).__name__}); trying again',flush=True)
            time.sleep(10*attempt)
# Integration fixtures for CI and the self-contained npm/ZIP snapshots.
for name, tag in {"plugness-iac": "v0.1.5", "plugness-onto": "v0.1.5"}.items():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        src=clone(name,tag,tmp)
        for f in src.rglob('*'):
            rel=f.relative_to(src)
            if rel.parts[0]=='.git' or str(rel) in ('assemble.py','README.md','README.ko.md','.gitignore') or not f.is_file(): continue
            dest=root/rel
            if dest.exists():
                if dest.read_bytes()!=f.read_bytes(): raise RuntimeError(str(rel))
                continue
            dest.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(f,dest)
