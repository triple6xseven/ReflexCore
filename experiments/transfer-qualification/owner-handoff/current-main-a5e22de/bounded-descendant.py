import subprocess,sys
if sys.argv[1]=='descendant':
    subprocess.Popen([sys.executable,'-c','import time; time.sleep(.75)'])
print('ok',flush=True)
