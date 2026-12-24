"""Owned generated process fixture; concurrent stdout and stderr."""
import os,sys,threading,time
out=int(sys.argv[1]);err=int(sys.argv[2]);late=sys.argv[3]=='timeout'
def emit(fd,n,b):
    chunk=b*8192
    try:
        while n:
            w=os.write(fd,chunk[:min(n,len(chunk))]);n-=w
    except BrokenPipeError:
        pass
a=threading.Thread(target=emit,args=(1,out,b'a'));b=threading.Thread(target=emit,args=(2,err,b'b'));a.start();b.start();a.join();b.join()
if late:time.sleep(30)
