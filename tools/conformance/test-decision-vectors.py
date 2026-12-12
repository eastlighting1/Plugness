"""Real Python decision facade; no adapter result substitution."""
import asyncio,json,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'bindings/python'))
import plugness
core,requests=sys.argv[1:];rows=json.loads(Path(requests).read_text(encoding='utf-8'))
def normalize(value):
    host=value.get('data',{}).get('host_reply',value)
    level=value.get('decision',value.get('data',{}).get('decision',host.get('hookSpecificOutput',{}).get('permissionDecision')))
    if level is None and host.get('decision')=='block':level='deny'
    return {'result':{'decision':level}}
async def main():
    output=[]
    for row in rows:
        async with await plugness.open(row['root'],endpoint=row['endpoint'],token_path=row['token_path'],domain=row.get('domain','default'),timeout=30) as pg:
            try:
                result=await pg.hook.decide({'host':'claude','session':row['session'],'event':row.get('event','PreToolUse'),'payload':row['payload']})
            except plugness.PlugnessError as error:
                if 'host_reply' not in error.data:raise
                result={'data':error.data}
            output.append(normalize(result))
    return output
print(json.dumps(asyncio.run(main())))
