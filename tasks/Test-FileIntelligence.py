"""Qualify Windows File Intelligence against an independently witnessed owned fixture."""

import argparse
from contextlib import closing
import ctypes
from ctypes import wintypes
import hashlib
import json
import math
import msvcrt
import os
from pathlib import Path
from queue import Empty, Queue
import shutil
import sqlite3
import stat
import statistics
import subprocess
from threading import Thread
import time
import uuid


REPARSE = stat.FILE_ATTRIBUTE_REPARSE_POINT
OUTPUT_LIMIT = 4 << 20
FIXTURE_RELATIVE = Path("ReflexCore", "testing", "file-intelligence")
EVIDENCE_RELATIVE = Path("ReflexCore", "evidence", "file-intelligence")
DB_RELATIVE = Path("profile", "ReflexCore", "file-intelligence", "index.sqlite3")


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def long_path(path):
    value = str(path)
    return value if value.startswith("\\\\?\\") else "\\\\?\\" + value


def entry_stat(path):
    return os.lstat(long_path(path))


def identity(path, is_directory):
    result = entry_stat(path)
    require(not result.st_file_attributes & REPARSE, f"Unexpected reparse point: {path}")
    require(stat.S_ISDIR(result.st_mode) == is_directory, f"Unexpected entry type: {path}")
    return result.st_dev, result.st_ino


def check_parents(directory):
    for ancestor in reversed([directory, *directory.parents]):
        identity(ancestor, True)


def prepare_base(relative):
    directory = Path(os.environ["LOCALAPPDATA"])
    require(directory.is_absolute(), "LOCALAPPDATA must be an absolute path")
    check_parents(directory)
    for part in relative.parts:
        directory /= part
        directory.mkdir(exist_ok=True)
        identity(directory, True)
    return directory


def nodes(root, exact_identity=True):
    """Enumerate the synthetic tree without dereferencing any reparse points."""
    for entry in os.scandir(long_path(root)):
        path = root / entry.name
        metadata = entry_stat(path) if exact_identity else entry.stat(follow_symlinks=False)
        yield path, metadata
        if stat.S_ISDIR(metadata.st_mode) and not metadata.st_file_attributes & REPARSE:
            yield from nodes(path, exact_identity)


def sha256(path):
    with open(long_path(path), "rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def source_witness(root):
    rows = {}
    for path, st in nodes(root):
        key = path.relative_to(root).as_posix()
        common = (st.st_dev, st.st_ino, st.st_birthtime_ns, st.st_file_attributes)
        if stat.S_ISDIR(st.st_mode) or st.st_file_attributes & REPARSE:
            rows[key] = (*common, st.st_mtime_ns)
        else:
            rows[key] = (*common, st.st_size, st.st_mtime_ns, st.st_nlink, sha256(path))
    return rows


class Workspace:
    """One owned run, with an independent identity ledger for cleanup."""

    def __init__(self):
        self.base = prepare_base(FIXTURE_RELATIVE)
        self.token = uuid.uuid4().hex
        self.root = self.base / self.token
        self.source = self.root / "source"
        self.profile = self.root / "profile"
        self.outside = self.root / "outside"
        self.db = self.root / DB_RELATIVE
        self.evidence = prepare_base(EVIDENCE_RELATIVE) / self.token
        self.evidence.mkdir()
        self.report_path = self.evidence / "qualification.json"
        self.report = {
            "schema": "reflexcore.file_intelligence.qualification.v1",
            "os": os.name,
            "logical_cpus": os.cpu_count(),
            "run_id": self.token,
            "scratch_path": str(self.root),
            "free_before_fixture_bytes": shutil.disk_usage(self.base).free,
            "checks": {},
        }
        self.persist()
        self.root.mkdir()
        self.pin = identity(self.root, True)
        self.directories = {self.root: self.pin}
        self.files = {}
        self.links = {}
        self.write(self.root / ".owner", self.token.encode("ascii"))
        for path in (self.source, self.profile, self.outside):
            self.mkdir(path)
        self.active_workers = set()

    def persist(self):
        self.report_path.write_text(json.dumps(self.report, indent=2, ensure_ascii=False) + "\n",
                                    encoding="utf-8")

    def verify_root(self):
        check_parents(self.root)
        require(self.root.name == self.token and self.root.parent == self.base
                and identity(self.root, True) == self.pin,
                "The isolated run directory changed")
        marker = self.root / ".owner"
        require(identity(marker, False) == self.files[marker]
                and marker.read_bytes() == self.token.encode("ascii"),
                "Run ownership marker changed")

    def owned(self, path):
        require(path.is_relative_to(self.root) and path != self.root,
                "Test mutation escaped the run directory")
        require(path.parent in self.directories
                and identity(path.parent, True) == self.directories[path.parent],
                f"Fixture parent changed: {path.parent}")

    def mkdir(self, path):
        self.owned(path)
        os.mkdir(long_path(path))
        self.directories[path] = identity(path, True)

    def write(self, path, content):
        self.owned(path)
        with open(long_path(path), "xb") as file:
            file.write(content)
        self.files[path] = identity(path, False)

    def move(self, old, new):
        self.owned(old)
        self.owned(new)
        require(identity(old, False) == self.files[old] and not new.exists(),
                "Fixture move precondition failed")
        os.rename(long_path(old), long_path(new))
        self.files[new] = self.files.pop(old)
        require(identity(new, False) == self.files[new], "Move did not preserve the file identity")

    def delete(self, path):
        self.owned(path)
        require(identity(path, False) == self.files[path], "Fixture deletion lost identity")
        os.unlink(long_path(path))
        del self.files[path]

    def overwrite(self, path, content):
        self.owned(path)
        require(identity(path, False) == self.files[path], "Fixture update lost identity")
        with open(long_path(path), "wb") as file:
            file.write(content)
        require(identity(path, False) == self.files[path], "Fixture update replaced the file")

    def hardlink(self, original, path):
        self.owned(path)
        require(identity(original, False) == self.files[original], "Hard-link target changed")
        os.link(long_path(original), long_path(path))
        self.files[path] = identity(path, False)
        require(self.files[path] == self.files[original], "Hard-link identity disagrees")

    def junction(self, directory, path):
        self.owned(path)
        require(identity(directory, True) == self.directories[directory], "Junction target changed")
        environment = os.environ | {"REFLEX_TEST_JUNCTION_SOURCE": str(path),
                                    "REFLEX_TEST_JUNCTION_TARGET": str(directory)}
        powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
        execution = subprocess.run(
            [str(powershell), "-NoProfile", "-NonInteractive", "-Command",
             "New-Item -ItemType Junction -Path $env:REFLEX_TEST_JUNCTION_SOURCE "
             "-Target $env:REFLEX_TEST_JUNCTION_TARGET -ErrorAction Stop | Out-Null"],
            env=environment, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW,
        )
        if execution.returncode:
            self.report["checks"]["junction_fixture"] = {
                "available": False,
                "reason": "Windows declined ordinary-user junction creation",
            }
            return False
        st = entry_stat(path)
        require(st.st_file_attributes & REPARSE and stat.S_ISDIR(st.st_mode),
                "Junction creation did not produce the expected reparse point")
        self.links[path] = st.st_dev, st.st_ino
        return True

    def cleanup(self):
        self.verify_root()
        require(not self.active_workers, "A test-created worker is still running")
        contents = list(nodes(self.root))
        allowed_profile_directories = {self.profile, self.db.parent, self.db.parent.parent}
        allowed_db_paths = {self.db, Path(str(self.db) + "-wal"), Path(str(self.db) + "-shm"),
                            Path(str(self.db) + "-journal")}
        # Validate all identities before the first removal. No traversal crosses links.
        for path, st in contents:
            actual = st.st_dev, st.st_ino
            if st.st_file_attributes & REPARSE:
                require(self.links.get(path) == actual, f"Unknown reparse point: {path}")
            elif stat.S_ISDIR(st.st_mode):
                require(self.directories.get(path) == actual or path in allowed_profile_directories,
                        f"Unknown fixture directory: {path}")
            else:
                require(self.files.get(path) == actual
                        or (path in allowed_db_paths and st.st_nlink == 1),
                        f"Unknown fixture file: {path}")
        self.report["cleanup_snapshot"] = {
            "known_paths": len(contents),
            "logical_bytes_before_cleanup": sum(
                st.st_size for _, st in contents if stat.S_ISREG(st.st_mode)
            ),
        }
        self.persist()
        for path, old in sorted(contents, key=lambda row: len(row[0].parts), reverse=True):
            current = entry_stat(path)
            require((old.st_dev, old.st_ino) == (current.st_dev, current.st_ino)
                    and old.st_file_attributes == current.st_file_attributes,
                    f"Fixture entry changed during cleanup: {path}")
            if stat.S_ISDIR(current.st_mode):
                os.rmdir(long_path(path))
            else:
                os.unlink(long_path(path))
        require(identity(self.root, True) == self.pin, "Run root changed before cleanup")
        os.rmdir(long_path(self.root))
        self.report["cleanup"] = {
            "removed": not self.root.exists(),
            "free_after_cleanup_bytes": shutil.disk_usage(self.base).free,
        }


def allocation_bytes(path):
    identity(path, False)

    class StandardInformation(ctypes.Structure):
        _fields_ = [("allocation", ctypes.c_longlong), ("length", ctypes.c_longlong),
                    ("links", wintypes.DWORD), ("delete_pending", ctypes.c_ubyte),
                    ("directory", ctypes.c_ubyte)]

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    query = kernel.GetFileInformationByHandleEx
    query.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    query.restype = wintypes.BOOL
    info = StandardInformation()
    with open(long_path(path), "rb") as stream:
        if query(msvcrt.get_osfhandle(stream.fileno()), 1, ctypes.byref(info), ctypes.sizeof(info)):
            return info.allocation
    return None



class ProcessMemory(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("PageFaultCount", wintypes.DWORD),
        *((name, ctypes.c_size_t) for name in (
            "PeakWorkingSetSize", "WorkingSetSize", "QuotaPeakPagedPoolUsage",
            "QuotaPagedPoolUsage", "QuotaPeakNonPagedPoolUsage", "QuotaNonPagedPoolUsage",
            "PagefileUsage", "PeakPagefileUsage", "PrivateUsage",
        )),
    ]


def sample_worker(process):
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    get_memory = ctypes.WinDLL("psapi", use_last_error=True).GetProcessMemoryInfo
    get_memory.argtypes = [wintypes.HANDLE, ctypes.POINTER(ProcessMemory), wintypes.DWORD]
    get_memory.restype = wintypes.BOOL
    handle = wintypes.HANDLE(int(process._handle))
    memory = ProcessMemory()
    memory.cb = ctypes.sizeof(memory)
    working_set = None
    if get_memory(handle, ctypes.byref(memory), memory.cb):
        working_set = memory.PeakWorkingSetSize
    times = (wintypes.FILETIME * 4)()
    get_times = kernel.GetProcessTimes
    get_times.argtypes = [wintypes.HANDLE, *([ctypes.POINTER(wintypes.FILETIME)] * 4)]
    get_times.restype = wintypes.BOOL
    cpu_ms = None
    clock = lambda filetime: (filetime.dwHighDateTime << 32) + filetime.dwLowDateTime
    if get_times(handle, *(ctypes.byref(item) for item in times)):
        cpu_ms = (clock(times[2]) + clock(times[3])) / 10_000
    return {"peak_working_set_bytes": working_set, "cpu_ms": cpu_ms}


class Worker:
    """Own the request pipe, process and output readers for one CLI invocation."""

    def __init__(self, workspace, exe, operation, request):
        self.workspace = workspace
        self.events = Queue(maxsize=256)
        self.progress = []
        self.stderr_size = 0
        self.diagnostic = []
        self.output = b""
        self.operation = operation
        self.sent = False
        self.started = time.perf_counter()
        env = os.environ | {name: str(workspace.profile) for name in ("LOCALAPPDATA", "TEMP", "TMP")}
        env.pop("REFLEXCORE_QUEUE_MANIFEST", None)
        self.child = subprocess.Popen(
            [str(exe), "files", operation], cwd=workspace.profile, env=env,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        workspace.active_workers.add(self.child)
        self.readers = [Thread(target=self.read_stdout, daemon=True),
                        Thread(target=self.read_stderr, daemon=True)]
        for reader in self.readers:
            reader.start()
        if request is not None:
            self.send(request)

    def send(self, request):
        require(not self.sent and self.child.poll() is None, "Worker request has no live input")
        self.child.stdin.write(json.dumps(request, ensure_ascii=False).encode("utf-8") + b"\n")
        self.child.stdin.flush()
        self.sent = True

    def read_stdout(self):
        first = self.child.stdout.read(OUTPUT_LIMIT + 1)
        self.output = first
        if len(first) > OUTPUT_LIMIT:
            while self.child.stdout.read(65536):
                pass

    def read_stderr(self):
        for line in self.child.stderr:
            self.stderr_size += len(line)
            if self.stderr_size > OUTPUT_LIMIT:
                continue
            try:
                event = json.loads(line)
            except (ValueError, UnicodeDecodeError):
                self.diagnostic.append(line.decode("utf-8", errors="replace").strip())
                continue
            if not isinstance(event, dict):
                self.diagnostic.append("Invalid progress record")
                continue
            if len(self.progress) < 256:
                self.progress.append(event)
            if not self.events.full():
                self.events.put(event)

    def await_progress(self, timeout=20):
        end = time.monotonic() + timeout
        while self.child.poll() is None and time.monotonic() < end:
            try:
                item = self.events.get(timeout=0.1)
            except Empty:
                continue
            if item.get("phase") == "enumerating":
                return item
        raise RuntimeError("The scan did not expose a live enumerating progress record")

    def stop(self):
        if not self.child.stdin.closed:
            self.child.stdin.close()

    def finish(self, timeout=45):
        try:
            self.child.wait(timeout=timeout)
            elapsed_ms = (time.perf_counter() - self.started) * 1000
            process_stats = sample_worker(self.child)
        except subprocess.TimeoutExpired as error:
            self.stop()
            self.child.kill()
            self.child.wait(timeout=5)
            raise RuntimeError(f"Owned {self.operation} worker timed out") from error
        finally:
            self.stop()
            if self.child.poll() is not None:
                self.workspace.active_workers.discard(self.child)
        for reader in self.readers:
            reader.join(3)
            require(not reader.is_alive(), f"Output collector for {self.operation} did not end")
        require(self.stderr_size <= OUTPUT_LIMIT and len(self.output) <= OUTPUT_LIMIT,
                "Native worker exceeded the test's bounded reply limit")
        result = json.loads(self.output) if self.output.strip() else None
        return {"result": result, "elapsed_ms": elapsed_ms, "exit": self.child.returncode,
                "stderr": self.diagnostic[-8:], "progress": self.progress, **process_stats}


def invoke(workspace, exe, operation, request, success=True):
    worker = Worker(workspace, exe, operation, request)
    run = worker.finish()
    if success:
        require(run["exit"] == 0 and isinstance(run["result"], dict),
                f"{operation} failed: {run['stderr']}")
    else:
        require(run["exit"] != 0, f"{operation} accepted invalid or stale input")
    return run


def generate_fixture(workspace, size):
    source = workspace.source
    for name in ("inbox", "archive", "empty-directory"):
        workspace.mkdir(source / name)
    folder_a = source / "inbox"
    folder_b = source / "archive"
    for folder in (folder_a, folder_b):
        workspace.write(folder / "same-survey.PDF", folder.name.encode("ascii") * 7)
    workspace.write(folder_a / "Résumé-Ω.PDF", b"x" * 91)
    original = folder_a / "hardlink-original.bin"
    workspace.write(original, b"a" * 15)
    workspace.hardlink(original, folder_b / "hardlink-alias.bin")
    workspace.write(folder_a / "replace-me.old", b"old")
    workspace.write(folder_a / "delete-me.old", b"deleted")
    workspace.write(folder_a / "resize-me.bin", b"one")
    workspace.write(workspace.outside / "outside-only-sentinel.pdf", b"outside authorized scope")
    junction = workspace.junction(workspace.outside, source / "outside-junction")
    long = folder_b
    for depth in range(3):
        long /= f"long-path-{depth}-" + "a" * 59
        workspace.mkdir(long)
    long_file = long / "long-path-report.txt"
    workspace.write(long_file, b"long file")
    require(len(str(long_file)) > 260, "Long path fixture did not cross the legacy path bound")
    for group in range(24):
        directory = source / f"group-{group:02}"
        workspace.mkdir(directory)
        for subgroup in range(2):
            workspace.mkdir(directory / f"range-{subgroup:02}")
    extensions = ("pdf", "txt", "mp4", "rs", "zip", "json", "md")
    for index in range(size):
        directory = source / f"group-{index % 24:02}" / f"range-{(index // 24) % 2:02}"
        extension = extensions[index % len(extensions)]
        family = ("rare-report-" if index % 151 == 0 else
                  "report-" if index % 5 == 0 else "sample-")
        name = f"{family}{index:05}.{extension}"
        workspace.write(directory / name, bytes([index % 251]) * (19 + index % 619))
    return junction


def metadata_baseline(root, *, name="", exact=False, extension=None, kind=None, path=None,
                      min_bytes=None, max_bytes=None, created_after_ms=None, created_before_ms=None,
                      modified_after_ms=None, modified_before_ms=None):
    """Direct Windows filesystem enumeration via CPython's native scandir."""
    expected = {}
    for item, st in nodes(root, exact_identity=False):
        if st.st_file_attributes & REPARSE:
            continue
        file_type = "directory" if stat.S_ISDIR(st.st_mode) else "file"
        ext = item.suffix[1:].casefold() if file_type == "file" else ""
        name_matches = (name.casefold() == item.name.casefold() if exact
                        else name.casefold() in item.name.casefold())
        if not name_matches or (extension is not None and ext != extension.casefold()):
            continue
        if ((kind is not None and file_type != kind)
                or (path is not None and path.casefold() not in str(item.parent).casefold())):
            continue
        if min_bytes is not None and (file_type != "file" or st.st_size < min_bytes):
            continue
        if max_bytes is not None and (file_type != "file" or st.st_size > max_bytes):
            continue
        created = st.st_birthtime_ns // 1_000_000
        modified = st.st_mtime_ns // 1_000_000
        if ((created_after_ms is not None and created < created_after_ms)
                or (created_before_ms is not None and created > created_before_ms)
                or (modified_after_ms is not None and modified < modified_after_ms)
                or (modified_before_ms is not None and modified > modified_before_ms)):
            continue
        expected[item.relative_to(root).as_posix()] = (
            file_type, ext, st.st_size if file_type == "file" else None,
        )
    return expected


def normalize_path(value, source):
    path = Path(value.removeprefix("\\\\?\\"))
    return path.relative_to(source).as_posix()


def validate_rows(page, source, expected, scope, limit):
    require(page["scope"] == scope["id"] and page["generation"] == scope["generation"]
            and page["freshness"] == "cached" and page["total"] == len(expected),
            "Page scope, generation, cache status or match count differs from the oracle")
    require(len(page["rows"]) <= limit, "Search exceeded requested page limit")
    seen = set()
    for row in page["rows"]:
        key = normalize_path(row["path"], source)
        require(key in expected and key not in seen, f"Unexpected or duplicate result: {key}")
        kind, extension, size = expected[key]
        require(row["name"] == Path(key).name and row["kind"] == kind
                and (row["extension"] or "").casefold() == extension
                and row.get("size_bytes") == size,
                f"Result metadata differs from the oracle: {key}")
        seen.add(key)
    return seen


def page(workspace, exe, scope, filters, offset=0, limit=30, **fields):
    return invoke(workspace, exe, "search", {
        "scope": scope["id"], "generation": scope["generation"],
        **filters, "limit": limit, "offset": offset, **fields,
    })


def current_scope(workspace, exe, identifier):
    scopes = invoke(workspace, exe, "scopes", {})
    require(scopes["result"]["cache"] == "snapshot", "Persisted data claimed live freshness")
    rows = [scope for scope in scopes["result"]["scopes"] if scope["id"] == identifier]
    require(len(rows) == 1, "The selected snapshot could not be recovered")
    return rows[0], scopes


def check_storage(workspace, exe, scope, expected):
    run = invoke(workspace, exe, "storage", {"scope": scope["id"]})
    data = run["result"]
    all_files = {name: size for name, (kind, _, size) in expected.items() if kind == "file"}
    logical = sum(all_files.values())
    require(data["scope"] == scope["id"] and data["generation"] == scope["generation"]
            and data["indexed_logical_bytes"] == logical
            and data["indexed_allocated_bytes"] is None,
            "Storage summary does not match independently calculated logical size")
    want = sorted(all_files.values(), reverse=True)[:20]
    require([entry["size_bytes"] for entry in data["largest_files"]] == want,
            "Largest-files ordering differs from the oracle")
    for entry in data["largest_directories"]:
        directory = normalize_path(entry["path"], workspace.source)
        prefix = "" if directory == "." else directory + "/"
        sizes = [size for name, size in all_files.items() if name.startswith(prefix)]
        require((entry["logical_bytes"], entry["files"]) == (sum(sizes), len(sizes)),
                f"Directory rollup differs from the oracle: {directory}")
    for entry in data["types"]:
        files = [size for kind, ext, size in expected.values()
                 if kind == "file" and ext == entry["extension"].casefold()]
        require((entry["files"], entry["logical_bytes"]) == (len(files), sum(files)),
                f"Type rollup differs from the oracle: {entry['extension']}")
    free, total = data.get("volume_free_bytes"), data.get("volume_total_bytes")
    require(free is None or total is None or 0 <= free <= total, "Invalid free-space values")
    return run


def percentile(values):
    ordered = sorted(values)
    require(len(ordered) >= 1, "No metric samples")
    return {"samples": len(ordered), "p50": round(statistics.median(ordered), 3),
            "p95": round(ordered[math.ceil(0.95 * len(ordered)) - 1], 3)}


def measure_search(workspace, exe, scope, filters, count):
    indexed_ms, engine_ms, baseline_ms = [], [], []
    expected = metadata_baseline(workspace.source, **filters)
    warm = page(workspace, exe, scope, filters)
    validate_rows(warm["result"], workspace.source, expected, scope, 30)
    def sample_baseline():
        began = time.perf_counter()
        oracle = metadata_baseline(workspace.source, **filters)
        first = sorted(oracle, key=lambda name: (Path(name).name.casefold(), name.casefold()))[:30]
        baseline_ms.append((time.perf_counter() - began) * 1000)
        require(oracle == expected and len(first) <= 30, "The native baseline fixture changed")
    def sample_indexed():
        run = page(workspace, exe, scope, filters)
        validate_rows(run["result"], workspace.source, expected, scope, 30)
        indexed_ms.append(run["elapsed_ms"])
        engine_ms.append(run["result"]["elapsed_ms"])
    for index in range(count):
        pair = (sample_baseline, sample_indexed) if index % 2 else (sample_indexed, sample_baseline)
        for sample in pair:
            sample()
    return {"matches": len(expected), "process_plus_page_ms": percentile(indexed_ms),
            "engine_page_ms": percentile(engine_ms),
            "direct_enumeration_and_first_page_ms": percentile(baseline_ms)}


def assert_fresh(workspace, exe, scope, row, matches_snapshot=True):
    run = invoke(workspace, exe, "inspect", {
        "scope": scope["id"], "generation": scope["generation"], "id": row["id"],
    })
    result = run["result"]
    expect = entry_stat(Path(row["path"].removeprefix("\\\\?\\")))
    require(result["freshness"] == "fresh" and result["matches_snapshot"] is matches_snapshot
            and result["entry"]["size_bytes"] == expect.st_size,
            "Fresh verification did not match the independent metadata readback")
    return result


def preserved_scan(workspace, exe, scope, terminate=False):
    worker = Worker(workspace, exe, "scan", {"root": str(workspace.source)})
    event = worker.await_progress()
    require(worker.child.poll() is None, "Refresh completed before the stop boundary")
    if terminate:
        worker.child.kill()
    else:
        worker.stop()
    outcome = worker.finish()
    require(outcome["exit"] != 0, "Stopped refresh published a success result")
    snapshot, _ = current_scope(workspace, exe, scope["id"])
    require(snapshot == scope, "Stopped refresh modified the previous snapshot")
    return {"enumerating_progress": event, "published": False,
            "scope_preserved": True, "worker_elapsed_ms": round(outcome["elapsed_ms"], 3)}


def verify_offline_cache(workspace, exe, scope, row):
    original = workspace.source
    shadow = workspace.root / "source-offline"
    workspace.owned(original)
    workspace.owned(shadow)
    original_id = workspace.directories[original]
    require(identity(original, True) == original_id and not shadow.exists(),
            "Snapshot recovery test paths changed")
    os.rename(long_path(original), long_path(shadow))
    try:
        require(identity(shadow, True) == original_id, "Fixture scope moved unexpectedly")
        expected = {normalize_path(row["path"], original): ("file", "pdf", 91)}
        cached = page(workspace, exe, scope, {"name": row["name"], "exact": True})
        validate_rows(cached["result"], original, expected, scope, 30)
        invoke(workspace, exe, "inspect", {
            "scope": scope["id"], "generation": scope["generation"], "id": row["id"],
        }, success=False)
    finally:
        require(identity(shadow, True) == original_id and not original.exists(),
                "Cannot restore the isolated scope safely")
        os.rename(long_path(shadow), long_path(original))
    return {"cached_search_with_scope_unavailable": True, "fresh_verification_refused": True}


def verify_private_store_refusal(workspace, exe):
    """Use a harmless owned file to reject a pre-existing SQLite sidecar alias."""
    check_parents(workspace.db.parent)
    require(not workspace.active_workers, "A worker still owns the file index store")
    parent = workspace.db.parent
    workspace.directories[parent] = identity(parent, True)
    source = workspace.outside / "sqlite-alias-control.bin"
    sidecar = Path(str(workspace.db) + "-journal")
    require(not sidecar.exists(), "A real journal remains in the isolated test profile")
    workspace.write(source, b"fixture-owned alias control")
    workspace.hardlink(source, sidecar)
    witness = source_witness(workspace.outside)
    try:
        invoke(workspace, exe, "scopes", {}, success=False)
        require(source_witness(workspace.outside) == witness,
                "The index touched the aliased fixture-owned marker")
    finally:
        workspace.delete(sidecar)
    reparse = workspace.junction(workspace.outside, sidecar)
    if reparse:
        actual = entry_stat(sidecar)
        junction_target = source_witness(workspace.outside)
        try:
            invoke(workspace, exe, "scopes", {}, success=False)
            require(source_witness(workspace.outside) == junction_target,
                    "The index touched the junction target")
        finally:
            workspace.owned(sidecar)
            current = entry_stat(sidecar)
            require(current.st_file_attributes & REPARSE
                    and (current.st_dev, current.st_ino) == (actual.st_dev, actual.st_ino)
                    == workspace.links[sidecar], "The fixture sidecar junction was replaced")
            os.rmdir(long_path(sidecar))
            del workspace.links[sidecar]
    return {"preexisting_hardlink_refused": True, "marker_preserved": True,
            "preexisting_junction_refused": reparse}



def synthetic_index(workspace, exe, samples, count):
    """Populate only this run's private v1 SQLite fixture without creating source files."""
    require(not workspace.active_workers, "A worker still owns the synthetic index")
    workspace.verify_root()
    workspace.db.parent.relative_to(workspace.profile)
    check_parents(workspace.db.parent)
    require(entry_stat(workspace.db).st_nlink == 1, "The synthetic index has an alias")
    identity(workspace.db, False)
    require(shutil.disk_usage(workspace.base).free >= 1024 * count,
            "Insufficient disk space for the optional metadata-scale fixture")
    extensions = ("pdf", "txt", "json", "zip")
    root = workspace.source / f"synthetic-scale-{count}"
    batch = 5000
    start = time.perf_counter()
    with closing(sqlite3.connect(workspace.db)) as db:
        require(db.execute("PRAGMA application_id").fetchone()[0] == 0x52434649
                and db.execute("PRAGMA user_version").fetchone()[0] == 1
                and db.execute("SELECT COUNT(*) FROM scope").fetchone()[0] == 0,
                "The isolated SQLite fixture is not the expected empty v1 index")
        db.execute("PRAGMA foreign_keys=ON")
        with db:
            scope_id = db.execute(
                "INSERT INTO scope(root,generation,files,dirs,skipped,coverage,scanned_ms,"
                "elapsed_ms,logical) VALUES (?,1,?,61,0,'complete',?,0,?)",
                (str(root), count, int(time.time() * 1000), count * 512),
            ).lastrowid
            parent_ids = [
                db.execute(
                    "INSERT INTO directory(scope,relative,path_key) VALUES (?,?,?)",
                    (scope_id, f"shard-{index:02}", str(root / f"shard-{index:02}").upper()),
                ).lastrowid for index in range(61)
            ]
            sql = ("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,"
                   "created,modified,attributes) VALUES(?,?,?,?,?,0,512,1700000000000,1700000000000,32)")
            for first in range(0, count, batch):
                data = []
                for index in range(first, min(first + batch, count)):
                    ext = extensions[index % len(extensions)]
                    family = "rare-record" if index % 503 == 0 else "record"
                    name = f"{family}-{index:07}.{ext}"
                    data.append((scope_id, parent_ids[index % 61], name, name.upper(), ext.upper()))
                db.executemany(sql, data)
        db.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchall()
    seeded_ms = (time.perf_counter() - start) * 1000
    scope, readback = current_scope(workspace, exe, scope_id)
    require(scope["files"] == count and not root.exists(),
            "Synthetic benchmark unexpectedly created a real source directory")
    result = {
        "entries": count, "kind": "synthetic serialized metadata, no filesystem enumeration",
        "seed_ms": round(seeded_ms, 3), "index_bytes_at_load": readback["result"]["index_bytes"],
        "database_allocated_bytes": allocation_bytes(workspace.db),
        "cases": {},
    }
    # Keep expected counts independent of SQL, and separate startup and native page latency.
    for title, filters, matches in (
        ("none", {"name": "definitely-not-present"}, 0),
        ("exact", {"name": "rare-record-0000000.pdf", "exact": True}, 1),
        ("rare_substring", {"name": "rare-record"}, (count - 1) // 503 + 1),
        ("common_substring", {"name": "record"}, count),
        ("combined", {"extension": "pdf", "path": "shard-00"}, (count - 1) // 244 + 1),
        ("combined_broad", {"extension": "pdf", "path": str(root)}, (count - 1) // 4 + 1),
    ):
        engine_ms, cli_ms = [], []
        for sample in range(samples + 1):
            run = page(workspace, exe, scope, filters)
            data = run["result"]
            require(data["scope"] == scope_id and data["freshness"] == "cached"
                    and data["total"] == matches and len(data["rows"]) == min(30, matches),
                    f"Unexpected {title} synthetic result cardinality")
            for row in data["rows"]:
                path = Path(row["path"])
                require(path.is_relative_to(root) and path.name == row["name"],
                        "Synthetic path reconstruction escaped the selected scope")
            if sample:
                engine_ms.append(data["elapsed_ms"])
                cli_ms.append(run["elapsed_ms"])
        result["cases"][title] = {"matches": matches, "engine_page_ms": percentile(engine_ms),
                                  "process_plus_page_ms": percentile(cli_ms)}
    require(invoke(workspace, exe, "remove", {"scope": scope_id})["result"]["removed"],
            "Synthetic scope cleanup failed")
    return result



def qualify(workspace, exe, size, samples, scales):
    source = workspace.source
    checks = workspace.report["checks"]
    sensitive = workspace.outside / ".ssh"
    workspace.mkdir(sensitive)
    workspace.write(sensitive / "synthetic-credentials.txt", b"fixture-owned permission control")
    outside_initial = source_witness(workspace.outside)
    invoke(workspace, exe, "scan", {"root": str(sensitive)}, success=False)
    require(source_witness(workspace.outside) == outside_initial,
            "Default exclusion modified the owned control fixture")
    require(not invoke(workspace, exe, "scopes", {})["result"]["scopes"],
            "A refused explicit sensitive scope was published")
    checks["sensitive_scope_exclusion"] = {"explicit_refusal": True, "control_unchanged": True}
    before = source_witness(source)
    outside_before = source_witness(workspace.outside)
    oracle = metadata_baseline(source)
    cold = invoke(workspace, exe, "scan", {"root": str(source)})
    scope = cold["result"]
    require(Path(scope["root"].removeprefix("\\\\?\\")) == source
            and scope["files"] == sum(kind == "file" for kind, _, _ in oracle.values())
            and scope["dirs"] in (sum(kind == "directory" for kind, _, _ in oracle.values()),
                                  1 + sum(kind == "directory" for kind, _, _ in oracle.values()))
            and scope["logical_bytes"] == sum(length or 0 for _, _, length in oracle.values()),
            "Scan counts or bytes differ from the independently witnessed source")
    junction = source / "outside-junction" in workspace.links
    require(scope["coverage"] == ("partial" if junction else "complete")
            and scope["skipped"] == int(junction),
            "Fixture coverage disagrees with skipped-entry evidence")
    checks["initial_index"] = {
        "files_generated": size,
        "files": scope["files"], "directories": scope["dirs"], "skipped": scope["skipped"],
        "cli_elapsed_ms": round(cold["elapsed_ms"], 3), "engine_elapsed_ms": scope["elapsed_ms"],
        "entries_per_second": round((scope["files"] + scope["dirs"])
                                    / (cold["elapsed_ms"] / 1000), 2),
        "peak_working_set_bytes": cold["peak_working_set_bytes"], "cpu_ms": cold["cpu_ms"],
        "logical_bytes": scope["logical_bytes"],
        "progress_observed": any(item.get("phase") == "enumerating" for item in cold["progress"]),
    }
    if junction:
        alias = source / "outside-junction"
        outside = page(workspace, exe, scope, {"name": "outside-only-sentinel"})["result"]
        require(outside["total"] == 0, "The scanner entered a linked external location")
        invoke(workspace, exe, "scan", {"root": str(alias)}, success=False)
        workspace.owned(alias)
        current = entry_stat(alias)
        require(current.st_file_attributes & REPARSE
                and (current.st_dev, current.st_ino) == workspace.links[alias],
                "Owned fixture junction identity changed before removal")
        os.rmdir(long_path(alias))
        del workspace.links[alias]
        del before["outside-junction"]
        refreshed = invoke(workspace, exe, "scan", {"root": str(source)})["result"]
        require(refreshed["generation"] > scope["generation"]
                and refreshed["coverage"] == "complete" and refreshed["skipped"] == 0,
                "Clearing the fixture link did not restore complete coverage")
        scope = refreshed
    warm_times = []
    first, reopened = current_scope(workspace, exe, scope["id"])
    require(first == scope, "Snapshot restart altered metadata")
    for _ in range(samples):
        _, run = current_scope(workspace, exe, scope["id"])
        warm_times.append(run["elapsed_ms"])
    checks["snapshot_restart"] = {
        "initial_reopen_cli_ms": round(reopened["elapsed_ms"], 3),
        "warm_reopen_cli_ms": percentile(warm_times),
        "index_reported_bytes": reopened["result"]["index_bytes"],
        "database_logical_bytes": workspace.db.stat().st_size,
        "database_allocated_bytes": allocation_bytes(workspace.db),
    }

    unicode_filter = {"name": "RÉSUMÉ-ω.pdf", "exact": True}
    unicode_page = page(workspace, exe, scope, unicode_filter)["result"]
    validate_rows(unicode_page, source, metadata_baseline(source, **unicode_filter), scope, 30)
    require(len(unicode_page["rows"]) == 1, "Unicode exact test did not exercise a match")
    unicode_row = unicode_page["rows"][0]
    assert_fresh(workspace, exe, scope, unicode_row)
    checks["offline_cache"] = verify_offline_cache(workspace, exe, scope, unicode_row)
    date_window = entry_stat(source / "inbox" / "Résumé-Ω.PDF").st_birthtime_ns // 1_000_000
    for filters in (
        {"name": "same-survey.pdf", "exact": True},
        {"name": "empty-directory", "kind": "directory", "exact": True},
        {"name": "long-path-report", "kind": "file"},
        {"created_after_ms": date_window - 10_000, "created_before_ms": date_window + 10_000,
         **unicode_filter},
        {"modified_after_ms": date_window - 10_000, "modified_before_ms": date_window + 10_000,
         **unicode_filter},
        {"extension": "pdf", "path": "inbox", "min_bytes": 60, "max_bytes": 120},
    ):
        result = page(workspace, exe, scope, filters)["result"]
        validate_rows(result, source, metadata_baseline(source, **filters), scope, 30)
    hardlinks = page(workspace, exe, scope, {"name": "hardlink-"})["result"]["rows"]
    require(len(hardlinks) == 2, "Both hard-link paths were not represented")
    hardlink_ids = [(row.get("volume_id"), row.get("file_id")) for row in hardlinks]
    require(None not in hardlink_ids[0] and hardlink_ids[0] == hardlink_ids[1],
            "Hard-link aliases did not retain a shared object identity")
    checks["metadata_findings"] = {
        "unicode": True, "duplicate_names": True, "empty_directory": True, "long_path": True,
        "outside_not_enumerated": junction, "hardlink_identity": True, "date_filters": True,
        "combined_filters": True,
    }

    throughput = {}
    for case_name, filters in (
        ("none", {"name": "definitely-not-indexed"}),
        ("few", {"name": "rare-report-"}),
        ("many", {"kind": "file"}),
        ("combined", {"extension": "pdf", "path": "group-0", "min_bytes": 83}),
    ):
        throughput[case_name] = measure_search(workspace, exe, scope, filters, samples)
    checks["search_timings_ms"] = throughput

    traversal = {"kind": "file"}
    expected = metadata_baseline(source, **traversal)
    paged = set()
    sizes = []
    began = time.perf_counter()
    for offset in range(0, len(expected), 200):
        result = page(workspace, exe, scope, traversal, offset=offset, limit=200,
                      sort="size", descending=True)["result"]
        found = validate_rows(result, source, expected, scope, 200)
        require(not found & paged, "Page boundaries repeated a path")
        paged.update(found)
        sizes.extend(row["size_bytes"] for row in result["rows"])
    require(paged == expected.keys() and sizes == sorted(sizes, reverse=True),
            "Complete paging or size sort differs from the oracle")
    checks["full_paged_size_sort"] = {"rows": len(paged), "ms": (time.perf_counter() - began) * 1000}
    storage = check_storage(workspace, exe, scope, oracle)
    checks["storage"] = {
        "cli_elapsed_ms": round(storage["elapsed_ms"], 3),
        "largest_directories_verified": len(storage["result"]["largest_directories"]),
        "type_totals_verified": len(storage["result"]["types"]),
        "logical_bytes": storage["result"]["indexed_logical_bytes"],
        "allocated_bytes": storage["result"]["indexed_allocated_bytes"],
        "free_bytes": storage["result"]["volume_free_bytes"],
    }
    require(source_witness(source) == before and source_witness(workspace.outside) == outside_before,
            "Source or outside sentinel changed during initial indexing and search")
    checks["initial_source_readback"] = True
    workspace.persist()

    checks["cancelled_refresh"] = preserved_scan(workspace, exe, scope)
    checks["interrupted_refresh"] = preserved_scan(workspace, exe, scope, terminate=True)
    require(source_witness(source) == before, "Interrupted tests changed fixture inputs")

    replaced = page(workspace, exe, scope, {"name": "replace-me.old", "exact": True})["result"]["rows"][0]
    resized = page(workspace, exe, scope, {"name": "resize-me.bin", "exact": True})["result"]["rows"][0]
    workspace.move(source / "inbox" / "replace-me.old", source / "archive" / "moved-renamed.old")
    workspace.write(source / "inbox" / "replace-me.old", b"fixture-owned different identity")
    workspace.delete(source / "inbox" / "delete-me.old")
    workspace.overwrite(source / "inbox" / "resize-me.bin", b"updated fixture contents" * 7)
    witness_after_mutation = source_witness(source)
    invoke(workspace, exe, "inspect", {
        "scope": scope["id"], "generation": scope["generation"], "id": replaced["id"],
    }, success=False)
    assert_fresh(workspace, exe, scope, resized, matches_snapshot=False)
    workspace.persist()

    # Start the read process first and release its request only after the writer
    # confirms it has begun the replacement transaction.
    reader = Worker(workspace, exe, "search", None)
    refresh = Worker(workspace, exe, "scan", {"root": str(source)})
    progress = refresh.await_progress()
    reader.send({"scope": scope["id"], "name": "moved-renamed.old", "exact": True})
    concurrent = reader.finish()
    writing_on_readback = refresh.child.poll() is None
    require(concurrent["exit"] == 0 and isinstance(concurrent["result"], dict),
            f"Independent search failed during refresh: {concurrent['stderr']}")
    race = concurrent["result"]
    refreshed = refresh.finish()
    require(refreshed["exit"] == 0 and isinstance(refreshed["result"], dict),
            f"Explicit refresh failed: {refreshed['stderr']}")
    next_scope = refreshed["result"]
    require(next_scope["id"] == scope["id"] and next_scope["generation"] > scope["generation"],
            "Refresh did not commit a new generation of the same identity")
    require((race["generation"], race["total"]) in
            ((scope["generation"], 0), (next_scope["generation"], 1)),
            "Search during refresh produced a mixed generation")
    # Queries bound to older generations must refuse after the commit.
    invoke(workspace, exe, "search", {
        "scope": scope["id"], "generation": scope["generation"], "name": "moved",
    }, success=False)
    next_oracle = metadata_baseline(source)
    for name in ("delete-me.old", "moved-renamed.old", "replace-me.old", "resize-me.bin"):
        filters = {"name": name, "exact": True}
        validate_rows(page(workspace, exe, next_scope, filters)["result"], source,
                      metadata_baseline(source, **filters), next_scope, 30)
    latest = check_storage(workspace, exe, next_scope, next_oracle)["result"]
    require(latest.get("previous_logical_bytes") == storage["result"]["indexed_logical_bytes"]
            and latest.get("growth_bytes") ==
            latest["indexed_logical_bytes"] - storage["result"]["indexed_logical_bytes"],
            "Snapshot growth differs from the independent old and new totals")
    checks["explicit_refresh"] = {
        "cli_elapsed_ms": round(refreshed["elapsed_ms"], 3),
        "native_elapsed_ms": next_scope["elapsed_ms"], "generation": next_scope["generation"],
        "old_snapshot_visible_during_scan": race["generation"] == scope["generation"],
        "scan_process_live_at_readback": writing_on_readback,
        "first_progress": progress,
        "observed_rename_and_move": True, "observed_delete": True,
        "observed_replacement": True, "observed_resize": True,
        "growth_bytes": latest["growth_bytes"],
    }
    removal = invoke(workspace, exe, "remove", {"scope": scope["id"]})["result"]
    after = invoke(workspace, exe, "scopes", {})["result"]
    require(removal["removed"] is True and not after["scopes"],
            "Scope removal did not clear the index entry")
    require(source_witness(source) == witness_after_mutation
            and source_witness(workspace.outside) == outside_before,
            "Source or outside sentinel changed after deliberate fixture mutations")
    checks["final_source_readback"] = True
    checks["scope_removal_kept_source"] = True
    checks["private_store_alias"] = verify_private_store_refusal(workspace, exe)
    if scales:
        checks["synthetic_metadata_search"] = []
        for count in scales:
            checks["synthetic_metadata_search"].append(synthetic_index(workspace, exe, samples, count))
            workspace.persist()
    require(identity(workspace.db, False)[1] > 0 and entry_stat(workspace.db).st_nlink == 1,
            "Unexpected owned database identity")
    workspace.db.write_bytes(b"fixture-owned intentionally invalid sqlite page")
    corrupt = invoke(workspace, exe, "scopes", {}, success=False)
    require(source_witness(source) == witness_after_mutation,
            "Corrupt cache processing changed indexed source")
    checks["corrupt_cache"] = {"failed_closed": True, "exit": corrupt["exit"],
                               "automatic_recovery_verified": False}
    return checks


def owned_worker_shutdown(workspace):
    for worker in list(workspace.active_workers):
        if worker.poll() is None:
            worker.stdin.close()
            try:
                worker.wait(timeout=5)
            except subprocess.TimeoutExpired:
                worker.kill()
                worker.wait(timeout=5)
        workspace.active_workers.discard(worker)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path, nargs="?")
    parser.add_argument("--files", type=int, default=1600,
                        help="Number of ordinary generated files beyond edge-case fixtures")
    parser.add_argument("--samples", type=int, default=21, help="Timed pairs per search case")
    parser.add_argument("--scale", type=int, choices=(100_000, 1_000_000, 3_600_000), action="append",
                        default=[], help="Additionally benchmark this many synthetic SQLite rows")
    parser.add_argument("--fixture-only", action="store_true", help="Check generator and cleanup only")
    args = parser.parse_args()
    require(os.name == "nt", "The qualification requires Windows")
    require(300 <= args.files <= 20000, "Use a bounded fixture of 300 to 20,000 files")
    require(21 <= args.samples <= 100, "Use 21 to 100 timing samples")
    exe = None
    if not args.fixture_only:
        require(args.exe is not None, "Supply the candidate ReflexCore executable")
        exe = args.exe.resolve(strict=True)
        require(exe.name.casefold() == "reflexcore.exe", "Unexpected executable")
    workspace = Workspace()
    workspace.report["harness_sha256"] = sha256(Path(__file__).resolve())
    print(f"Owned test root: {workspace.root}", flush=True)
    print(f"Qualification receipt: {workspace.report_path}", flush=True)
    if exe:
        workspace.report["binary_sha256"] = sha256(exe)
    workspace.report["method"] = {
        "cache_state": "First build of a fresh index. Warm repeated queries use the same OS cache.",
        "baseline": "Repeated CPython native Windows directory enumeration and first-page sorting.",
        "indexed": "One fresh CLI process per search. Engine and end-to-end CLI times are separate.",
        "data": "Synthetic fixture paths and generated payloads only.",
    }
    try:
        generate_fixture(workspace, args.files)
        if args.fixture_only:
            rows = source_witness(workspace.source)
            require(any("long-path-report" in name for name in rows), "Missing long path fixture")
            require(metadata_baseline(workspace.source, name="RÉSUMÉ-ω.pdf", exact=True),
                    "Missing Unicode match")
            require(len(rows) >= args.files, "Fixture file count too small")
            workspace.report["checks"]["fixture_generator"] = {"passed": True, "nodes": len(rows)}
        else:
            qualify(workspace, exe, args.files, args.samples, args.scale)
        workspace.report["status"] = "passed"
    except BaseException as error:
        workspace.report["status"] = "failed"
        workspace.report["failure"] = {"type": type(error).__name__, "message": str(error)}
        raise
    finally:
        workspace.persist()
        try:
            owned_worker_shutdown(workspace)
            workspace.cleanup()
        except BaseException as cleanup_error:
            workspace.report["cleanup"] = {
                "removed": False, "reason": str(cleanup_error), "retained": str(workspace.root),
            }
            raise
        finally:
            workspace.persist()
    print(json.dumps(workspace.report["checks"], indent=2, ensure_ascii=True), flush=True)


if __name__ == "__main__":
    main()
