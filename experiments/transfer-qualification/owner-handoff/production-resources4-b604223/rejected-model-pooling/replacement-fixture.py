"""Loopback replacement with old accepted socket intentionally left open."""
import hashlib,json,os,pathlib,select,socket,subprocess,threading,time
ROOT=pathlib.Path(__file__).resolve().parent
def listener(port=0):
    s=socket.socket(socket.AF_INET,socket.SOCK_STREAM);s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind(('127.0.0.1',port));s.listen(4);s.settimeout(4);return s
def request(sock):
    sock.settimeout(4);data=b''
    while not data.endswith(b'\r\n\r\n'):
        b=sock.recv(1)
        if not b:
            if data:raise AssertionError('partial request')
            return None
        data+=b
        if len(data)>8192:raise AssertionError('header')
    lines=data.decode('ascii').split('\r\n')
    assert lines[0]=='GET /api/ps HTTP/1.1',lines[0]
    return next((x.split(':',1)[1].strip() for x in lines[1:] if x.lower().startswith('connection:')),None)
def respond(sock,name):
    b=json.dumps({'models':[{'name':name}]},separators=(',',':')).encode()
    # Ignore Connection: close deliberately and keep server-side socket open.
    sock.sendall(b'HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: '+str(len(b)).encode()+b'\r\n\r\n'+b)
def run(kind):
    first=listener();port=first.getsockname()[1];seen=[];errors=[]
    def worker():
        old=None;new=None;replacement=None
        try:
            old,_=first.accept();old.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
            h=request(old);seen.append({'provider':'old','connection_header':h})
            first.close();replacement=listener(port)
            respond(old,'old:instance')
            until=time.monotonic()+5;live=[old,replacement]
            while time.monotonic()<until:
                ready,_,_=select.select(live,[],[],max(0,until-time.monotonic()))
                if not ready:break
                for s in ready:
                    if s is old:
                        if not old.recv(1,socket.MSG_PEEK):
                            live.remove(old);continue
                        h=request(old);seen.append({'provider':'old','connection_header':h})
                        respond(old,'old:instance');return
                    else:
                        new,_=replacement.accept();new.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
                        h=request(new);seen.append({'provider':'new','connection_header':h})
                        respond(new,'new:instance');return
            raise AssertionError('no second request')
        except Exception as e:errors.append(str(e))
        finally:
            for s in (old,new,replacement,first):
                if s:
                    try:s.close()
                    except OSError:pass
    t=threading.Thread(target=worker,daemon=True);t.start()
    env=dict(os.environ,XDG_CACHE_HOME=str(ROOT/'cache'),XDG_CONFIG_HOME=str(ROOT/'config'),XDG_DATA_HOME=str(ROOT/'data'),POWERSHELL_TELEMETRY_OPTOUT='1')
    p=subprocess.run([str(ROOT/'pwsh'/'pwsh'),'-NoLogo','-NoProfile','-File',str(ROOT/'client-close.ps1'),str(ROOT/f'{kind}-api.ps1'),str(port),'swap'],env=env,capture_output=True,text=True,timeout=10)
    t.join(6)
    if p.returncode or errors:raise RuntimeError(p.stderr+str(errors))
    return {'observed':json.loads(p.stdout),'accepted_by':seen}
if __name__=='__main__':
    report={k:run(k) for k in ('before','after','after-close')}
    assert report['before']['observed']==['old:instance','new:instance'],report
    assert report['after']['observed']==['old:instance','old:instance'],report
    assert report['after-close']['observed']==['old:instance','old:instance'],report
    assert all(x['connection_header']=='close' for x in report['after-close']['accepted_by'])
    (ROOT/'replacement-results.json').write_text(json.dumps(report,indent=2,sort_keys=True)+'\n')
    print(json.dumps(report,indent=2,sort_keys=True))
