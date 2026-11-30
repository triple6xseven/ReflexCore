"""Experimental CPU envelopes in bytes. Deep qualification keeps its own published limits."""
import ctypes
from ctypes import wintypes
import time
import json

MIB=1024**2
PRIVATE_ESTIMATE={"smol":1024*MIB,"qwen":2454*MIB}
RAM_RESERVE=768*MIB
COMMIT_RESERVE=1024*MIB


class Performance(ctypes.Structure):
    _fields_ = [("cb",wintypes.DWORD)]+[(s,ctypes.c_size_t) for s in (
        "commit","limit","peak","physical","available","cache","kernel","paged","nonpaged","page"
    )]+[(s,wintypes.DWORD) for s in ("handles","processes","threads")]


def headroom():
    data=Performance()
    data.cb=ctypes.sizeof(data)
    if not ctypes.windll.psapi.GetPerformanceInfo(ctypes.byref(data),data.cb) or not data.page:
        raise OSError("Windows headroom counters unavailable")
    return {"available":data.available*data.page,"commit":(data.limit-data.commit)*data.page}


def shortfalls(profile, reading, cold):
    expected=PRIVATE_ESTIMATE[profile] if cold else 0
    return {"physical":max(0,RAM_RESERVE+expected-reading["available"]),
            "commit":max(0,COMMIT_RESERVE+expected-reading["commit"])}


def check(profile,cold):
    missing=shortfalls(profile,headroom(),cold)
    if any(missing.values()):
        raise RuntimeError(f"experimental CPU memory threshold: {missing}")


if __name__=="__main__":
    n=256
    start=time.perf_counter_ns()
    rows=[headroom() for _ in range(n)]
    print(json.dumps({"schema":"reflex.neural.windows.headroom.v1","samples":n,
        "mean_sensor_us":(time.perf_counter_ns()-start)/1000/n,"initial":rows[0],
        "minimum":{key:min(row[key] for row in rows) for key in rows[0]}}))
