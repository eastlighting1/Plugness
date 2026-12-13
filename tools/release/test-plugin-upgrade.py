"""Check a local IaC-only upgrade, then ensure tampering is rejected."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys
import tempfile

base, update = (Path(arg).resolve() for arg in sys.argv[1:])
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    env = root / ".venv"
    folder = env / "Lib/site-packages/plugness/bin"
    project = root / "project"
    project.mkdir()

    def install(wheels, package):
        subprocess.run(["uv", "pip", "install", "--no-cache", "--offline", "--no-index",
                        "--link-mode", "copy", "--python", env / "Scripts/python.exe",
                        "--find-links", wheels, package], check=True)

    def cli(op, frontend, expected=0):
        run = subprocess.run([env / "Scripts/plugness.exe", "--root", project, "--json",
                              op, "--frontend", frontend], capture_output=True, timeout=60)
        assert run.returncode == expected, (run.stdout, run.stderr)
        return json.loads(run.stdout)["data"]

    def hashes():
        return {p: hashlib.sha256(p.read_bytes()).digest() for p in folder.rglob("*")
                if p.is_file() and p.name not in ("yaml.lock", "plugness-frontend-yaml.exe")
                and "plugness-iac" not in p.parts}

    subprocess.run(["uv", "venv", "--no-cache", "--offline", env], check=True)
    install(base, "plugness")
    cli("init", "yaml")
    old = cli("validate", "yaml")["frontend"]
    before = hashes()
    install(update, str(next(update.glob("plugness_iac-*.whl"))))
    new = cli("validate", "yaml")["frontend"]
    assert old["version"] != new["version"] and old["binarySha256"] != new["binarySha256"]
    assert hashes() == before
    with (folder / "plugness-frontend-yaml.exe").open("ab") as f:
        f.write(b"tamper")
    assert cli("validate", "yaml", 3)["reason"] == "frontend_hash_mismatch"
    print(old["version"], "->", new["version"], "Core/Onto unchanged, tampering rejected")
