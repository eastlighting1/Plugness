import concurrent.futures
import http.client
import json
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from budget_proxy import Budget, Proxy

MODELS={'fixed-model':{'max_input_tokens':100,'max_output_tokens':10,'input_micro_usd_per_million':1000000,'output_micro_usd_per_million':2000000,'cache_write_micro_usd_per_million':2000000}}


class PrepaidBudget(unittest.TestCase):
    def test_atomic_reservation_restart_and_changed_identity(self):
        with tempfile.TemporaryDirectory() as d:
            path=Path(d)/'budget.db'; b=Budget(path,440,MODELS)
            def attempt(_):
                try: b.prepare({'model':'fixed-model','input':'hello'},'openai');return True
                except ValueError:return False
            with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
                self.assertEqual(sum(pool.map(attempt,range(8))),2)
            self.assertEqual(Budget(path,440,MODELS).spent(),440)
            with self.assertRaises(ValueError):Budget(path,441,MODELS)
            with self.assertRaises(ValueError):b.prepare({'model':'fixed-model'},'openai')

    def test_unpriced_requests_never_reserve(self):
        with tempfile.TemporaryDirectory() as d:
            b=Budget(Path(d)/'budget.db',440,MODELS)
            for request in ({'model':'alias'},{'model':'fixed-model','max_output_tokens':11},{'model':'fixed-model','tools':[{'type':'web_search'}]},{'model':'fixed-model','service_tier':'priority'}):
                with self.assertRaises(ValueError):b.prepare(request,'openai')
                self.assertEqual(b.spent(),0)

    def test_real_loopback_forwarding_auth_and_no_refund_on_error(self):
        seen=[]
        class Upstream(BaseHTTPRequestHandler):
            def log_message(self,*_):pass
            def do_POST(self):
                body=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
                seen.append((self.path,body,self.headers.get('Authorization')))
                data=b'{"error":"temporary"}';self.send_response(503);self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)
        server=ThreadingHTTPServer(('127.0.0.1',0),Upstream);thread=threading.Thread(target=server.serve_forever);thread.start()
        try:
            with tempfile.TemporaryDirectory() as d:
                b=Budget(Path(d)/'budget.db',220,MODELS)
                with Proxy(b,'openai','http://127.0.0.1:'+str(server.server_port),'upstream-test-key') as proxy:
                    def call(token):
                        c=http.client.HTTPConnection('127.0.0.1',proxy.server.server_port)
                        c.request('POST','/v1/responses',json.dumps({'model':'fixed-model','input':'fixed'}),{'Authorization':'Bearer '+token,'Content-Type':'application/json'})
                        r=c.getresponse();status=r.status;r.read();c.close();return status
                    self.assertEqual(call('wrong'),401)
                    self.assertEqual(call(proxy.token),503)
                    self.assertEqual(call(proxy.token),429)
                self.assertEqual(b.spent(),220)
                self.assertEqual(len(seen),1)
                self.assertEqual(seen[0][0],'/v1/responses')
                self.assertEqual(seen[0][1]['max_output_tokens'],10)
                self.assertEqual(seen[0][2],'Bearer upstream-test-key')
        finally:server.shutdown();server.server_close();thread.join()

if __name__=='__main__':unittest.main()
