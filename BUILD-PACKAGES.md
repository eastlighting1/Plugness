Build with PowerShell 7 on Windows x64 after assembling the workspace. Use a fresh checkout.

~~~powershell
./tools/release/build-m3-bundle.ps1 -Release -Online -Out ./dist/win-x64
Copy-Item dist/win-x64 bindings/python/plugness/bin -Recurse
Copy-Item dist/win-x64 bindings/node/bin -Recurse
uv build --wheel --out-dir dist bindings/python
npm pack ./bindings/node --pack-destination dist
~~~
