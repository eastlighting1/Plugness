"""Read-only SPARQL over the actual M6 product IPC, async and synchronous."""
import asyncio
import json
from pathlib import Path
import sys

implement = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(implement / 'bindings/python'))
import plugness

bundle, root = map(Path, sys.argv[1:3])
executable = bundle / ('plugness.exe' if sys.platform == 'win32' else 'plugness')

async def main():
    async with await plugness.open(str(root), executable=str(executable), domain='default') as pg:
        result = await pg.ir.query({'sparql': 'ASK { ?s ?p ?o }', 'graph': 'source'})
        assert result['boolean'] is True
        assert result['rows'] == [] and result['diagnostics'] == []
        try:
            await pg.ir.query({'sparql': 'INSERT DATA { <urn:s> <urn:p> <urn:o> }'})
        except Exception as error:
            assert 'sparql_not_read_only' in str(error)
        else:
            raise AssertionError('write query was accepted')
    print(json.dumps({'async': True, 'query': True, 'write_rejected': True}))

asyncio.run(main())
with plugness.open_sync(str(root), executable=str(executable), domain='default') as pg:
    result = pg.ir.query({'sparql': 'SELECT ?s WHERE { ?s ?p ?o }', 'limit': 1})
    assert len(result['rows']) == 1 and result['truncated'] is True
print(json.dumps({'sync': True, 'query': True, 'passed': True}))
