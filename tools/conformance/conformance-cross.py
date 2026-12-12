"""Actual Python sync/async conformance API runner (normalization stays in Rust)."""
import asyncio,json,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'bindings/python'))
import plugness
exe,root,request_path=sys.argv[1:]
rows=json.loads(Path(request_path).read_text(encoding='utf-8'))
codes={-32700:'parse_error',-32600:'invalid_request',-32601:'method_not_found',-32602:'invalid_params',-32603:'internal_error'}
def failure(error):
    rpc=error.rpc;reason=rpc['message']
    return {'error':{'code':reason if reason.startswith('PLG-') else codes.get(rpc['code'],reason),'reason':reason}}
async def async_run():
    values=[]
    async with await plugness.open(root,executable=exe,timeout=30) as pg:
        for row in rows:
            try:actual={'result':(await pg.conformance.call({'operation':row['op'],'params':row['input'],'normalize':False}))['envelope']['data']}
            except ConnectionError as error:actual=failure(error)
            values.append(await pg.conformance.normalize(actual,row.get('normalize',['time','pid','rand','paths']),input=row['input'],ignore=row.get('ignore',[])))
    return values
actual=asyncio.run(async_run());synchronous=[]
with plugness.open_sync(root,executable=exe,timeout=30) as pg:
    for row in rows:
        try:value={'result':pg.conformance.call({'operation':row['op'],'params':row['input'],'normalize':False})['envelope']['data']}
        except ConnectionError as error:value=failure(error)
        synchronous.append(pg.conformance.normalize(value,row.get('normalize',['time','pid','rand','paths']),input=row['input'],ignore=row.get('ignore',[])))
assert actual==synchronous,'Python sync/async outputs differ'
print(json.dumps(actual,ensure_ascii=True))
