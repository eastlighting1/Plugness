import asyncio
import json
from pathlib import Path
import sys
root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root / 'bindings/python'))
import plugness
project=root/'tracking/m4-bindings-project'
exe=root/'target/m4-bindings/plugness.exe'
async def main():
    async with await plugness.open(str(project), executable=str(exe), domain='d') as pg:
        rows=await asyncio.gather(*(pg.ledger.list() for _ in range(8)))
        assert all(isinstance(v['tasks'],list) for v in rows)
        try:
            await pg.ledger.list({'extra':True})
            raise AssertionError('accepted unknown key')
        except ConnectionError as e:
            assert e.rpc['code']==-32602
        assert (await pg.call('serve.start'))['started'] is False
        calls = [0, 0]
        def rule(request):
            calls[0] += 1
            return dict(decision='allow', reason='library callback')
        async def scanner(request):
            calls[1] += 1
            return dict(findings=[])
        unregister = await pg.extensions.rule('binding-rule', rule)
        unregister_scanner = await pg.extensions.scanner('binding-scanner', scanner)
        assert (await pg.call('ext.test', {'name':'binding-rule'}))['passed']
        assert (await pg.call('ext.test', {'name':'binding-scanner'}))['passed']
        assert calls == [3, 3]
        await unregister()
        await unregister_scanner()
        class Invalid(Exception):
            reason = 'invalid_argument'
        data = {}
        class Adapter:
            def __init__(self): self.closed = False
            def close(self): self.closed = True
            def call(self, domain, operation, p, deadline_ms):
                if self.closed or deadline_ms <= 0 or domain != 'conformance': raise Invalid()
                if operation == 'put':
                    data[p['key']] = dict(value=p['value'], meta=p['meta'], created=p['now'], expires=p['now']+p['ttl_seconds']*1000)
                    return dict(ok=True)
                if operation == 'get':
                    value = data.get(p['key'])
                    return None if value is None or p['now'] >= value['expires'] else value
                if operation == 'purge':
                    keys = [k for k,v in data.items() if (not p['filter'].get('blueprint_hash') or p['filter']['blueprint_hash']==v['meta']['blueprint_hash']) and (not p['filter'].get('older_than') or v['created']<p['filter']['older_than'])]
                    for k in keys: del data[k]
                    return dict(purged=len(keys))
                if operation == 'stats': return dict(entries=len(data), bytes=0)
                raise Invalid()
        class Fixtures:
            async def stall(self, duration_ms): await asyncio.sleep(duration_ms/1000)
        class Cache:
            interface = 'CacheStore'
            fixtures = Fixtures()
            def create(self): return Adapter()
            def handshake(self, request):
                if request['protocol']!=1: raise Invalid()
                return dict(protocol=1, interface='CacheStore', name='binding-cache', version='1', capabilities=[])
        backend = await pg.backends.use('binding-cache', Cache())
        assert backend['report']['passed'] and len(backend['report']['tests'])==13
        await backend['close']()
        broken = Cache()
        broken.fixtures = None
        try:
            await pg.backends.use('missing-stall', broken)
            raise AssertionError('missing stall admitted')
        except plugness.PlugnessError:
            pass
        fixture=json.loads((project/'binding-sessions.json').read_text())['python']
        session=pg.session(fixture['session'])
        assert (await session.result())['status']=='cancelled'
        stream=session.events()
        confirmed=False
        async for event in stream:
            if event['type']=='state_change' and event['data']['to']=='cancelled':
                confirmed=True
                break
        await stream.aclose()
        assert confirmed
        approval_session=pg.session(json.loads((project/'binding-sessions.json').read_text())['python-approval']['session'])
        approval_calls=[]
        def approval(req):
            approval_calls.append(req.requestId)
            if req.summary=='throws': raise RuntimeError('fixture callback failure')
        approval_session.start_approvals(approval)
        async with asyncio.timeout(5):
            while len(approval_calls)<2 or (await pg.approvals.list(dict(session=approval_session.id,status='pending')))['requests']:
                await asyncio.sleep(.02)
        assert len(approval_calls)==2
        assert len((await pg.approvals.list(dict(session=approval_session.id,status='denied')))['requests'])==1
        assert len((await pg.approvals.list(dict(session=approval_session.id,status='timed_out')))['requests'])==1
        await approval_session.close()
        await session.close()
        assert await pg.call('config.explain',{'code':'PLG-3101'})
asyncio.run(main())
with plugness.open_sync(str(project),executable=str(exe),domain='d') as pg:
    assert isinstance(pg.ledger.list()['tasks'],list)
print(json.dumps({'status':'pass','async_parallel_requests':8,'sync_wrapper':True,'strict_params':True,'actual_daemon':True,'rule_callbacks':3,'scanner_callbacks':3,'cache_backend_cases':13,'missing_stall_rejected':True,'session_events':True,'confirmed_state':True,'approval_exception_timeout':True}))
