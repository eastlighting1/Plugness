## Automated releases

[Release](https://github.com/eastlighting1/plugness/actions/workflows/release.yml) builds the Windows x64 CLI bundle, Python wheel and npm tarball. Only the Core repository publishes packages. Its GitHub Release contains the integrated ZIP, wheel, tarball and checksums. Frontend repositories supply tagged sources.

### One-time registry setup

Use the same GitHub identity for both trusted publishers. The owner is `eastlighting1`, repository `plugness`, workflow filename `release.yml`. Leave the environment blank. The workflow grants each registry job its own OIDC permission.

* [PyPI pending publisher](https://pypi.org/manage/account/publishing/) — register project `plugness` before the first upload. For an existing project configure its Publishing settings instead. [PyPI instructions](https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/).
* [npm trusted publisher](https://docs.npmjs.com/trusted-publishers/) — in package settings select GitHub Actions and enable direct `npm publish`. If the package does not exist yet, use a short-lived granular token authorized to create the unscoped package with write access and bypass 2FA for unattended publishing. Store it only as the [Actions secret](https://github.com/eastlighting1/plugness/settings/secrets/actions/new) `NPM_TOKEN`. After the first publication configure trusted publishing, remove the secret and revoke the token.

### First release and verification

The v0.1.0 tag predates the workflow. On the Release page choose Run workflow on main, enter `v0.1.0` and leave Publish unchecked to test. Download the packages artifact to inspect it. After configuring both registries, repeat with Publish checked. The workflow builds the existing tag without moving it.

### Subsequent stable versions

1. Update the Cargo workspace, lockfile, Python and Node versions together. Use a stable version such as `0.1.1`.
2. Push matching `v0.1.1` tags to both frontend repositories first. Keep release tags immutable.
3. Push the Core tag last. This triggers tests, the production build, checks of both installed CLIs against the example project and publication. A normal push to main runs CI only.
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
