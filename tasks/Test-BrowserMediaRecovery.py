"""Check native image recovery and queue controls with a disposable Windows profile."""

import argparse
import base64
from collections import Counter
from contextlib import contextmanager
import ctypes
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess
import tempfile
from threading import Event, Thread
import time
import zlib


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def png(color, width=64, height=32):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    header = struct.pack(">IIBBBBB", width, height, 8, 6 if len(color) == 4 else 2, 0, 0, 0)
    pixels = (b"\x00" + bytes(color) * width) * height
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))


def digest(data):
    return hashlib.sha256(data).hexdigest()


def staged_length(path):
    # Directory metadata can lag while a writer holds its exclusive write
    # and rename authority. Read live length via a sharing attributes handle.
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint, ctypes.c_uint,
                                   ctypes.c_void_p, ctypes.c_uint, ctypes.c_uint, ctypes.c_void_p]
    kernel.CreateFileW.restype = ctypes.c_void_p
    kernel.GetFileSizeEx.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_longlong)]
    kernel.CloseHandle.argtypes = [ctypes.c_void_p]
    handle = kernel.CreateFileW(str(path), 0x80, 7, None, 3, 0x00200000, None)
    if handle == ctypes.c_void_p(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        size = ctypes.c_longlong()
        if not kernel.GetFileSizeEx(handle, ctypes.byref(size)):
            raise ctypes.WinError(ctypes.get_last_error())
        return size.value
    finally:
        kernel.CloseHandle(handle)


def jpeg_sample():
    # Solid 64 x 32 RGB samples encoded offline with Pillow. No image library
    # or network dependency for the Windows acceptance harness.
    return base64.b64decode(
        "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHB"
        "wgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIy"
        "MjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAAgAEADASIAAhEBAx"
        "EB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAP/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFQEBAQAAAAAA"
        "AAAAAAAAAAAAAAb/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIRAxEAPwCYCiR4AAAAAAAAAA"
        "AAAD//2Q==")


def check_shelf(exe, profile, folder, options, calls, status, waiting, lookup):
    """Freeze a real queue row and independently challenge each part of the transfer."""
    secret = os.urandom(32).hex()
    before = calls.copy()
    journal = profile / "ReflexCore" / "MediaHunter" / "queue.bin"
    saved = journal.read_bytes()

    def selection(row):
        return {key: row[key] for key in ("id", "name", "bytes", "width", "height")}

    def inventory(action, expected="ok", **payload):
        wire = json.dumps(dict(action=action, owner=secret, **payload)).encode()
        child = subprocess.run([str(exe), "shelf", "inventory"], input=wire, timeout=15, **options)
        require(child.returncode == 0 and not child.stderr and secret.encode() not in child.stdout,
                "Shelf transport or secret exposure")
        state = json.loads(child.stdout)
        require(state["status"] == expected, f"Shelf {action} expected {expected}, got {state['status']}")
        return state

    def preview(selected, allow=False):
        body = json.dumps(selected).encode() + b"\n"
        child = subprocess.run([str(exe), "browser", "media-thumbnail"], input=body, timeout=15, **options)
        require(child.returncode == 0 and not child.stderr and len(child.stdout) < 40 * 1024,
                "Unbounded preview or transport failure")
        rendered = json.loads(child.stdout)
        if not allow:
            require(rendered["status"] == "failed" and "pbgra" not in rendered, "Unverified thumbnail")
            return
        require(rendered["status"] == "preview" and rendered["id"] == selected["id"]
                and set(rendered) == {"status", "id", "width", "height", "source_width", "source_height", "pbgra"}
                and rendered["source_width"] == selected["width"] and rendered["source_height"] == selected["height"]
                and 0 < rendered["width"] <= 96 and 0 < rendered["height"] <= 64,
                "Unexpected preview identity, dimensions or extra fields")
        pixels = base64.b64decode(rendered["pbgra"], validate=True)
        require(len(pixels) == rendered["width"] * rendered["height"] * 4, "Malformed pixels")
        return pixels

    def verified(name):
        return selection(next(item for item in status["jobs"] if item["name"] == name and item["status"] == "verified"))

    require(preview(verified("first.png"), True) == bytes([35, 40, 230, 255]) * 64 * 32,
            "The widget did not read the known RGB fixture")
    preview(verified("photo.jpg"), True)
    webp_pixels = preview(verified("photo.webp"), True)
    created = inventory("create", revision=0, name="From browser")
    cid = created["collections"][0]["id"]
    target = dict(id=cid, revision=created["revision"])
    row = selection(lookup(status, "photo.webp"))
    require(lookup(waiting, "photo.webp")["id"] == row["id"] and lookup(waiting, "photo.webp")["bytes"] == 0,
            "The pending download and publication must share an exact job ID")
    invalid = [dict(row, id="f" * 56), dict(row, name="saved.webp"), dict(row, width=65),
               dict(row, height=33), dict(row, bytes=row["bytes"] + 1)]
    for kind in ("duplicate", "cancelled", "failed"):
        denied = next(item for item in status["jobs"] if item["status"] == kind)
        invalid.append(selection(denied))
    preview(selection(lookup(waiting, "photo.webp")))
    for candidate in invalid:
        preview(candidate)
        inventory("media", "unavailable", job=candidate, **target)
    preview(dict(row, path=str(folder / row["name"])))
    inventory("media", "invalid", job=dict(row, path=str(folder / row["name"])), **target)
    inventory("media", "conflict", job=row, id=cid, revision=0)

    download = folder / row["name"]
    held = folder / "held.webp"
    old = download.stat()
    original = download.read_bytes()
    download.rename(held)
    preview(row)
    inventory("media", "unavailable", job=row, **target)
    download.write_bytes(original)
    require(not os.path.samestat(old, download.stat()), "Expected distinct file identity")
    preview(row)
    inventory("media", "unavailable", job=row, **target)
    download.unlink()
    held.rename(download)
    # Keep the original file but replace its parent. A digest and file ID
    # alone cannot establish the approved directory.
    prior = folder.with_name("prior")
    folder.rename(prior)
    folder.mkdir()
    (prior / download.name).rename(download)
    require(os.path.samestat(old, download.stat()), "Expected stable identity across directory move")
    preview(row)
    inventory("media", "unavailable", job=row, **target)
    download.rename(prior / download.name)
    folder.rmdir()
    prior.rename(folder)
    download.write_bytes(original[:-1] + bytes([original[-1] ^ 1]))
    preview(row)
    inventory("media", "unavailable", job=row, **target)
    download.write_bytes(original)
    require(os.path.samestat(old, download.stat()) and inventory("list") == created,
            "Failed offers changed the collection or released an unexpected file")
    started = time.perf_counter()
    state = inventory("media", job=row, **target)
    elapsed = round((time.perf_counter() - started) * 1000, 3)
    [item] = state["collections"][0]["items"]
    require(item["path"] == str(download) and item["bytes"] == len(original) and item["kind"] == "file"
            and state["revision"] == created["revision"] + 1, "Wrong Shelf reference")
    key = dict(id=cid, revision=state["revision"])
    inventory("media", "invalid", job=row, **key)
    inventory("media", "conflict", job=row, **target)
    checked = inventory("check", item=item["id"], **key)
    image = inventory("thumbnail", "preview", item=item["id"], **key)
    require(base64.b64decode(image["pbgra"], validate=True) == webp_pixels,
            "Shelf and widget disagreed on a small image")
    require(checked == state and inventory("list") == state and image["source_width"] == row["width"]
            and image["source_height"] == row["height"] and download.read_bytes() == original
            and calls == before and journal.read_bytes() == saved, "Readback, network or journal drift")
    return dict(added=1, refused=len(invalid) + 8, process_ms=elapsed, thumbnail=True,
                journal_preserved=True, download_preserved=True, extra_requests=0)


def qualify(exe, work):
    profile = work / "profile"
    folder = work / "images"
    profile.mkdir()
    folder.mkdir()
    env = dict(os.environ, LOCALAPPDATA=str(profile), TEMP=str(work), TMP=str(work),
               REFLEXCORE_FILE_INTELLIGENCE_DISABLED="1")
    options = dict(cwd=work, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                   creationflags=subprocess.CREATE_NO_WINDOW)
    base = [str(exe), "browser"]
    samples = {"/red.png": png((230, 40, 35)), "/blue.png": png((15, 60, 200))}
    samples["/slow.png"] = samples["/red.png"]
    samples["/finish.png"] = samples["/red.png"]
    jpeg = jpeg_sample()
    webp = base64.b64decode(
        "UklGRkwAAABXRUJQVlA4IEAAAACQAwCdASpAACAAPm02mEikIyKhJAgAgA2JZwB2APwAAEEaSMNAAP"
        "6uF//+IZ6PUvD///OwWqs32v9YQcI4AAAA")
    samples.update({"/photo.jpg": jpeg, "/photo.jpeg": jpeg, "/photo.webp": webp,
                    "/wrong.jpg": webp, "/wrong.webp": jpeg, "/mime.webp": webp,
                    "/short.jpg": jpeg[:72], "/short.webp": webp[:42]})
    samples.update({"/green.png": png((12, 144, 14)), "/amber.png": png((214, 137, 13))})
    calls = Counter()
    requests = []
    release = Event()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            calls[self.path] += 1
            requests.append(self.path)
            if self.path not in samples or "Cookie" in self.headers or "Authorization" in self.headers:
                self.send_error(403)
                return
            image = samples[self.path]
            self.send_response(200)
            mime = {".webp": "image/webp", ".jpeg": "image/jpeg", ".jpg": "image/jpeg"}
            self.send_header("Content-Type", "image/jpeg" if self.path == "/mime.webp"
                             else mime.get(Path(self.path).suffix, "image/png"))
            # The first manual cancellation has no advertised length.
            if self.path != "/slow.png" or calls[self.path] != 1:
                self.send_header("Content-Length", str(len(image)))
            self.end_headers()
            if self.path in ("/slow.png", "/finish.png"):
                self.wfile.write(image[:40])
                self.wfile.flush()
                release.wait(timeout=15)
                if self.path == "/finish.png":
                    self.wfile.write(image[40:])
                return
            self.wfile.write(image)

    def wire(name, source, width=64, height=32):
        address = source if "." in source else source + ".png"
        data = dict(url=f"http://127.0.0.1:{server.server_port}/{address}",
                    output=str(folder / name), width=width, height=height)
        return (json.dumps(data) + "\n").encode()

    def control(command, data=b"", expect="ok"):
        child = subprocess.run([*base, command], input=data, timeout=35, **options)
        require(child.returncode == 0 and not child.stderr, f"{command} worker failed")
        if command == "run-media":
            return
        response = json.loads(child.stdout)
        require(response["status"] == expect,
                f"{command} expected {expect}, got {response['status']}: {response.get('reason')}")
        return response

    journal = profile / "ReflexCore" / "MediaHunter" / "queue.bin"

    def without_history_change(*operations):
        # A new DPAPI envelope can contain identical plaintext. Check both raw
        # bytes and file identity, or absence on the first launch.
        before = (journal.stat(), journal.read_bytes()) if journal.exists() else None
        for operation in operations:
            control(operation)
        if before is None:
            require(not journal.exists(), "Idle operation created queue history")
        else:
            require(os.path.samestat(before[0], journal.stat()) and before[1] == journal.read_bytes(),
                    "Idle operation replaced queue history")

    def priority(identity, tier, expect="ok", **extra):
        body = json.dumps(dict(id=identity, priority=tier, **extra)) + "\n"
        return control("media-priority", body.encode(), expect)

    def cancel(identity, status, expect="ok", **extra):
        body = json.dumps(dict(id=identity, status=status, **extra)) + "\n"
        return control("cancel-media", body.encode(), expect)

    def job(response, name):
        matches = [item for item in response["jobs"] if item["name"] == name]
        require(len(matches) == 1, f"Expected one job for {name}")
        return matches[0]

    def observe_partial(name, expected):
        deadline = time.monotonic() + 6
        while True:
            row = job(control("media-status"), name)
            if row.get("progress") is not None:
                break
            require(time.monotonic() < deadline, "Missing live transfer measurement")
            time.sleep(0.08)
        path = folder / f".reflex-media-{row['id']}.partial"
        size = staged_length(path)
        require(size == 40 and row["status"] == "downloading" and row["bytes"] == 0
                and row["progress"] == {"received": size, "expected": expected}
                and not (folder / name).exists(), "Partial bytes leaked into the terminal result")
        journal = profile / "ReflexCore" / "MediaHunter" / "queue.bin"
        before = digest(journal.read_bytes())
        require(job(control("media-status"), name) == row and digest(journal.read_bytes()) == before,
                "A progress check rewrote the journal or changed transfer identity")
        return row

    @contextmanager
    def manual(name, source, width=64, height=32):
        # Keep stdin open until the native receipt or intentional cancellation.
        release.clear()
        previous = set(folder.iterdir())
        with subprocess.Popen([*base, "save-png"], stdin=subprocess.PIPE, **options) as child:
            try:
                child.stdin.write(wire(name, source, width, height))
                child.stdin.flush()
                if source in ("slow", "finish"):
                    deadline = time.monotonic() + 8
                    while True:
                        created = set(folder.glob(".reflex-media-*.partial")) - previous
                        if len(created) == 1:
                            stage, = created
                            if staged_length(stage) == 40:
                                break
                        require(child.poll() is None and time.monotonic() < deadline,
                                "The owned writer never staged the partial response")
                        time.sleep(0.02)
                    require(not (folder / name).exists(), "Published an incomplete image")
                yield child
            finally:
                release.set()
                if child.poll() is None:
                    child.kill()
                    child.wait(timeout=5)

    def receipt(child, status):
        child.wait(timeout=10)
        require(child.returncode == 0 and not child.stderr.read(), "Manual save worker failed")
        result = json.loads(child.stdout.read())
        require(result["status"] == status, f"Expected {status}, received {result['status']}")
        return result

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            without_history_change("run-media", "media-status", "resume-media", "recover-png")
            require(not calls, "Idle operation fetched an image")
            target = folder / "first.png"
            red = samples["/red.png"]
            with manual(target.name, "red") as child:
                result = receipt(child, "verified")
            require(target.read_bytes() == red and result["sha256"] == digest(red)
                    and result["bytes"] == len(red), "Incorrect save or receipt")
            original = target.stat()
            for source, status in (("red", "duplicate"), ("blue", "failed")):
                with manual(target.name, source) as child:
                    receipt(child, status)
                require(os.path.samestat(original, target.stat()) and target.read_bytes() == red,
                        "Existing destination was changed or replaced")

            with manual("cancel.png", "slow") as child:
                direct = observe_partial("cancel.png", None)
                require(direct["channel"] == "manual", "Wrong direct channel")
                cancel(direct["id"], "downloading", "failed")
                require(child.poll() is None, "A queue operation stopped the manual transfer")
                child.stdin.close()
                receipt(child, "cancelled")
            require(set(folder.iterdir()) == {target}, "Cancellation left an effect")

            unrelated = folder / ".reflex-media-unrelated.partial"
            unrelated.write_bytes(b"fixture-owned unrelated data")
            before = unrelated.stat()
            with manual("crash.png", "slow") as child:
                observe_partial("crash.png", len(red))
                child.kill()
                require(child.wait(timeout=5) != 0, "Transfer was not terminated")
            staged, = set(folder.iterdir()) - {target, unrelated}
            partial = staged.stat()
            require(staged.name.endswith(".partial") and staged.read_bytes() == red[:40],
                    "Unexpected crash effect")
            require("progress" not in job(control("media-status"), "crash.png"),
                    "A dead worker still advertised partial transfer bytes")
            interrupted = job(control("recover-png"), "crash.png")
            require(interrupted["status"] == "interrupted", "Pre-publication loss misclassified")
            require(job(control("recover-png"), "crash.png") == interrupted,
                    "Repeated recovery changed the receipt")
            require(os.path.samestat(partial, staged.stat()) and staged.read_bytes() == red[:40],
                    "Recovery changed the incomplete stage")
            require(not (folder / "crash.png").exists()
                    and calls == Counter({"/red.png": 2, "/blue.png": 1, "/slow.png": 2}),
                    "Recovery silently replayed or published a transfer")
            require(os.path.samestat(before, unrelated.stat())
                    and unrelated.read_bytes() == b"fixture-owned unrelated data",
                    "Recovery modified an unrelated partial file")

            expected = calls.copy()
            require(control("pause-media")["paused"], "Queue did not pause")
            pending = {"queued-red.png": "red", "queued-blue.png": "blue",
                       "queued-green.png": "green", "queued-amber.png": "amber"}
            for name, source in pending.items():
                control("queue-png", wire(name, source))
            without_history_change("run-media", "pause-media", "recover-png", "run-media")
            paused = control("media-status")
            require(paused["paused"] and not paused["active"] and calls == expected,
                    "Paused queue fetched data or lost its state")
            ids = {name: job(paused, name)["id"] for name in pending}
            require(len(set(ids.values())) == len(pending) and all(
                job(paused, n)["status"] == "queued" and not (folder / n).exists()
                and job(paused, n)["channel"] == "queue" and job(paused, n)["format"] == "png"
                and job(paused, n)["priority"] == "normal" and job(paused, n)["position"] == rank
                for rank, n in enumerate(pending, 1)),
                    "Pending jobs have ambiguous identities or premature outputs")
            # Reverse the priority edit order within High. Ties still use
            # admission order. New CLI processes independently read the queue.
            priority(ids["queued-amber.png"], "high")
            priority(ids["queued-blue.png"], "high")
            priority(ids["queued-red.png"], "low")
            original_state = journal.read_bytes()
            priority(ids["queued-red.png"], "urgent", "failed")
            priority(ids["queued-red.png"], {"high": None}, "failed")
            priority(ids["queued-red.png"], "high", "failed", force=True)
            priority("0" * 56, "high", "failed")
            priority(interrupted["id"], "high", "failed")
            require(journal.read_bytes() == original_state, "Rejected edit rewrote the journal")
            edited = control("media-status")
            schedule = ["blue", "amber", "green", "red"]
            require(edited["paused"] and not edited["active"] and calls == expected
                    and [j["id"] for j in edited["jobs"]] == [j["id"] for j in paused["jobs"]]
                    and all(job(edited, f"queued-{color}.png")["position"] == i
                            for i, color in enumerate(schedule, 1)),
                    "Changing priority started a job, reordered history or reported the wrong position")
            require(not control("resume-media")["paused"], "Queue did not resume")
            start = len(requests)
            control("run-media")
            observed = requests[start:]
            require(observed == [f"/{color}.png" for color in schedule],
                    "Actual HTTP order did not follow priority and FIFO")
            done = control("media-status")
            priority(ids["queued-red.png"], "high", "failed")
            for name, source in pending.items():
                path = f"/{source}.png"
                expected[path] += 1
                item = job(done, name)
                require(item["id"] == ids[name] and item["status"] == "verified"
                        and item["position"] == 0 and item["priority"] == "normal"
                        and item["bytes"] == len(samples[path])
                        and (folder / name).read_bytes() == samples[path],
                        f"Queued publication did not match {name}")
            control("pause-media")
            queued = control("queue-png", wire("stopped.png", "blue"))
            priority(job(queued, "stopped.png")["id"], "high")
            control("stop-media")
            control("resume-media")
            control("run-media")
            final = control("media-status")
            require(not final["active"] and job(final, "stopped.png")["status"] == "cancelled"
                    and job(final, "stopped.png")["priority"] == "normal"
                    and job(final, "stopped.png")["position"] == 0
                    and not (folder / "stopped.png").exists() and calls == expected,
                    "Cancelled or completed work was replayed")
            # One selected cancellation must leave the lease, the next
            # transfer, the prior verified files and the pause state alone.
            require(control("pause-media")["paused"], "Could not hold the next approvals")
            release.clear()
            prior_files = {p: digest(p.read_bytes()) for p in folder.iterdir()}
            first = control("queue-png", wire("single.png", "slow"))
            selected = job(first, "single.png")["id"]
            second = control("queue-png", wire("skip.png", "blue"))
            skip = job(second, "skip.png")["id"]
            third = control("queue-png", wire("keep.png", "green"))
            cancel(selected, "downloading", "failed")
            cancel(selected, "queued", "failed", path="ignore")
            cancel("0" * 56, "queued", "failed")
            cancel(skip, "queued", "failed", priority="low")
            cancel(skip, "verified", "failed")
            narrowed = cancel(skip, "queued")
            cancel(skip, "queued", "failed")
            require(narrowed["paused"] and not narrowed["active"]
                    and job(narrowed, "skip.png")["status"] == "cancelled"
                    and job(narrowed, "keep.png")["id"] == job(third, "keep.png")["id"]
                    and job(narrowed, "keep.png")["position"] == 2 and calls == expected,
                    "Cancelling one waiting job altered other jobs or sent a request")
            control("resume-media")
            with subprocess.Popen([*base, "run-media"], stdin=subprocess.DEVNULL, **options) as worker:
                try:
                    deadline = time.monotonic() + 8
                    while not (set(folder.iterdir()) - prior_files.keys()) or calls["/slow.png"] == expected["/slow.png"]:
                        require(worker.poll() is None and time.monotonic() < deadline,
                                "Selected transfer never started")
                        time.sleep(0.03)
                    require(observe_partial("single.png", len(red))["id"] == selected,
                            "Wrong background job owned progress")
                    cancel(selected, "queued", "failed")
                    start = time.perf_counter()
                    request = cancel(selected, "downloading")
                    require(job(request, "single.png")["status"] == "cancelling"
                            and "progress" not in job(request, "single.png") and request["active"]
                            and not request["paused"], "Premature cancellation receipt")
                    cancel(selected, "downloading", "failed")
                    while True:
                        transition = control("media-status")
                        if job(transition, "single.png")["status"] == "cancelled":
                            break
                        require(worker.poll() is None and time.monotonic() < deadline, "Missing worker confirmation")
                        time.sleep(0.03)
                    terminal_ms = round((time.perf_counter() - start) * 1000, 3)
                    # The next request waits for the single-threaded server.
                    # The cancelled job had to terminate before we released it.
                    release.set()
                    require(worker.wait(timeout=8) == 0, "Other jobs failed to continue")
                finally:
                    release.set()
                    if worker.poll() is None:
                        worker.kill()
                        worker.wait(timeout=5)
            expected.update({"/slow.png": 1, "/green.png": 1})
            continued = control("media-status")
            keep = job(continued, "keep.png")
            cancel(keep["id"], "downloading", "failed")
            require(not continued["active"] and not continued["paused"]
                    and keep["status"] == "verified" and (folder / "keep.png").read_bytes() == samples["/green.png"]
                    and set(folder.iterdir()) == set(prior_files) | {folder / "keep.png"}
                    and all(digest(p.read_bytes()) == sha for p, sha in prior_files.items())
                    and calls == expected, "Another job changed, a stage leaked, or the worker replayed a request")

            # Stop must reach an active background transfer without waiting
            # for the server to finish. A second consumer must not send a GET.
            live_before = set(folder.iterdir())
            release.clear()
            control("queue-png", wire("active-stop.png", "slow"))
            with subprocess.Popen([*base, "run-media"], stdin=subprocess.DEVNULL, **options) as worker:
                try:
                    deadline = time.monotonic() + 8
                    while not (set(folder.iterdir()) - live_before):
                        require(worker.poll() is None and time.monotonic() < deadline,
                                "Background transfer never staged data")
                        time.sleep(0.03)
                    active = control("media-status")
                    require(active["active"], "Missing active lease")
                    priority(job(active, "active-stop.png")["id"], "low", "failed")
                    queued = control("queue-png", wire("waiting.png", "amber"))
                    changed = priority(job(queued, "waiting.png")["id"], "high")
                    require(job(changed, "active-stop.png")["status"] == "downloading"
                            and job(changed, "waiting.png")["position"] == 1
                            and job(changed, "waiting.png")["priority"] == "high",
                            "Pending override displaced the active worker")
                    observe_partial("active-stop.png", len(red))
                    without_history_change("run-media")
                    require(worker.poll() is None, "A competing launch displaced the active worker")
                    control("stop-media")
                    require(worker.wait(timeout=6) == 0, "Cooperative background stop failed")
                finally:
                    release.set()
                    if worker.poll() is None:
                        worker.kill()
                        worker.wait(timeout=5)
            expected["/slow.png"] += 1
            final = control("media-status")
            require(not final["active"] and job(final, "active-stop.png")["status"] == "cancelled"
                    and job(final, "waiting.png")["status"] == "cancelled"
                    and set(folder.iterdir()) == live_before and calls == expected,
                    "Concurrent ownership, stop or stage cleanup failed")
            for name, source in (("saved.jpg", "photo.jpeg"), ("saved.jpeg", "photo.jpg"),
                                 ("saved.webp", "photo.webp")):
                with manual(name, source) as child:
                    result = receipt(child, "verified")
                data = samples["/" + source]
                artifact = folder / name
                require(artifact.read_bytes() == data and result["sha256"] == digest(data)
                        and result["bytes"] == len(data), "Photo changed during publication")
                prior = artifact.stat()
                with manual(name, source) as child:
                    receipt(child, "duplicate")
                require(os.path.samestat(prior, artifact.stat()) and artifact.read_bytes() == data,
                        "Duplicate photo replaced an existing file")
            for name, source in (("wrong.jpg", "wrong.jpg"), ("wrong.webp", "wrong.webp"),
                                 ("mime.webp", "mime.webp"), ("short.jpg", "short.jpg"),
                                 ("short.webp", "short.webp"), ("renamed.png", "photo.webp")):
                previous = set(folder.iterdir())
                with manual(name, source) as child:
                    receipt(child, "failed")
                require(set(folder.iterdir()) == previous and not (folder / name).exists(),
                        "Rejected image was published or left an incomplete file")
            # Stop above is persistent. Foreground saves must not resume a
            # background worker or grant an implicit retry of cancelled jobs.
            photos = ("photo.jpg", "photo.webp")
            before = calls.copy()
            for name in photos:
                control("queue-png", wire(name, name))
            control("run-media")
            waiting = control("media-status")
            require(waiting["paused"] and not waiting["active"] and calls == before
                    and all(job(waiting, name)["status"] == "queued"
                            and job(waiting, name)["format"] == name.split(".")[-1]
                            and job(waiting, name)["channel"] == "queue"
                            and not (folder / name).exists() for name in photos),
                    "A photo escaped the stopped queue")
            require(not control("resume-media")["paused"], "Photo queue did not resume")
            control("run-media")
            recovered = control("recover-png")
            require(calls == before + Counter("/" + name for name in photos),
                    "Unexpected request or retry while resuming photos")
            for name in photos:
                require(job(recovered, name)["status"] == "verified"
                        and (folder / name).read_bytes() == samples["/" + name],
                        "Photo queue or recovery returned incorrect results")
            shelf = check_shelf(exe, profile, folder, options, calls, recovered, waiting, job)
            with manual("finish.png", "finish") as child:
                row = observe_partial("finish.png", len(red))
                release.set()
                verified = receipt(child, "verified")
            done = job(control("media-status"), "finish.png")
            require(done["id"] == row["id"] and "progress" not in done and done["status"] == "verified"
                    and done["bytes"] == len(red) and verified["sha256"] == digest(red)
                    and (folder / "finish.png").read_bytes() == red and calls["/finish.png"] == 1,
                    "A slow transfer did not become the same verified file")
            # A fresh profile has no encoder. Neither the query nor the absence
            # of a package may authorize a download or a metadata-only match.
            saved, previous_calls = journal.read_bytes(), calls.copy()
            query = dict(ids=[done["id"]], include="sunset", minimum=270, remember=True)
            with subprocess.Popen([*base, "media-rank"], stdin=subprocess.PIPE, **options) as rank:
                try:
                    rank.stdin.write((json.dumps(query) + "\n").encode())
                    rank.stdin.flush()
                    missing = receipt(rank, "failed")
                    require("image model" in missing["reason"] and "rows" not in missing,
                            "Missing model did not fail explicitly")
                finally:
                    if rank.poll() is None:
                        rank.kill()
                        rank.wait(timeout=5)
            require(not (journal.parent / "subject-cache.bin").exists(), "Unexpected vector cache")
            cache = journal.parent / "subject-cache.bin"
            cache.write_bytes(b"unknown evidence")
            control("media-forget-vectors", expect="failed")
            require(cache.read_bytes() == b"unknown evidence" and journal.read_bytes() == saved and
                    calls == previous_calls and (folder / "finish.png").read_bytes() == red,
                    "Subject operations altered unrelated state")
            # More than 32,000,000 decoded bytes. Check independent pixels,
            # the full source hash and refusal before a request above UHD.
            samples["/uhd.png"] = png((211, 47, 19, 255), 3840, 2160)
            samples["/short-uhd.png"] = samples["/uhd.png"][:-12]
            before_uhd = set(folder.iterdir())
            with manual("wide.png", "uhd", 3841, 2160) as worker:
                receipt(worker, "failed")
            require(not calls["/uhd.png"], "Oversized dimensions reached the download")
            with manual("truncated.png", "short-uhd", 3840, 2160) as worker:
                receipt(worker, "failed")
            require(set(folder.iterdir()) == before_uhd, "Invalid 4K bytes left a stage or output")
            with manual("uhd.png", "uhd", 3840, 2160) as worker:
                result = receipt(worker, "verified")
            require(result["sha256"] == digest(samples["/uhd.png"])
                    and (folder / "uhd.png").read_bytes() == samples["/uhd.png"], "Wrong UHD original")
            row = job(control("media-status"), "uhd.png")
            selected = {key: row[key] for key in ("id", "name", "bytes", "width", "height")}
            thumb = control("media-thumbnail", (json.dumps(selected) + "\n").encode(), "preview")
            require((thumb["source_width"], thumb["source_height"], thumb["width"], thumb["height"]) ==
                    (3840, 2160, 96, 54) and thumb["id"] == row["id"]
                    and base64.b64decode(thumb["pbgra"], validate=True) == bytes((19, 47, 211, 255)) * 96 * 54
                    and calls["/uhd.png"] == 1, "Invalid UHD preview or duplicate request")
            return dict(uhd_rgba=True, active_stop=True, downloads=dict(calls), priority_http_order=observed, shelf=shelf,
                        missing_subject_model=True, unknown_cache_preserved=True,
                        cancel_one=dict(queued=True, active=True, continued=True, refused=10, terminal_ms=terminal_ms),
                        progress=dict(received=40, expected=len(red), unknown_length=True,
                                      manual=True, background=True, withdrawn_on_owner_exit=True, completed=True),
                        photo_manual=3, photo_rejections=6, photo_queue=2,
                        photo_sha256={"jpg": digest(jpeg), "webp": digest(webp)},
                        png_sha256={k: digest(v) for k, v in samples.items() if k.endswith(".png")},
                        interrupted=interrupted["status"], verified_queue=len(ids),
                        duplicate_preserved=True, collision_preserved=True, stopped=True)
        finally:
            release.set()
            server.shutdown()
            thread.join(timeout=3)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    args = parser.parse_args()
    require(os.name == "nt", "Windows is required")
    exe = args.exe.resolve(strict=True)
    parent = Path(os.environ["LOCALAPPDATA"]) / "ReflexCore" / "testing"
    require(parent.resolve() == parent, "Refusing redirected scratch root")
    parent.mkdir(parents=True, exist_ok=True)
    require(parent.resolve(strict=True) == parent, "Scratch root changed")
    work = Path(tempfile.mkdtemp(prefix="media-recovery-", dir=parent))
    identity = work.stat()
    print(f"Owned test root: {work}", flush=True)
    try:
        result = qualify(exe, work)
    finally:
        require(work.parent == parent and work.resolve(strict=True) == work
                and os.path.samestat(identity, work.stat()), "Scratch directory identity changed")
        for entry in work.rglob("*"):
            require(not entry.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT,
                    "Refusing to clean redirected entries")
        shutil.rmtree(work)
        require(not work.exists(), "Scratch cleanup failed")
    print(json.dumps(dict(result, native_sha256=digest(exe.read_bytes()), removed=True)))


if __name__ == "__main__":
    main()
