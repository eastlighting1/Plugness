"""Restore the matching source workspace in a clean checkout, without overwriting files."""
from pathlib import Path
import subprocess, tempfile, shutil, tomllib
root=Path(__file__).resolve().parent
tag = "v" + tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
for name in ["plugness-iac","plugness-onto"]:
    with tempfile.TemporaryDirectory() as tmp:
        src=Path(tmp)/name
        subprocess.run(['git','-c','core.autocrlf=false','clone','--depth','1','--branch',tag,'https://github.com/eastlighting1/'+name+'.git',str(src)],check=True)
        for f in src.rglob('*'):
            rel=f.relative_to(src)
            if rel.parts[0]=='.git' or str(rel) in ('assemble.py','README.md','README.ko.md','.gitignore') or not f.is_file(): continue
            dest=root/rel
            if dest.exists():
                if dest.read_bytes()!=f.read_bytes(): raise RuntimeError(str(rel))
                continue
            dest.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(f,dest)

# The immutable v0.1.0 frontend test predates the shared workspace layout.
if tag == 'v0.1.0':
    test = root / 'crates/plugness-frontend-onto/tests/dual_frontend.rs'
    test.write_bytes(test.read_bytes().replace(b'../../../docs/guides/', b'../../docs/user/'))
