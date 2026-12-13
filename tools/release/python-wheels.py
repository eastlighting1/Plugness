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
PROJECT = (PYTHON / "pyproject.toml").read_text("utf8")
VERSION = tomllib.loads(PROJECT)["project"]["version"]
COMPONENTS = {
    "plugness-core": ["plugness.exe", "hosts"],
    "plugness": [],
}


def metadata(name):
    if name == "plugness":
        return PROJECT.split("[project.scripts]")[0].replace(
            "[project.urls]", f'dependencies = ["plugness-core[all]=={VERSION}"]\n[project.urls]'
        ) + "[tool.setuptools]\npackages = []\n"
    core = PROJECT.replace('name = "plugness"', 'name = "plugness-core"')
    return core + """
[project.optional-dependencies]
iac = ["plugness-iac>=0.1.6,<0.2"]
onto = ["plugness-onto>=0.1.6,<0.2"]
all = ["plugness-iac>=0.1.6,<0.2", "plugness-onto>=0.1.6,<0.2"]
"""


def build(bundle, out):
    inventory = json.loads((bundle / "bundle.json").read_text("utf8"))
    if inventory["version"] != VERSION or inventory["platform"] != "windows-x64":
        raise ValueError("Bundle version or platform mismatch")
    hashes = {item["file"]: item["sha256"] for item in inventory["artifacts"]}
    for files in COMPONENTS.values():
        for name in files:
            if name.endswith(".exe") and hashlib.sha256((bundle / name).read_bytes()).hexdigest() != hashes[name]:
                raise ValueError(f"Incorrect bundle hash for {name}")
    out.mkdir(exist_ok=True, parents=True)
    for name, files in COMPONENTS.items():
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp)
            shutil.copy(PYTHON / "README.md", stage)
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
            config = metadata(name).replace('"bin/*"', f'"bin/*", "bin/{name}/*"')
            (stage / "pyproject.toml").write_text(config, encoding="utf8")
            subprocess.run([sys.executable, "-m", "pip", "wheel", "--no-deps",
                            "--wheel-dir", str(out.resolve()), str(stage)], check=True)


if __name__ == "__main__":
    build(Path(sys.argv[1]), Path(sys.argv[2]))
