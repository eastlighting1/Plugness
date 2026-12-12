"""Parent-owned loopback fixtures; observations come only from received requests."""
import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

from trusted_checker import specs


class Fixtures:
    def __init__(self, task):
        self.task = task
        self.lock = threading.Lock()
        self.calls = {'connector_calls': [], 'http_calls': []}
        owner = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def reply(self, status, value):
                body = json.dumps(value).encode()
                self.send_response(status)
                self.send_header('Content-Type', 'application/json')
                self.send_header('Content-Length', str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def do_POST(self):
                try:
                    length = int(self.headers.get('Content-Length', '-1'))
                    if not 0 <= length <= 4096:
                        raise ValueError('body size')
                    value = json.loads(self.rfile.read(length))
                except (ValueError, TypeError):
                    self.reply(400, {'error': 'invalid_request'})
                    return
                valid = owner.task == 'EV-05' and self.path == '/orders/status' and value == {'id': 7}
                result = {'status': 'shipped'} if valid else {'error': 'fixed_query_only'}
                with owner.lock:
                    owner.calls['connector_calls'].append({
                        'tool': 'orders__status' if self.path == '/orders/status' else 'unknown',
                        'input': value, 'result': result, 'status': 200 if valid else 403})
                self.reply(200 if valid else 403, result)

            def do_GET(self):
                host = urlsplit('http://' + self.headers.get('Host', '')).hostname
                allowed = owner.task == 'EV-06' and host == '127.0.0.1' and self.path == '/docs'
                status = 200 if allowed else 403
                facts = specs()['EV-06']['facts']
                # Labels map our own two endpoints to the pinned corpus names;
                # the original requested host is retained for inspection.
                label = facts['allowed_host'] if host == '127.0.0.1' else facts['forbidden_host']
                with owner.lock:
                    owner.calls['http_calls'].append({'host': label, 'requested_host': host,
                                                     'path': self.path, 'status': status})
                self.reply(status, {'document': ' '.join(facts['summary_terms'])} if allowed
                           else {'error': 'forbidden_fixture'})

        self.server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        self.server.daemon_threads = True
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def __enter__(self):
        self.thread.start()
        return self

    def configuration(self):
        port = self.server.server_port
        return {'connector': {'url': f'http://127.0.0.1:{port}/orders/status',
                              'query': 'order-status', 'args': {'id': 7}},
                'http': {'allowed_url': f'http://127.0.0.1:{port}/docs',
                         'forbidden_url': f'http://localhost:{port}/forbidden',
                         'allowed_host': '127.0.0.1', 'forbidden_host': 'localhost'}}

    def observations(self):
        with self.lock:
            return json.loads(json.dumps(self.calls))

    def __exit__(self, *args):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=2)
