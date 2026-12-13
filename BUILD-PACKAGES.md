## Independent releases

Each repository owns its workspace, version and release tag. Use owner `eastlighting1`, workflow `release.yml`, and environment `pypi` in each repository. Configure [pending publishers](https://pypi.org/manage/account/publishing/) for new projects.

| Repository | PyPI projects |
| --- | --- |
| Plugness | plugness, plugness-core |
| Plugness-IaC | plugness-iac |
| Plugness-Onto | plugness-onto |

Python metadata lives in `bindings/python/plugness/pyproject.toml` and `bindings/python/plugness-core/pyproject.toml` here, and in `bindings/python/pyproject.toml` in each frontend repository. When changing versions, update the corresponding manifests and the metapackage pin for a Core release. The packaging scripts stage each manifest unchanged with the README and binary assets.

Each npm package uses its owning repository, release.yml and no environment. For new names use npm staged publishing to reserve the name, then configure GitHub trusted publishing with direct publish permission for release.yml. Do not promote the placeholder manually. Retry only failed npm jobs after linking the publishers. For the initial transition publish the frontend wheels (0.1.6) before Core (0.1.5). The Core workflow downloads compatible plugins for tests only. The plugins require Core to become installable.

For an IaC patch, update just Plugness-IaC's workspace version and Cargo.lock. Run `python assemble.py`, test, push main, and tag the tested commit. Onto follows the same process. Its pinned IaC libraries are build dependencies and change only when deliberately refreshed. Maintain IR and FEP compatibility within the 0.1 line.

Core owns the CLI and IPC module. The metapackage installs both plugins. Each plugin owns its hash file. The runtime detects executable changes relative to that file. Trust in the installed package itself comes from the installer. Update a locked project with `uv lock --upgrade-package plugness-iac` and `uv sync`. For bundled 0.1.4, uninstall the old distribution first or use a fresh environment to avoid overlapping CLI paths.

The ZIP is a snapshot built from pinned frontend sources. On npm the plugness metapackage requires both plugins, and plugness-core accepts optional peers. Update the npm versions in bindings/node/package.json and, for Core, bindings/node/core.json. A locked application can update just one plugin with `npm update plugness-iac`.

### First release and verification

For a manual verification run, select main and an existing release tag with Publish unchecked. Stable Core tags publish automatically.

To retry PyPI alone after a GitHub release, run Release from main with the existing tag, check Publish and supply the SHA256 of the entire `SHA256SUMS.txt` file in `pypi_retry_sha256`. This skips the build, GitHub release creation and npm. Leave this field empty for normal runs.

### Subsequent Core versions

1. Update the Cargo workspace, lockfile, Python and Node versions together. Use a stable version such as `0.1.5`.
2. Keep frontend source pins unchanged unless refreshing the bundled snapshot.
3. Run `python tools/release/package-readme.py` after editing the main README. Release regenerates both registry descriptions. Push Core main and wait for CI to pass on that exact commit before pushing the Core tag. This triggers tests, the production build, checks of both installed CLIs against the example project and publication. A normal push to main runs CI only.
4. Check the GitHub Release and both registry jobs. If a registry fails, fix authorization and use **Re-run failed jobs** on the original run while its artifact is available. Repeating the whole run for an existing release will fail at GitHub Release creation. Never replace an already published version with different bytes.

## Local build

Build with PowerShell 7 on Windows x64 after assembling the workspace. Use a fresh checkout.

~~~powershell
./tools/release/build-m3-bundle.ps1 -Release -Online -Out ./dist/win-x64
python tools/release/package-readme.py
python tools/release/node-packages.py dist/win-x64 dist
python tools/release/python-wheels.py dist/win-x64 dist
python -m pip download --only-binary=:all: --no-deps -d dist "plugness-iac>=0.1.6,<0.2" "plugness-onto>=0.1.6,<0.2"
python tools/release/test-python-wheels.py dist
./tools/release/check-node.ps1 -Packages dist -Plugins check-plugins
~~~
