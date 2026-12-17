# Building and Releasing Packages

This guide covers how the three Plugness repositories are versioned, built locally, and published to GitHub Releases, PyPI, and npm.

## Repository Ownership

Each repository owns its Cargo workspace, version number, and release tags. All three repositories use GitHub owner `eastlighting1`, workflow `release.yml`, and the `pypi` environment for PyPI trusted publishing (configure [pending publishers](https://pypi.org/manage/account/publishing/) for new projects).

| Repository | PyPI Packages | npm Packages | Python Metadata |
| --- | --- | --- | --- |
| `Plugness` | `plugness`, `plugness-core` | `plugness`, `plugness-core` | `bindings/python/plugness/pyproject.toml`, `bindings/python/plugness-core/pyproject.toml` |
| `Plugness-IaC` | `plugness-iac` | `plugness-iac` | `bindings/python/pyproject.toml` |
| `Plugness-Onto` | `plugness-onto` | `plugness-onto` | `bindings/python/pyproject.toml` |

- Packaging scripts stage each `pyproject.toml` unchanged alongside its README and compiled binaries.
- npm packages use `release.yml` with no GitHub Actions environment. For a new package name, reserve it via npm staged publishing, configure GitHub trusted publishing with direct publish permission for `release.yml`, and do not promote the placeholder manually.
- Core owns the CLI and IPC module; the `plugness` metapackage pulls in both frontend plugins. Each plugin ships its own executable hash file, and the runtime verifies the binary against that file on startup.

## Releasing a Frontend Patch (`Plugness-IaC` or `Plugness-Onto`)

1. Bump the repository's workspace version and `Cargo.lock` (keep IR and FEP compatibility within the `0.1.x` line).
2. Run `python assemble.py` and verify the test suite passes.
3. Push `main`, then push a release tag on the tested commit.
4. For `Plugness-Onto`, pinned IaC build dependencies only change when deliberately refreshed.

Users with locked environments can update a single plugin with:

```sh
# Python (uv)
uv lock --upgrade-package plugness-iac
uv sync

# Node.js (npm)
npm update plugness-iac
```

## Releasing Core (`Plugness`)

1. Update the Cargo workspace version, `Cargo.lock`, Python manifests (including the metapackage pin), and Node manifests (`bindings/node/package.json` and `bindings/node/core.json`) together.
2. Keep pinned frontend source revisions unchanged unless you are intentionally refreshing the bundled Windows ZIP snapshot.
3. If you edited `README.md`, run `python tools/release/package-readme.py` so the registry package descriptions stay in sync.
4. Push `main` and wait for CI to pass on that exact commit, then push the release tag.
   - Pushing `main` runs CI only.
   - Pushing a stable Core tag runs tests, builds release artifacts, verifies installed CLIs against the example project, creates the GitHub Release, and publishes to PyPI and npm.
5. Verify the GitHub Release and both registry jobs. If a registry publish job fails due to authorization, fix the configuration and use **Re-run failed jobs** while the workflow artifact is still available. Never re-publish an existing version with different bytes.

### Manual Verification and PyPI Retry

- **Dry-run verification**: Trigger `release.yml` manually from `main` with an existing tag and **Publish** unchecked.
- **Retry PyPI only**: Trigger `release.yml` from `main` with the existing tag, check **Publish**, and paste the SHA-256 digest of the published `SHA256SUMS.txt` into `pypi_retry_sha256`. This skips the build, GitHub Release creation, and npm publish. Leave `pypi_retry_sha256` empty for normal runs.

## Local Build (Windows x64)

Run from a fresh checkout with **PowerShell 7** after running `python assemble.py`:

```powershell
./tools/release/build-m3-bundle.ps1 -Release -Online -Out ./dist/win-x64
python tools/release/package-readme.py
python tools/release/node-packages.py dist/win-x64 dist
python tools/release/python-wheels.py dist/win-x64 dist
python -m pip download --only-binary=:all: --no-deps -d dist "plugness-iac>=0.1.6,<0.2" "plugness-onto>=0.1.6,<0.2"
python tools/release/test-python-wheels.py dist
./tools/release/check-node.ps1 -Packages dist -Plugins check-plugins
```
