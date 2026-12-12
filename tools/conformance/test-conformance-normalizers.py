"""Actual Python binding surfaces; called by the cross-surface campaign."""
import asyncio,json,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'bindings/python'))
import plugness
root,exe,fixtures=sys.argv[1:]
rows=json.loads(Path(fixtures).read_text(encoding='utf-8'))
async def asynchronous():
    async with await plugness.open(root,executable=exe) as pg:
        return [await pg.conformance.normalize(r['value'],r['names'],input=r.get('input'),ignore=r.get('ignore')) for r in rows]
actual=asyncio.run(asynchronous())
with plugness.open_sync(root,executable=exe) as pg:
    sync=[pg.conformance.normalize(r['value'],r['names'],input=r.get('input'),ignore=r.get('ignore')) for r in rows]
assert actual==sync,'Python sync/async differ'
print(json.dumps(actual,ensure_ascii=False,separators=(',',':')))
