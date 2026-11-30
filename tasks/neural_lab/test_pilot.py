"""Exercise supervisor death, exclusive ownership, STOP and exactly-once completion on Windows."""
from contextlib import closing
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time

import psutil
from pilot import run


def supervisor(root, mode):
    action = "import os,time; print(os.getpid(),flush=True); time.sleep(120)" if mode == "wait" else "print('fixture done')"
    return run(root, "contract-fixture", [[sys.executable, "-c", action]], 1, activity=lambda: 0)


def start(root, mode):
    return subprocess.Popen([sys.executable,__file__,str(root),mode], creationflags=subprocess.CREATE_NO_WINDOW,
                            stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)


def child_pid(root):
    limit = time.monotonic()+10
    while time.monotonic()<limit:
        first = root/"1.jsonl"
        if first.exists() and first.read_bytes().strip():
            return int(first.read_bytes())
        time.sleep(.025)
    raise RuntimeError("fixture did not start")


def verify(crash):
    with tempfile.TemporaryDirectory() as temp:
        root=Path(temp)
        with start(root, "wait") as owner:
            child=psutil.Process(child_pid(root))
            with start(root,"finish") as competing:
                assert competing.wait(10)!=0
            if crash:
                owner.kill()
            else:
                (root/"STOP").touch()
            owner.wait(10)
            child.wait(10)
        (root/"STOP").unlink(missing_ok=True)
        for _ in range(2):
            with start(root,"finish") as resumed:
                assert resumed.wait(10)==0
        with closing(sqlite3.connect(root/"attempts.sqlite")) as db:
            rows=db.execute("select status,wall from attempts order by id").fetchall()
        assert [row[0] for row in rows] == ["interrupted","completed"]
        assert rows[0][1] == 900 if crash else rows[0][1] < 10


if __name__=="__main__":
    if len(sys.argv)>1:
        raise SystemExit(supervisor(Path(sys.argv[1]),sys.argv[2]))
    verify(False)
    verify(True)
    print("Both Windows interruption scenarios passed, including orphan cleanup, exclusive ownership and idempotent resume.")
