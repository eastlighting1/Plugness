"""Exercise each Windows wheel combination in an isolated environment."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import venv

ROOT = Path(__file__).resolve().parents[2]
wheels = Path(sys.argv[1]).resolve()
for package, expected in [
    ("plugness-core", set()),
    ("plugness-core[iac]", {"yaml"}),
    ("plugness-core[onto]", {"onto"}),
    ("plugness-core[all]", {"yaml", "onto"}),
    ("plugness", {"yaml", "onto"}),
]:
    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp)
        scripts = project / ".venv/Scripts"
        if "--uv" in sys.argv:
            subprocess.run(["uv", "init", "--name", "plugness-smoke", "--bare", "--no-workspace", "--python",
                            sys.executable, str(project)], check=True)
            subprocess.run(["uv", "add", "--offline", "--no-index", "--find-links",
                            str(wheels), package], cwd=project, check=True)
        else:
            venv.create(project / ".venv", with_pip=True)
            subprocess.run([scripts / "python.exe", "-m", "pip", "install", "--no-index",
                            "--find-links", str(wheels), package], check=True)
        folder = project / ".venv/Lib/site-packages/plugness/bin"
        env = dict(os.environ, PATH=str(scripts))
        def cli(root, *args):
            run = subprocess.run([scripts / "plugness.exe", "--json", "--root", root, *args],
                                 cwd=project, env=env, capture_output=True, timeout=60)
            assert run.stdout, run.stderr
            return run.returncode, json.loads(run.stdout)["data"]

        ir = project / "ir"
        shutil.copytree(ROOT / "examples/direct-ir", ir)
        code, data = cli(ir, "validate", "--ir", "config.json")
        assert code == 0 and data["frontend"]["name"] == "ir", data
        subprocess.run([scripts / "plugness.exe", "validate", "--ir", "config.json"],
                       cwd=ir, env=env, check=True, timeout=60)
        for op in ["plan", "apply"]:
            code, result = cli(ir, op, "--ir", "config.json", "--host", "codex",
                               *(["--dry-run"] if op == "apply" else []))
            assert result["inspection"]["snapshot_id"] == data["snapshot_id"], result
            if op == "apply":
                assert result["apply"]["written"] is False
        code, result = cli(ir, "run", "worker", "--brief", "brief.json", "--ir",
                           "config.json", "--host", "codex")
        assert code != 0 and result["reason"] == "host_executable_unavailable", result
        for frontend in ("yaml", "onto"):
            assert (folder / f"plugness-frontend-{frontend}.exe").exists() == (frontend in expected)
            root = project / frontend
            root.mkdir()
            code, result = cli(root, "init", "--frontend", frontend)
            assert (code == 0) == (frontend in expected), result
            if frontend in expected:
                code, result = cli(root, "validate", "--frontend", frontend)
                assert code == 0 and result["frontend"]["name"] == frontend, result
        print(package, "OK", flush=True)
