"""Generate references from shipped CLI, schemas and diagnostic catalogue."""
import argparse
import hashlib
import json
import subprocess
from pathlib import Path

ROOT=Path(__file__).resolve().parents[2]


def main():
    p=argparse.ArgumentParser();mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--executable',type=Path);mode.add_argument('--source-only',action='store_true');a=p.parse_args()
    if a.source_only:
        source=ROOT/'crates/plugness-core/src/cli_operation.rs'
        cli=source.read_text(encoding='utf-8').split('pub const SYNOPSIS: &str = r#"',1)[1].split('"#;',1)[0]
        provenance=f'Source-derived draft; executable verification deferred. CLI source SHA-256: `{hashlib.sha256(source.read_bytes()).hexdigest()}`.'
    else:
        cli=json.loads(subprocess.run([str(a.executable.resolve()),'--json','--help'],capture_output=True,encoding='utf-8',check=True,timeout=30).stdout)['data']['synopsis']
        provenance=f'Executable SHA-256: `{hashlib.sha256(a.executable.read_bytes()).hexdigest()}`.'
    lines=['# Generated CLI and schema reference','','Regenerate with `tools/spec/generate-m7-reference.py --executable PATH`.', '',provenance,'','## CLI','','```text',cli,'```','','Commands share `--root`, `--domain` and `--json`. The JSON envelope contains `schema`, `status`, `data` and `diagnostics`. `plan` is declarative; `doctor --probe` measures a host. `apply` changes host configuration; `validate` does not activate it. `run` requires the accepted applied configuration and current host evidence.','','## Resource schemas','']
    for path in sorted((ROOT/'spec/ir').glob('*.schema.json')):
        schema=json.loads(path.read_text(encoding='utf-8'));lines += [f'### {path.stem.replace(".schema", "")}', '',f'[Canonical schema](../../spec/ir/{path.name})','', '| Field | Type | Required | Default |','| --- | --- | --- | --- |']
        for name,field in schema.get('properties',{}).items():
            lines.append(f'| `{name}` | `{field.get("type",field.get("$ref","composite"))}` | {name in schema.get("required",[])} | `{json.dumps(field.get("default"),ensure_ascii=False)}` |')
        lines.append('')
    lines += ['## Diagnostics','', '| Code | Owner | Severity | Cause | Resolution |', '| --- | --- | --- | --- | --- |']
    for error in json.loads((ROOT/'spec/errors/error-catalog.json').read_text(encoding='utf-8'))['errors']:
        values=[error.get(k,'') for k in ('code','owner','severity','message','hint')]
        lines.append('| '+' | '.join(str(v).replace('|','\\|').replace('\n',' ') for v in values)+' |')
    (ROOT/'docs/reference/cli-and-schema.md').write_text('\n'.join(lines)+'\n',encoding='utf-8')


if __name__=='__main__':main()
