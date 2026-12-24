"""Owned local HTTP fixture: no actual provider/session/model."""
import argparse,collections,hashlib,http.server,json,os,pathlib,socket,statistics,subprocess,threading,time
ROOT=pathlib.Path(__file__).resolve().parent
META=json.dumps({"models":[{"name":"owned:one","details":{"format":"gguf","unused":"ą"}},{"name":"owned:two"}]},ensure_ascii=False,separators=(',',':')).encode()
REPLY=b'{"model":"owned:one","done":true}'
class Server(http.server.ThreadingHTTPServer):
    daemon_threads=True
    def __init__(self,mode):
        super().__init__(('127.0.0.1',0),Handler)
        self.mode=mode;self.events=[];self.connections=0;self.mutex=threading.Lock()
    def get_request(self):
        sock,peer=super().get_request();sock.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
        with self.mutex:self.connections+=1
        return sock,peer
class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,*a):pass
    def event(self,body=b''):
        with self.server.mutex:
            self.server.events.append(dict(method=self.command,path=self.path,cookie=self.headers.get('Cookie'),connection=self.headers.get('Connection'),body_sha=hashlib.sha256(body).hexdigest(),body_bytes=len(body)))
            return len(self.server.events)
    def answer(self,body,status=200,extra=()):
        try:
            self.send_response(status);self.send_header('Content-Type','application/json; charset=utf-8');self.send_header('Content-Length',str(len(body)));self.send_header('Set-Cookie','fixture=not-for-next; Path=/')
            for k,v in extra:self.send_header(k,v)
            self.end_headers();self.wfile.write(body);self.wfile.flush()
        except (BrokenPipeError,ConnectionResetError):pass
    def do_GET(self):
        n=self.event()
        if self.server.mode in ('bench','short') or n in (1,2,7,9,12):
            self.answer(META);return
        if n==3:
            self.answer(b'{}',302,[('Location','/forbidden')]);return
        if n==4:
            self.answer(b'x'*524289);return
        if n==5:
            try:
                self.send_response(200);self.send_header('Transfer-Encoding','chunked');self.end_headers()
                for _ in range(129):
                    b=b'x'*4096;self.wfile.write(b'%x\r\n'%len(b)+b+b'\r\n')
                self.wfile.write(b'0\r\n\r\n');self.wfile.flush()
            except (BrokenPipeError,ConnectionResetError):pass
            return
        if n==6:
            time.sleep(5.5);self.answer(META);return
        if n==8:
            try:
                self.send_response(200);self.send_header('Content-Length',str(len(META)));self.end_headers();self.wfile.flush()
                time.sleep(5.5);self.wfile.write(META);self.wfile.flush()
            except (BrokenPipeError,ConnectionResetError):pass
            return
        self.answer(b'{}',404)
    def do_POST(self):
        n=self.event(self.rfile.read(int(self.headers.get('Content-Length','0'))))
        self.answer(REPLY if self.path=='/api/generate' and n in (10,11) else b'{}')

def run(name,mode):
    server=Server(mode);t=threading.Thread(target=server.serve_forever,daemon=True);t.start()
    env=dict(os.environ,XDG_CACHE_HOME=str(ROOT/'cache'),XDG_CONFIG_HOME=str(ROOT/'config'),XDG_DATA_HOME=str(ROOT/'data'),POWERSHELL_TELEMETRY_OPTOUT='1')
    try:
        p=subprocess.run([str(ROOT/'pwsh'/'pwsh'),'-NoLogo','-NoProfile','-File',str(ROOT/'client-close.ps1'),str(ROOT/f'{name}-api.ps1'),str(server.server_port),mode],env=env,capture_output=True,text=True,timeout=35)
        if p.returncode:raise RuntimeError(p.stderr+'\n'+p.stdout)
        out={'short':'ok'} if mode=='short' else json.loads(p.stdout)
        with server.mutex:events=list(server.events);connections=server.connections
        assert all(e['cookie'] is None for e in events),events
        assert all(e['path']!='/forbidden' for e in events)
        if mode=='short':assert len(events)==2 and p.stdout.strip()=='short-ok'
        elif mode=='bench':assert len(events)==82 and all(e['method']=='GET' for e in events)
        else:
            assert len(events)==12 and [e['method'] for e in events]==['GET']*9+['POST']*2+['GET'],events
            assert events[9]['body_sha']==events[10]['body_sha'] and events[9]['body_bytes']>0
            assert all(out[k]['failed'] for k in ('redirect','oversize','chunked','delay','slowbody'))
            for k in ('delay','slowbody'):assert 4700<out[k]['elapsed_ms']<5700,out[k]
            assert out['witness']==__import__('base64').b64encode(REPLY).decode()
        return dict(report=out,connections=connections,events=events)
    finally:
        server.shutdown();server.server_close();t.join()

def wire(events):
    return [{k:v for k,v in e.items() if k!='connection'} for e in events]
def main():
    p=argparse.ArgumentParser();p.add_argument('--out',type=pathlib.Path,required=True);a=p.parse_args()
    control={k:run(k,'control') for k in ('before','after-close')}
    assert wire(control['before']['events'])==wire(control['after-close']['events'])
    assert control['before']['connections']==control['after-close']['connections']==12
    assert control['after-close']['events'][1]['connection']=='close'
    assert control['after-close']['events'][9]['connection']!='close'
    short={k:run(k,'short') for k in ('before','after-close')}
    assert short['before']['events']==short['after-close']['events'] and all(x['connections']==2 for x in short.values())
    rounds=[]
    for i in range(4):
        r={}
        for name in (('before','after-close') if i%2==0 else ('after-close','before')):r[name]=run(name,'bench')
        assert wire(r['before']['events'])==wire(r['after-close']['events'])
        assert r['before']['connections']==r['after-close']['connections']==82
        assert all(e['connection']=='close' for e in r['after-close']['events'])
        rounds.append(r)
    def summary(name,phase):
        rows=[r[name]['report'][phase] for r in rounds];return {k:statistics.median(r[k] for r in rows) for k in ('wall_ms','cpu_ms','allocated_bytes')}
    report=dict(control={'same_methods_paths_and_bodies':True,'fresh_connections':True,'short_list_unchanged':True,'no_cookie_or_redirect':True,'same_completion_bytes':True,
                          'before_connection_count':control['before']['connections'],'after_connection_count':control['after-close']['connections'],
                          'before':{k:v for k,v in control['before']['report'].items() if k!='witness'},
                          'after':{k:v for k,v in control['after-close']['report'].items() if k!='witness'}},
                rounds=[{k:dict(report=v['report'],connections=v['connections'])for k,v in r.items()} for r in rounds],
                median={arm:{phase:summary(arm,phase) for phase in ('cold','warm')}for arm in ('before','after-close')},
                scope='actual extracted API functions using PowerShell 7 local synthetic keepalive server; no real Ollama, model startup, or Windows Framework claim')
    a.out.write_text(json.dumps(report,indent=2,sort_keys=True)+'\n');print(json.dumps(report,indent=2,sort_keys=True))
if __name__=='__main__':main()
