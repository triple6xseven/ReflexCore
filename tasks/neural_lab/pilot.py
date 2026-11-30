"""Manual serial pilot with durable attempt history. Stop via the job-local STOP file."""
import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import time
import shutil
from containment import contain_supervisor, cpu_lease

SCRIPTS = Path(__file__).parent
ROOT = Path(os.environ["LOCALAPPDATA"]) / "ReflexNeuralLab"
PLAN = json.loads((SCRIPTS/"pilot-plan.json").read_text())
STEPS = (("smol",), ("qwen",), ("smol","--tune"))


def retained_bytes(path):
    total=0
    with os.scandir(path) as entries:
        for item in entries:
            if item.is_dir(follow_symlinks=False):
                total+=retained_bytes(item.path)
            elif item.is_file(follow_symlinks=False):
                total+=item.stat(follow_symlinks=False).st_size
    return total


def last_input():
    class Input(ctypes.Structure):
        _fields_ = [("size",wintypes.UINT),("tick",wintypes.DWORD)]
    data = Input()
    data.size = ctypes.sizeof(data)
    if not ctypes.windll.user32.GetLastInputInfo(ctypes.byref(data)):
        raise OSError("user activity unavailable")
    return data.tick


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--max-jobs",type=int,choices=(1,2,3),default=3)
    args=parser.parse_args()
    job = ROOT/"language-pilot-v1"
    if PLAN["steps"] != [list(step) for step in STEPS] or PLAN["promotion"]!="none":
        raise ValueError("unapproved pilot operation")
    identity=hashlib.sha256(b"".join((SCRIPTS/name).read_bytes() for name in ("cases.json","train-v1.json","language.py","fetch.py","adapter.py","resources.py","pilot.py","containment.py","pilot-plan.json"))).hexdigest()
    with cpu_lease():
        if retained_bytes(ROOT)+2*1024**2 > min(8,PLAN["max_retained_gib"])*1024**3:
            raise RuntimeError("retention budget")
        return run(job, identity, [[sys.executable,str(SCRIPTS/"language.py"),*step] for step in STEPS], args.max_jobs)


def run(job, identity, commands, max_jobs, activity=last_input):
    contain_supervisor()
    job.mkdir(parents=True,exist_ok=True)
    database=sqlite3.connect(job/"attempts.sqlite",timeout=0)
    # A separate held write transaction expires with the owning process.
    owner=sqlite3.connect(job/"owner.sqlite",timeout=0)
    owner.execute("BEGIN EXCLUSIVE")
    database.execute("CREATE TABLE IF NOT EXISTS attempts(id INTEGER PRIMARY KEY,identity TEXT,step INT,status TEXT,wall REAL)")
    with database:
        database.execute("UPDATE attempts SET status='interrupted',wall=900 WHERE status='running'")
    initial=activity()
    started=time.monotonic()
    spent=database.execute("SELECT coalesce(sum(wall),0) FROM attempts WHERE identity=?",(identity,)).fetchone()[0]
    deadline=started+max(0,min(2700,PLAN["max_wall_seconds"])-spent)
    for _ in range(max_jobs):
        if (job/"STOP").exists() or activity()!=initial or time.monotonic()>=deadline: break
        if shutil.disk_usage(job).free < 12*1024**3: raise RuntimeError("disk reserve")
        done={x[0] for x in database.execute("SELECT step FROM attempts WHERE identity=? AND status='completed'",(identity,))}
        step=next((i for i in range(len(commands)) if i not in done),None)
        if step is None: break
        n=database.execute("SELECT count(*) FROM attempts WHERE identity=? AND step=?",(identity,step)).fetchone()[0]
        if n>=2: raise RuntimeError("attempt allowance exhausted")
        with database:
            attempt=database.execute("INSERT INTO attempts(identity,step,status) VALUES(?,?,'running')",(identity,step)).lastrowid
        then=time.monotonic()
        status="interrupted"
        with (job/f"{attempt}.jsonl").open("xb") as out:
            with subprocess.Popen(commands[step],stdout=out,stderr=out,
                                  creationflags=subprocess.CREATE_NO_WINDOW) as child:
                try:
                    while child.poll() is None:
                        if (job/"STOP").exists() or time.monotonic()>=min(deadline,then+900):
                            child.terminate()
                            break
                        time.sleep(.25)
                    else:
                        status="completed" if child.returncode==0 else "failed"
                finally:
                    if child.poll() is None: child.terminate()
                    child.wait()
        with database:
            database.execute("UPDATE attempts SET status=?,wall=? WHERE id=?",(status,time.monotonic()-then,attempt))
        print(attempt,step,status,flush=True)
        if status!="completed": return 1
    return 0


if __name__=="__main__":
    raise SystemExit(main())
