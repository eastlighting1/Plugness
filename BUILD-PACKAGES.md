## Automated releases

[Release](https://github.com/eastlighting1/Plugness/actions/workflows/release.yml) builds the Windows x64 CLI bundle, Python wheel and npm tarball. Only the Core repository publishes packages. Its GitHub Release contains the integrated ZIP, wheel, tarball and checksums. Frontend repositories supply tagged sources.

### One-time registry setup

Use the same GitHub identity for both trusted publishers. The owner is `eastlighting1`, repository `Plugness`, workflow filename `release.yml`. Set the PyPI publisher environment to `pypi` and leave the npm environment blank. The workflow grants each registry job its own OIDC permission.

* [PyPI pending publisher](https://pypi.org/manage/account/publishing/) — register project `plugness` before the first upload. For an existing project configure its Publishing settings instead. [PyPI instructions](https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/).
* [npm trusted publisher](https://docs.npmjs.com/trusted-publishers/) — in package settings select GitHub Actions and enable direct `npm publish`. This workflow uses OIDC only.

### First release and verification

For a manual verification run, select main and an existing release tag with Publish unchecked. Stable Core tags publish automatically.

To retry PyPI alone after a GitHub release, run Release from main with the existing tag, check Publish and supply the original wheel SHA256 from `SHA256SUMS.txt` in `pypi_retry_sha256`. This skips the build, GitHub release creation and npm. Leave this field empty for normal runs.

### Subsequent stable versions

1. Update the Cargo workspace, lockfile, Python and Node versions together. Use a stable version such as `0.1.4`.
2. Push matching `v0.1.4` tags to both frontend repositories first. Keep release tags immutable.
3. Run `python tools/release/package-readme.py` after editing the main README. Release regenerates both registry descriptions. Push Core main and wait for CI to pass on that exact commit before pushing the Core tag. This triggers tests, the production build, checks of both installed CLIs against the example project and publication. A normal push to main runs CI only.
4. Check the GitHub Release and both registry jobs. If a registry fails, fix authorization and use **Re-run failed jobs** on the original run while its artifact is available. Repeating the whole run for an existing release will fail at GitHub Release creation. Never replace an already published version with different bytes.

## Local build

Build with PowerShell 7 on Windows x64 after assembling the workspace. Use a fresh checkout.

~~~powershell
./tools/release/build-m3-bundle.ps1 -Release -Online -Out ./dist/win-x64
Copy-Item dist/win-x64 bindings/python/plugness/bin -Recurse
Copy-Item dist/win-x64 bindings/node/bin -Recurse
uv build --wheel --out-dir dist bindings/python
npm pack ./bindings/node --pack-destination dist
~~~
