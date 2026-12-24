"""Owned loopback authority counterexample; never contacts any real service."""
import socket, threading, http.client, json
from contextlib import closing

def listener(port=0):
    s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind(('127.0.0.1',port));s.listen();s.settimeout(3);return s

def serve_conn(sock,name,calls,count):
    with sock:
        sock.settimeout(3)
        f=sock.makefile('rb')
        for i in range(count):
            first=f.readline().decode('ascii').strip()
            assert first.startswith('GET /api/ps HTTP/1.'),first
            while True:
                line=f.readline()
                if line in (b'\r\n',b'\n'):break
                assert line
            calls.append(name)
            body=json.dumps({'models':[{'name':name}]}).encode()
            sock.sendall(b'HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: keep-alive\r\nContent-Length: '+str(len(body)).encode()+b'\r\n\r\n'+body)
        f.close()

def get(c):
    c.request('GET','/api/ps');r=c.getresponse();assert r.status==200;return json.loads(r.read())['models'][0]['name']

with closing(listener()) as old:
    port=old.getsockname()[1]; calls=[]
    with closing(http.client.HTTPConnection('127.0.0.1',port,timeout=3)) as pooled:
        def old_thread():
            s,_=old.accept();old.close();serve_conn(s,'old',calls,2)
        t=threading.Thread(target=old_thread);t.start()
        first=get(pooled)
        with closing(listener(port)) as current:
            def new_thread():
                s,_=current.accept();serve_conn(s,'new',calls,1)
            u=threading.Thread(target=new_thread);u.start()
            old_socket=get(pooled)
            with closing(http.client.HTTPConnection('127.0.0.1',port,timeout=3)) as fresh:
                new_socket=get(fresh)
            t.join();u.join()
        assert (first,old_socket,new_socket)==('old','old','new')
        print(json.dumps({'first':first,'pooled_after_listener_replacement':old_socket,'fresh_after_listener_replacement':new_socket,'requests':calls}))
