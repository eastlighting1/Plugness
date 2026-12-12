"""Explicit authoring of a byte-pinned Annex F corpus manifest; never writes expect.

Usage: python conformance-manifest.py CORPUS_ROOT [--write]
The default verifies existing hashes/counts and rejects unlisted vector documents.
Canonical vector documents are distinguished from raw fixture JSON by vectorFormat.
"""
import hashlib,json,sys
from pathlib import Path
root=Path(sys.argv[1]).resolve();write=sys.argv[2:]==['--write']
assert sys.argv[2:] in [[],['--write']]
files=[];sets={};specific=0;ids=set()
for path in sorted(root.rglob('*.json')):
    raw=path.read_bytes()
    try:document=json.loads(raw)
    except (UnicodeError,json.JSONDecodeError):continue # Deliberately malformed raw fixtures are not vector documents.
    if not isinstance(document,dict) or 'vectorFormat' not in document:continue
    assert document['vectorFormat']==1,'vector_malformed'
    rows=document['vectors'];name=document['set'];version=document['setVersion']
    assert sets.setdefault(name,version)==version,'set_version_mismatch'
    for row in rows:
        assert row['id'] not in ids,'duplicate_vector_id';ids.add(row['id'])
        specific+=row['platforms']!=['any']
    files.append({'path':path.relative_to(root).as_posix(),'sha256':hashlib.sha256(raw).hexdigest(),'count':len(rows)})
expected={'format':1,'files':files,'sets':sets,'platform_specific':specific}
if write:(root/'MANIFEST.json').write_text(json.dumps(expected,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
else:assert json.loads((root/'MANIFEST.json').read_text(encoding='utf-8'))==expected,'corpus_mismatch'
print(json.dumps({'passed':True,'files':len(files),'vectors':len(ids),'manifest_written':write}))
