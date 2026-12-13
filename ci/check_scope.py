"""Limit fast paths to known files. Unknown changes always run Rust checks."""
import json
import os
import subprocess


def plan(files, full):
    rust = full or not files
    packages = False
    for path in files:
        if path in {"README.md", "README.ko.md", "BUILD-PACKAGES.md", "CONTRIBUTING.md"}:
            continue
        if path.startswith("docs/") and path.endswith(".md"):
            continue
        if path.startswith(("bindings/python/", "bindings/node/")) or path in {
            "tools/release/python-wheels.py", "tools/release/test-python-wheels.py",
            "tools/release/package-readme.py", "tools/release/node-packages.py",
            "tools/release/test-node-packages.py", "tools/release/check-node.ps1",
        }:
            packages = True
        else:
            rust = True
    suites = [("ubuntu", "full"), ("windows", "full")] if full else [
        ("ubuntu", "core"), ("windows", "unit"), ("windows", "integration")]
    return dict(rust=rust, packages=not full and (rust or packages),
                matrix=[dict(os=os_name + "-latest", suite=name) for os_name, name in suites])


if __name__ == "__main__":
    base = os.environ.get("BASE")
    full = os.environ["FULL"] == "true"
    files = []
    if not full and base and base.strip("0"):
        diff = subprocess.run(["git", "diff", "--no-renames", "--name-only", "-z", base, "HEAD"],
                              capture_output=True)
        if diff.returncode == 0:
            files = os.fsdecode(diff.stdout).strip("\0").split("\0")
    checks = plan(files, full)
    print(checks)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf8") as output:
        for key, value in checks.items():
            print(f"{key}={json.dumps(value)}", file=output)
