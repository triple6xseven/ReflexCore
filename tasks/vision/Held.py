"""Owned offline detector fixture. Never reads a model or opens a capture source."""
import os
import struct
import sys
import time
from pathlib import Path

here = Path(__file__).parent
retry = (here / "started").exists()
(here / "started").touch()
(here / "owned.pid").write_text(str(os.getpid()), encoding="ascii")
mode = os.environ["RV_TEST"]
if mode == "always":
    time.sleep(20)
pipe = sys.stdin.buffer
prefix = pipe.read(3)
header = pipe.read(8) if prefix == b"\xef\xbb\xbf" else prefix + pipe.read(5)
width, height = struct.unpack("<II", header)
assert (width, height) == (320, 180)
assert len(pipe.read(width * height * 4)) == width * height * 4
print("READY", flush=True)
if mode == "once" and not retry:
    time.sleep(20)
print("null" if mode == "invalid" else "[[0,0,2,2,0.75]]", flush=True)
time.sleep(20)
