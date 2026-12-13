"""Offline installation matrix for the exact release tarballs."""
from pathlib import Path
import json
import shutil
import subprocess
import sys
import tempfile

packages = Path(sys.argv[1]).resolve()
plugins = Path(sys.argv[2]).resolve()
npm = shutil.which("npm.cmd") or "npm"
core = next(packages.glob("plugness-core-*.tgz"))
full = next(packages.glob("plugness-[0-9]*.tgz"))
iac = next(plugins.glob("plugness-iac-*.tgz"))
onto = next(plugins.glob("plugness-onto-*.tgz"))
example = Path(__file__).resolve().parents[2] / "examples/direct-ir"
for items in [[core], [core, iac], [core, onto], [core, iac, onto, full]]:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "package.json").write_text('{"private":true}')
        subprocess.run([npm, "install", "--offline", "--ignore-scripts", "--no-audit",
                        "--no-fund", *items], cwd=root, check=True)
        cli = root / "node_modules/.bin/plugness.cmd"
        subprocess.run([cli, "--root", example, "validate", "--ir", "config.json"], check=True)
        name = "plugness" if full in items else "plugness-core"
        subprocess.run(["node", "--input-type=module", "-e",
                        f"import {{Plugness}} from '{name}'; if (!Plugness.open) process.exit(1)"],
                       cwd=root, check=True)
        for frontend, file in [("yaml", iac), ("onto", onto)]:
            project = root / frontend
            project.mkdir()
            cmd = [cli, "--root", project, "--json"]
            init = subprocess.run([*cmd, "init", "--frontend", frontend], capture_output=True)
            assert (init.returncode == 0) == (file in items), (init.stdout, init.stderr)
            if file in items:
                data = json.loads(subprocess.check_output([*cmd, "validate"]))["data"]
                assert data["frontend"]["name"] == frontend
        if full in items:
            subprocess.run(["node", "--input-type=module", "-e",
                            "import {Plugness} from 'plugness'; "
                            "const client = await Plugness.open('./yaml'); await client.close();"],
                           cwd=root, timeout=45, check=True)
            binary = root / "node_modules/plugness-iac/bin/plugness-frontend-yaml.exe"
            with binary.open("ab") as f:
                f.write(b"corrupt")
            result = subprocess.run([cli, "--json", "--root", root / "yaml", "validate",
                                     "--frontend", "yaml"], capture_output=True)
            assert result.returncode == 3 and json.loads(result.stdout)["data"]["reason"] == "frontend_hash_mismatch"
        print([item.name for item in items], "OK", flush=True)
