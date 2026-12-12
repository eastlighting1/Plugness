"""Actual M5 Python async/sync IPC over the product fixture."""
import asyncio
import json
from pathlib import Path
import sys

implement = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(implement / 'bindings/python'))
import plugness

bundle, project = map(Path, sys.argv[1:3])
executable = bundle / ('plugness.exe' if sys.platform == 'win32' else 'plugness')

async def main():
    async with await plugness.open(str(project), executable=str(executable), domain='default') as pg:
        hits = await pg.knowledge.search({'query': 'Lavender', 'k': 1})
        assert len(hits['results']) == 1
        assert isinstance((await pg.watch.metrics())['metrics'], list)
        calls = []
        async def classify(request):
            calls.append(request)
            return {'scores': {'injection': 100}}
        unregister = await pg.extensions.classifier('m5-python-classifier', classify)
        report = await pg.call('ext.test', {'name': 'm5-python-classifier'})
        assert report['passed'] and calls
        await unregister()
        try:
            await pg.knowledge.search({'query': 'x', 'k': '1'})
            raise AssertionError('invalid parameter accepted')
        except Exception as error:
            assert 'invalid_params' in str(error)
        print(json.dumps({'async': True, 'knowledge': True, 'watch': True, 'classifier_calls': len(calls)}))

asyncio.run(main())
with plugness.open_sync(str(project), executable=str(executable), domain='default') as pg:
    assert len(pg.knowledge.search({'query': 'Lavender'})['results']) == 1
    assert isinstance(pg.watch.metrics()['alarms'], list)
print(json.dumps({'sync': True, 'passed': True}))
