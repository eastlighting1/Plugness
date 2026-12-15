"""Build the Windows Python distributions from one verified release bundle."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]
PYTHON = ROOT / "bindings/python"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]
COMPONENTS = {
    "plugness-core": ["plugness.exe", "hosts"],
    "plugness": [],
}


def build(bundle, out):
    inventory = json.loads((bundle / "bundle.json").read_text("utf8"))
    if inventory["version"] != VERSION or inventory["platform"] != "windows-x64":
        raise ValueError("Bundle version or platform mismatch")
    for name in COMPONENTS:
        project = tomllib.loads((PYTHON / name / "pyproject.toml").read_text("utf8"))["project"]
        if (project["name"], project["version"]) != (name, VERSION):
            raise ValueError(f"{name} metadata differs from the release")
        if name == "plugness" and project["dependencies"] != [f"plugness-core[all]=={VERSION}"]:
            raise ValueError("The metapackage must select the matching Core release")
    hashes = {item["file"]: item["sha256"] for item in inventory["artifacts"]}
    for files in COMPONENTS.values():
        for name in files:
            if name.endswith(".exe") and hashlib.sha256((bundle / name).read_bytes()).hexdigest() != hashes[name]:
                raise ValueError(f"Incorrect bundle hash for {name}")
    out.mkdir(exist_ok=True, parents=True)
    for name, files in COMPONENTS.items():
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            shutil.copy(ROOT / "dist/registry/README.md", stage)
            shutil.copy(PYTHON / "setup.py", stage)
            dest = stage / "plugness/bin"
            dest.mkdir(parents=True)
            if name == "plugness-core":
                (dest / "frontends.lock").write_bytes(
                    b'{"formatVersion":1,"frontends":[],"perFrontendLocks":true}')
                shutil.copy(PYTHON / "plugness/__init__.py", dest.parent)
            for item in files:
                if (bundle / item).is_dir():
                    shutil.copytree(bundle / item, dest / item)
                else:
                    shutil.copy(bundle / item, dest / item)
            # Each distribution owns its notices, even when installed together.
            notices = dest / name
            notices.mkdir()
            for item in ("LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES.json"):
                shutil.copy(bundle / item, notices)
            shutil.copy(PYTHON / name / "pyproject.toml", stage)
            subprocess.run([sys.executable, "-m", "pip", "wheel", "--no-deps",
                            "--wheel-dir", str(out.resolve()), str(stage)], check=True)


if __name__ == "__main__":
    build(Path(sys.argv[1]), Path(sys.argv[2]))
