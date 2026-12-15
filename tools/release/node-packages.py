"""Build the two Core-owned npm tarballs from a verified Windows bundle."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib

root = Path(__file__).resolve().parents[2]
node = root / "bindings/node"
bundle, output = (Path(p).resolve() for p in sys.argv[1:])
version = tomllib.loads((root / "Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]
output.mkdir(exist_ok=True, parents=True)
for name, manifest in [("plugness-core", "core.json"), ("plugness", "package.json")]:
    metadata = json.loads((node / manifest).read_text())
    if (metadata["name"], metadata["version"]) != (name, version):
        raise ValueError(f"Unexpected metadata for {name}")
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp)
        shutil.copy(node / manifest, stage / "package.json")
        shutil.copy(root / "dist/registry/README.md", stage)
        for license in ["LICENSE-APACHE", "LICENSE-MIT"]:
            shutil.copy(root / license, stage)
        if name == "plugness-core":
            for item in ["cli.mjs", "runtime.mjs", "index.mjs", "index.d.ts"]:
                shutil.copy(node / item, stage)
            dest = stage / "bin"
            shutil.copytree(bundle / "hosts", dest / "hosts")
            for item in ["plugness.exe", "THIRD-PARTY-NOTICES.json"]:
                shutil.copy(bundle / item, dest)
            (dest / "frontends.lock").write_bytes(
                b'{"formatVersion":1,"frontends":[],"perFrontendLocks":true}')
        else:
            (stage / "cli.mjs").write_bytes(b"#!/usr/bin/env node\nimport 'plugness-core/cli';\n")
            for item in ["index.mjs", "index.d.ts"]:
                (stage / item).write_text("export * from 'plugness-core';\n")
        subprocess.run([shutil.which("npm.cmd") or "npm", "pack", "--ignore-scripts",
                        "--pack-destination", str(output)], cwd=stage, check=True)
