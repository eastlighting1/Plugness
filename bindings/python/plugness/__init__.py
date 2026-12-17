"""Thin asynchronous IPC client. Decisions and validation remain in Rust."""
import asyncio
import inspect
import contextlib
import io
import datetime
import hashlib
import json
import os
from pathlib import Path
import shutil
import tempfile

MAX_LINE = 8 * 1024 * 1024

class PlugnessError(Exception):
    def __init__(self, envelope):
        self.diagnostics = envelope.get('diagnostics', [])
        first = self.diagnostics[0] if self.diagnostics else {}
        self.code = first.get('code', 'PLG-9056')
        self.data = envelope.get('data', {})
        super().__init__(first.get('message', self.data.get('reason', 'Plugness operation failed')))

class _Operations:
    def __init__(self, pg, prefix):
        self.pg, self.prefix = pg, prefix
    def __getattr__(self, name):
        if self.prefix == 'conformance' and name == 'normalize':
            async def normalize(value, names, *, input=None, ignore=None):
                params = dict(value=value, names=names)
                if input is not None: params['input'] = input
                if ignore is not None: params['ignore'] = ignore
                return (await self.pg.call('conformance.normalize', params))['value']
            return normalize
        async def call(params=None):
            return await self.pg.call(self.prefix + '.' + name, params)
        return call

class Plugness:
    def __init__(self):
        self.pending = {}
        self.sequence = 0
        self.events_queue = asyncio.Queue(maxsize=1024)
        self.stream_error = None
        self.closed = False
        self.sessions = set()
        self.callback_tasks = set()
        self.backend_closers = set()
        self.callback_pump = None
        self.callback_active = 0
        self.extensions = _Extensions(self)
        self.backends = _Backends(self)
        self.child = self.home = self.writer = self.reader_task = None
        for name, prefix in {'reader':'reader', 'ir':'ir', 'live':'live', 'control':'control', 'approvals':'approval', 'ledger':'ledger', 'tasks':'task', 'hub':'hub', 'knowledge':'knowledge', 'watch':'watch', 'trail':'trail', 'cache':'cache', 'hook':'hook', 'conformance':'conformance'}.items():
            setattr(self, name, _Operations(self, prefix))
    @classmethod
    async def open(cls, root, *, endpoint=None, token_path=None, executable=None, domain='default', timeout=10):
        pg = cls()
        try:
            root = str(Path(root).resolve(strict=True))
            if endpoint is None:
                if executable is None:
                    executable = Path(__file__).parent / "bin" / "plugness.exe"
                    if not executable.is_file():
                        raise ValueError("executable or endpoint required")
                pg.directory = tempfile.mkdtemp(prefix='plugness-')
                pg.home = str(Path(pg.directory) / 'run')
                if os.name != 'nt':
                    os.chmod(pg.directory, 0o700)
                endpoint = ('\\\\.\\pipe\\plugness-' + hashlib.sha256(pg.home.lower().encode()).hexdigest()[:16]) if os.name == 'nt' else str(Path(pg.home) / 'plugness.sock')
                token_path = Path(pg.home) / 'operator.token'
                pg.child = await asyncio.create_subprocess_exec(executable, '--root', root, '--domain', domain, 'serve', env={**os.environ, 'PLUGNESS_HOME': pg.home}, stdin=asyncio.subprocess.DEVNULL, stdout=asyncio.subprocess.DEVNULL, stderr=asyncio.subprocess.DEVNULL, **({'creationflags': 0x08000000} if os.name == 'nt' else {}))
            if token_path is None:
                raise ValueError('token_path must be explicitly supplied for an existing endpoint')
            async with asyncio.timeout(timeout):
                while True:
                    try:
                        token = await asyncio.to_thread(Path(token_path).read_text, encoding='ascii')
                        break
                    except FileNotFoundError:
                        if pg.child is None or pg.child.returncode is not None:
                            raise
                        await asyncio.sleep(0.02)
                token = token.strip()
                if len(token) != 64 or any(c not in '0123456789abcdef' for c in token):
                    raise ValueError('invalid operator token file')
                if os.name == 'nt':
                    loop = asyncio.get_running_loop()
                    reader = asyncio.StreamReader(limit=MAX_LINE)
                    protocol = asyncio.StreamReaderProtocol(reader)
                    # A managed daemon may write its token before the pipe exists.
                    while True:
                        try:
                            transport, _ = await loop.create_pipe_connection(lambda: protocol, endpoint)
                            break
                        except FileNotFoundError:
                            if pg.child is None or pg.child.returncode is not None:
                                raise
                            await asyncio.sleep(0.02)
                    writer = asyncio.StreamWriter(transport, protocol, reader, loop)
                else:
                    reader, writer = await asyncio.open_unix_connection(endpoint, limit=MAX_LINE)
                pg.writer = writer
                pg.reader_task = asyncio.create_task(pg._read(reader))
                await pg.request('ipc.hello', {'protocol':1, 'role':'operator', 'token':token, 'client':{'name':'plugness-python', 'version':'0.1.5', 'language':'python'}})
                token = None
            pg.root, pg.callback_options = root, dict(endpoint=endpoint, token_path=token_path, domain=domain)
            return pg
        except BaseException:
            await pg.close()
            raise
    async def _read(self, reader):
        try:
            while True:
                line = await reader.readline()
                if not line:
                    raise ConnectionError('IPC connection closed')
                if len(line) > MAX_LINE:
                    raise ConnectionError('IPC line limit')
                value = json.loads(line)
                for message in value if isinstance(value, list) else [value]:
                    if message.get('method') == 'event':
                        self.events_queue.put_nowait(message['params']['event'])
                        continue
                    future = self.pending.pop(message.get('id'), None)
                    if future is None or future.done():
                        continue
                    if 'error' in message:
                        error = ConnectionError(message['error'].get('message', 'IPC error'))
                        error.rpc = message['error']
                        future.set_exception(error)
                    else:
                        future.set_result(message['result'])
        except BaseException as error:
            self.stream_error = ConnectionError(str(error))
            for future in self.pending.values():
                if not future.done():
                    future.set_exception(ConnectionError(str(error)))
            self.pending.clear()
            if not self.events_queue.full():
                self.events_queue.put_nowait(None)
    async def request(self, method, params=None):
        if self.closed:
            raise ConnectionError('closed')
        self.sequence += 1
        request_id = self.sequence
        future = asyncio.get_running_loop().create_future()
        wire = (json.dumps({'jsonrpc':'2.0', 'id':request_id, 'method':method, 'params':params or {}}, separators=(',', ':'), ensure_ascii=False) + '\n').encode()
        if len(wire) > MAX_LINE:
            raise ValueError('IPC line limit')
        self.pending[request_id] = future
        self.writer.write(wire)
        await self.writer.drain()
        try:
            return await asyncio.shield(future)
        except asyncio.CancelledError:
            self.writer.write((json.dumps({'jsonrpc':'2.0', 'method':'ipc.cancel', 'params':{'id':request_id}}) + '\n').encode())
            await self.writer.drain()
            # Cancellation requests termination; it never fabricates a terminal event.
            future.add_done_callback(lambda f: f.exception() if not f.cancelled() else None)
            raise
    async def call(self, method, params=None):
        result = await self.request(method, params)
        if result.get('status') == 'error':
            raise PlugnessError(result)
        return result.get('data')
    async def validate(self, params=None):
        return await self.call('config.validate', params)
    async def plan(self, params=None):
        return await self.call('config.plan', params)
    async def apply(self, params=None):
        return await self.call('config.apply', params)
    async def run(self, blueprint, params=None, *, onApproval=None):
        request = dict(blueprint) if isinstance(blueprint, dict) else {**(params or {}), 'blueprint':blueprint}
        callback = request.pop('onApproval', onApproval)
        if not isinstance(request.get('blueprint'), str) or not (request.get('brief') or request.get('brief_file')):
            raise PlugnessError(dict(diagnostics=[dict(code='PLG-9056', message='invalid_params')], data=dict(reason='invalid_params')))
        session = Session(self, await self.call('session.run', request))
        if callback is not None:
            session.start_approvals(callback)
        return session
    async def resume(self, params=None, *, onApproval=None, **fields):
        request = {**(params or {}), **fields}
        callback = request.pop('onApproval', onApproval)
        session = Session(self, await self.call('session.resume', request))
        if callback is not None:
            session.start_approvals(callback)
        return session
    def session(self, session_id):
        return Session(self, dict(session_id=session_id))
    async def events(self):
        while not self.closed:
            event = await self.events_queue.get()
            if event is None:
                if self.stream_error is not None and not self.closed: raise self.stream_error
                return
            yield event
    async def close(self):
        if self.closed:
            return
        for session in list(self.sessions):
            await session.close()
        for close in list(self.backend_closers):
            try:
                await asyncio.wait_for(close(), 5)
            except Exception:
                pass
        self.closed = True
        if self.callback_pump is not None:
            await self.callback_pump.close()
        if self.writer:
            self.writer.close()
        if self.reader_task:
            self.reader_task.cancel()
            await asyncio.gather(self.reader_task, return_exceptions=True)
        if self.child and self.child.returncode is None:
            self.child.terminate()
            await self.child.wait()
        if self.home:
            # A process that just ended may hold a file for a moment.
            for _ in range(50):
                try:
                    await asyncio.to_thread(shutil.rmtree, self.directory)
                    break
                except FileNotFoundError:
                    break
                except OSError:
                    await asyncio.sleep(0.1)
    async def __aenter__(self):
        return self
    async def __aexit__(self, *args):
        await self.close()

async def open(root, **options):
    return await Plugness.open(root, **options)

class _Sync:
    def __init__(self, loop, target):
        self._loop, self._target = loop, target
    def __getattr__(self, name):
        value = getattr(self._target, name)
        if isinstance(value, (_Operations, _Extensions, _Backends, _SessionControl)):
            return _Sync(self._loop, value)
        if callable(value):
            def call(*args, **kwargs):
                result = value(*args, **kwargs)
                if inspect.isawaitable(result): result = self._loop.run_until_complete(result)
                if isinstance(result, Session): return _Sync(self._loop, result)
                if inspect.iscoroutinefunction(result):
                    return lambda *a, **kw: self._loop.run_until_complete(result(*a, **kw))
                return result
            return call
        return value
    def __enter__(self):
        return self
    def __exit__(self, *args):
        self._loop.run_until_complete(self._target.close())
        self._loop.close()

def open_sync(root, **options):
    loop = asyncio.new_event_loop()
    try:
        return _Sync(loop, loop.run_until_complete(open(root, **options)))
    except BaseException:
        loop.close()
        raise

def _method(method):
    async def call(self, params=None):
        return await self.call(method, params)
    return call
for _name, _operation in {'drift':'config.drift','explain':'config.explain','diff':'config.diff','freeze':'config.freeze','convert':'config.convert','golden_verify':'golden.verify','doctor':'doctor.run','serve':'serve.start'}.items():
    setattr(Plugness, _name, _method(_operation))

class _Extensions:
    def __init__(self, pg):
        self.pg = pg
    async def rule(self, name, fn):
        return await self.register(name, 'rule', fn)
    async def scanner(self, name, fn):
        return await self.register(name, 'scanner', fn)
    async def classifier(self, name, fn):
        return await self.register(name, 'classifier', fn)
    async def register(self, name, kind, fn):
        if not callable(fn):
            raise TypeError('callback function required')
        pg = self.pg
        if pg.callback_pump is None:
            pg.callback_pump = await Plugness.open(pg.root, **pg.callback_options)
        registration = (await pg.call('library.callback.register', dict(name=name, kind=kind)))['registration']
        active = True
        async def pump():
            while active and not pg.closed:
                job = await pg.callback_pump.call('library.callback.next', dict(registration=registration))
                if job is None:
                    await asyncio.sleep(.02)
                    continue
                response = None
                if pg.callback_active < 8:
                    pg.callback_active += 1
                    try:
                        if inspect.iscoroutinefunction(fn):
                            response = await fn(job['request'])
                        else:
                            response = await asyncio.to_thread(fn, job['request'])
                    except Exception:
                        pass
                    finally:
                        pg.callback_active -= 1
                if not pg.closed:
                    await pg.callback_pump.call('library.callback.complete', dict(registration=registration, id=job['id'], response=response))
        async def guarded_pump():
            try:
                await pump()
            except (ConnectionError, PlugnessError):
                pass
        task = asyncio.create_task(guarded_pump())
        pg.callback_tasks.add(task)
        task.add_done_callback(pg.callback_tasks.discard)
        async def unregister():
            nonlocal active
            active = False
            await pg.call('library.callback.unregister', dict(registration=registration))
        unregister.registration = registration
        return unregister
async def _invoke(fn, *args):
    if inspect.iscoroutinefunction(fn):
        return await fn(*args)
    result = await asyncio.to_thread(fn, *args)
    return await result if inspect.isawaitable(result) else result

class _Backends:
    def __init__(self, pg):
        self.pg = pg
    async def use(self, name, impl):
        if getattr(impl, 'interface', None) != 'CacheStore' or not callable(getattr(impl, 'create', None)) or not callable(getattr(impl, 'handshake', None)):
            raise TypeError('CacheStore interface, handshake and instance factory required')
        instances = {}
        sequence = 0
        async def invoke(job):
            nonlocal sequence
            action = job['action']
            if action == 'handshake':
                return await _invoke(impl.handshake, job['request'])
            if action == 'create':
                adapter = await _invoke(impl.create)
                if not callable(getattr(adapter, 'call', None)) or not callable(getattr(adapter, 'close', None)):
                    raise TypeError('call and close required')
                sequence += 1
                instance = str(sequence)
                instances[instance] = adapter
                return dict(instance=instance)
            if action == 'close':
                adapter = instances.pop(job['instance'])
                await _invoke(adapter.close)
                return dict(closed=True)
            if action == 'stall':
                fixture = getattr(getattr(impl, 'fixtures', None), 'stall', None)
                if not callable(fixture):
                    return None
                await _invoke(fixture, job['duration_ms'])
                return dict(finished=True)
            if action == 'secret_probe':
                stdout, stderr, error = io.StringIO(), io.StringIO(), ''
                with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
                    try:
                        adapter = await _invoke(impl.create)
                        try:
                            await _invoke(adapter.call, 'conformance', '__conformance_secret_probe', dict(sentinel=job['sentinel']), 500)
                        finally:
                            await _invoke(adapter.close)
                    except Exception as exc:
                        error = str(exc)
                return dict(stdout=stdout.getvalue(), stderr=stderr.getvalue(), error=error)
            if action == 'call':
                adapter = instances.get(job['instance'])
                if adapter is None:
                    return dict(error=dict(reason='backend_unavailable'))
                try:
                    return dict(ok=await _invoke(adapter.call, job['domain'], job['operation'], job['params'], job['deadline_ms']))
                except Exception as exc:
                    return dict(error=dict(reason=getattr(exc, 'reason', 'backend_unavailable')))
            return None
        unregister = await self.pg.extensions.register(name, 'backend', invoke)
        async def close():
            self.pg.backend_closers.discard(close)
            for adapter in list(instances.values()):
                await _invoke(adapter.close)
            instances.clear()
            await unregister()
        try:
            report = await self.pg.call('library.backend.admit', dict(registration=unregister.registration, interface=impl.interface))
            self.pg.backend_closers.add(close)
            return dict(report=report, close=close)
        except Exception:
            await close()
            raise
class _SessionControl:
    def __init__(self, session): self.session = session
    async def stop(self): return await self.session.command('stop')
    async def pause(self): return await self.session.command('pause')
    async def resume(self, **params): return await self.session.command('resume', **params)
    async def steer(self, text): return await self.session.command('steer', text=text)
    async def change_class(self, value): return await self.session.command('change-class', **{'class':value})

class Session:
    def __init__(self, pg, data):
        self.pg, self.id = pg, data['session_id']
        self.task_id, self.attempt_id = data.get('task_id'), data.get('attempt_id')
        self.clients, self.approvals = set(), set()
        self.control = _SessionControl(self)
        self.stream_error = None
        self.closed = False
        pg.sessions.add(self)
    async def command(self, command, **params):
        return await self.pg.call('control.send', dict(session=self.id, command=command, **params))
    async def cancel(self):
        return await self.control.stop()
    async def result(self, *, wait=True, timeout_ms=None, **params):
        # Short questions keep the connection free for approvals and commands.
        loop = asyncio.get_running_loop()
        end = None if timeout_ms is None else loop.time() + timeout_ms / 1000
        try:
            while True:
                value = await self.pg.call('session.result', dict(session_id=self.id, **params, wait=False))
                if not wait or value.get('final') or value.get('awaiting_acceptance') or (end is not None and loop.time() >= end):
                    return value
                await asyncio.sleep(0.2)
        except asyncio.CancelledError:
            await asyncio.shield(self.cancel())
            raise
    async def events(self):
        client = await Plugness.open(self.pg.root, **self.pg.callback_options)
        self.clients.add(client)
        try:
            await client.call('events.subscribe', dict(session=self.id, from_seq=0))
            async for event in client.events():
                if event['session'] == self.id:
                    yield event
        finally:
            self.clients.discard(client)
            await client.close()
    def start_approvals(self, callback):
        async def pump():
            try:
                async for event in self.events():
                    if event['type']=='approval_request':
                        task = asyncio.create_task(self.handle_approval(event['data'], callback))
                        self.approvals.add(task)
                        def observed(task):
                            self.approvals.discard(task)
                            if not task.cancelled():
                                error = task.exception()
                                if error is not None: self.last_approval_error = error
                        task.add_done_callback(observed)
            except (ConnectionError, PlugnessError):
                pass
        self.approval_pump = asyncio.create_task(pump())
    async def handle_approval(self, data, callback):
        settled = False
        answered = asyncio.Event()
        async def answer(decision, reason=None):
            nonlocal settled
            if settled: return
            settled = True
            try:
                await self.pg.call('approval.decide', dict(request_id=data['request_id'], decision=decision, **({'reason':reason} if reason else {})))
            finally:
                answered.set()
        class Request:
            requestId = data['request_id']
            tool, command, summary, expires = data.get('tool'), data.get('command'), data.get('summary'), data.get('expires')
            async def allow(self): return await answer('approve')
            async def deny(self, reason): return await answer('deny', reason)
        async def invoke():
            try:
                await _invoke(callback, Request())
            except Exception:
                await answer('deny', 'approval_callback_error')
        invoked = asyncio.create_task(invoke())
        expires = data.get('expires')
        if isinstance(expires, str):
            expires = datetime.datetime.fromisoformat(expires.replace('Z','+00:00')).timestamp()*1000
        timeout = max(0, expires/1000-datetime.datetime.now(datetime.timezone.utc).timestamp()) if isinstance(expires, (int,float)) else 900
        try:
            await asyncio.wait_for(answered.wait(), timeout)
        except asyncio.TimeoutError:
            await answer('deny', 'approval_callback_timeout')
        except asyncio.CancelledError:
            await answer('deny', 'approval_callback_closed')
            raise
        finally:
            invoked.cancel()
    async def close(self):
        if self.closed: return
        self.closed = True
        self.pg.sessions.discard(self)
        for task in list(self.approvals): task.cancel()
        if self.approvals: await asyncio.gather(*self.approvals, return_exceptions=True)
        for client in list(self.clients): await client.close()

def cli():
    import subprocess
    import sys
    return subprocess.call([str(Path(__file__).parent / "bin" / "plugness.exe"), *sys.argv[1:]])
