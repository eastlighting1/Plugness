"""Prepaid API transport for native evaluation hosts, never PR/model execution.

Reserve a full configured context/output upper bound before forwarding each
request. Reservations survive crashes and are never refunded on uncertain I/O.
Native host estimated-budget switches alone do not enforce this boundary.
"""
import hashlib
import http.client
import json
import secrets
import sqlite3
import threading
import time
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit


class Budget:
    def __init__(self, path, limit, models):
        if type(limit) is not int or limit <= 0:
            raise ValueError('positive integer budget required')
        self.path, self.limit, self.models = str(path), limit, json.loads(json.dumps(models))
        self.lock=threading.RLock()
        for name, m in models.items():
            if not name or set(m) != {'max_input_tokens','max_output_tokens','input_micro_usd_per_million','output_micro_usd_per_million','cache_write_micro_usd_per_million'}:
                raise ValueError('closed model cost specification required')
            if any(type(v) is not int or v < 0 for v in m.values()) or not m['max_input_tokens'] or not m['max_output_tokens']:
                raise ValueError('invalid model bounds')
        with self.connect() as db:
            db.execute('CREATE TABLE IF NOT EXISTS reservations(seq INTEGER PRIMARY KEY, request_sha256 TEXT NOT NULL, model TEXT NOT NULL, micro_usd INTEGER NOT NULL, created_ms INTEGER NOT NULL)')
            db.execute('CREATE TABLE IF NOT EXISTS identity(id INTEGER PRIMARY KEY CHECK(id=1), limit_micro_usd INTEGER NOT NULL, models_sha256 TEXT NOT NULL)')
            digest=hashlib.sha256(json.dumps(models,sort_keys=True,separators=(',',':')).encode()).hexdigest()
            db.execute('INSERT OR IGNORE INTO identity VALUES(1,?,?)',(limit,digest))
            if db.execute('SELECT limit_micro_usd,models_sha256 FROM identity WHERE id=1').fetchone() != (limit,digest):
                raise ValueError('budget identity changed')
            self.identity=(limit,digest)
            self.reserved,self.count=db.execute('SELECT COALESCE(SUM(micro_usd),0),COUNT(*) FROM reservations').fetchone()
            if self.reserved<0 or self.reserved>limit or db.execute('SELECT COUNT(*) FROM reservations WHERE micro_usd<=0').fetchone()[0]:
                raise ValueError('invalid reservation journal')

    @contextmanager
    def connect(self):
        db=sqlite3.connect(self.path,timeout=5)
        try:
            db.execute('PRAGMA synchronous=FULL')
            with db:
                yield db
        finally:
            db.close()

    def prepare(self, body, provider):
        if provider not in ('anthropic','openai') or not isinstance(body,dict):
            raise ValueError('provider/request')
        model=body.get('model')
        if model not in self.models:
            raise ValueError('unpriced model')
        spec=self.models[model]
        key='max_tokens' if provider=='anthropic' else 'max_output_tokens'
        count=body.get(key,spec['max_output_tokens'])
        if type(count) is not int or not 0<count<=spec['max_output_tokens']:
            raise ValueError('output bound')
        body=dict(body);body[key]=count
        # Provider-managed tools can carry per-call charges outside token prices.
        # Local function tools are priced only through their ordinary token input.
        for tool in body.get('tools',[]):
            if not isinstance(tool,dict) or (provider=='openai' and tool.get('type')!='function') or (provider=='anthropic' and tool.get('type') not in (None,'custom')):
                raise ValueError('provider charged tool unsupported')
        if any(k in body for k in ('service_tier','batch','background')):
            raise ValueError('unpriced billing mode')
        rate=max(spec['input_micro_usd_per_million'],spec['cache_write_micro_usd_per_million'])
        bound=(spec['max_input_tokens']*rate+count*spec['output_micro_usd_per_million']+999999)//1000000
        if bound<=0 or bound>self.limit:
            raise ValueError('request reservation exceeds run budget')
        encoded=json.dumps(body,separators=(',',':'),ensure_ascii=False).encode()
        if len(encoded)>16*1024*1024:
            raise ValueError('request size')
        with self.lock:
            with self.connect() as db:
                db.execute('BEGIN IMMEDIATE')
                self.check_journal(db)
                if self.reserved+bound>self.limit:
                    raise ValueError('budget exhausted')
                db.execute('INSERT INTO reservations(request_sha256,model,micro_usd,created_ms) VALUES(?,?,?,?)',(hashlib.sha256(encoded).hexdigest(),model,bound,time.time_ns()//1000000))
            self.reserved+=bound;self.count+=1
        return encoded

    def check_journal(self,db):
        # A host-default workload must not obtain a refund by altering a file
        # outside its Workcell. The live authority is monotonic parent memory.
        if (db.execute('SELECT limit_micro_usd,models_sha256 FROM identity WHERE id=1').fetchone()!=self.identity
                or db.execute('SELECT COALESCE(SUM(micro_usd),0),COUNT(*) FROM reservations').fetchone()!=(self.reserved,self.count)):
            raise ValueError('reservation journal changed outside proxy')

    def spent(self):
        with self.lock, self.connect() as db:
            self.check_journal(db)
            return self.reserved


class Proxy:
    def __init__(self, budget, provider, upstream, api_key):
        url=urlsplit(upstream)
        if provider not in ('anthropic','openai') or url.username or url.password or url.query or url.fragment or (url.scheme!='https' and not (url.scheme=='http' and url.hostname in ('127.0.0.1','localhost'))):
            raise ValueError('fixed HTTPS API origin required')
        self.budget,self.provider,self.upstream,self.api_key=budget,provider,url,api_key
        self.token=secrets.token_urlsafe(32)
        owner=self
        class Handler(BaseHTTPRequestHandler):
            protocol_version='HTTP/1.0'
            def log_message(self,*_): pass
            def error(self,status,reason):
                data=json.dumps({'error':{'type':'evaluation_budget','message':reason}}).encode()
                self.send_response(status);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)
            def do_POST(self):
                expected='/v1/messages' if owner.provider=='anthropic' else '/v1/responses'
                credential=self.headers.get('x-api-key') or self.headers.get('Authorization','').removeprefix('Bearer ')
                if not secrets.compare_digest(credential,owner.token):
                    self.error(401,'authentication required');return
                if self.path!=expected or self.headers.get('Transfer-Encoding'):
                    self.error(400,'fixed inference route required');return
                try:
                    n=int(self.headers.get('Content-Length','-1'))
                    if not 0<n<=16*1024*1024: raise ValueError('request size')
                    body=json.loads(self.rfile.read(n))
                    encoded=owner.budget.prepare(body,owner.provider)
                except (ValueError,KeyError,TypeError,sqlite3.Error):
                    self.error(429,'request exceeds declared budget or billing contract');return
                connection=None
                try:
                    kind=http.client.HTTPSConnection if owner.upstream.scheme=='https' else http.client.HTTPConnection
                    connection=kind(owner.upstream.hostname,owner.upstream.port,timeout=120)
                    headers={'Content-Type':'application/json','Accept':self.headers.get('Accept','application/json')}
                    if owner.provider=='anthropic':
                        headers['x-api-key']=owner.api_key;headers['anthropic-version']='2023-06-01'
                    else: headers['Authorization']='Bearer '+owner.api_key
                    path=owner.upstream.path.rstrip('/')+expected
                    connection.request('POST',path,encoded,headers)
                    response=connection.getresponse()
                    self.send_response(response.status);self.send_header('Content-Type',response.getheader('Content-Type','application/json'));self.end_headers()
                    total=0
                    while chunk:=response.read1(65536):
                        total+=len(chunk)
                        if total>32*1024*1024: raise ValueError('response size')
                        self.wfile.write(chunk);self.wfile.flush()
                except (OSError,ValueError,http.client.HTTPException):
                    # Reservation is already committed. No retries/refunds.
                    self.close_connection=True
                finally:
                    if connection: connection.close()
        self.server=ThreadingHTTPServer(('127.0.0.1',0),Handler)
        self.server.daemon_threads=False
        self.thread=threading.Thread(target=self.server.serve_forever,daemon=True)
    def __enter__(self):
        self.thread.start();return self
    @property
    def base_url(self): return 'http://127.0.0.1:'+str(self.server.server_port)
    def __exit__(self,*_):
        self.server.shutdown();self.server.server_close();self.thread.join(timeout=5)
