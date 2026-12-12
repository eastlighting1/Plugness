"""Run stored Reader requests through both Python binding APIs."""
import asyncio,json,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'bindings/python'))
import plugness
exe,rows_path=sys.argv[1:]
rows=json.loads(Path(rows_path).read_text(encoding='utf-8'))
async def run():
    results=[]
    for row in rows:
        async with await plugness.open(row['root'],executable=exe) as pg:
            results.append({'result':await pg.reader.query(row['input'])})
    return results
actual=asyncio.run(run())
sync=[]
for row in rows:
    with plugness.open_sync(row['root'],executable=exe) as pg:
        sync.append({'result':pg.reader.query(row['input'])})
assert actual==sync,'Python sync and async Reader results differ'
print(json.dumps(actual,ensure_ascii=True))
