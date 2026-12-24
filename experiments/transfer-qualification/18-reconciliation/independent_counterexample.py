"""Independent generated-fixture evidence, not the recovery implementation.

Shows actual SQLite reader visibility across a writer process crash, plus two
external-file history pairs that equal-byte/absent-file recovery cannot tell apart.
All child processes are instances of this file; all data is created under temp roots.
"""

from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import selectors
import sqlite3
import subprocess
import sys
import tempfile

PAYLOAD = hashlib.sha256(b"owned-job-v1\0CASE\0a").digest()
EXPECTED = hashlib.sha256(PAYLOAD).hexdigest()
SELF = str(Path(__file__).resolve())


def open_db(root):
    conn = sqlite3.connect(root / "state.sqlite", timeout=3, isolation_level=None)
    conn.execute("PRAGMA synchronous=FULL")
    return conn


def initialize(root, split):
    root.mkdir(mode=0o700)
    with closing(open_db(root)) as conn:
        conn.execute("PRAGMA journal_mode=WAL")
        if split:
            conn.execute("CREATE TABLE reserve(id TEXT PRIMARY KEY, state TEXT, expected TEXT)")
        else:
            conn.execute("CREATE TABLE effect(id TEXT PRIMARY KEY, payload BLOB NOT NULL)")
            conn.execute("CREATE TABLE receipt(id TEXT PRIMARY KEY, expected TEXT NOT NULL)")


def publish(root):
    # Open exclusive final destination, write exact bytes, and synchronize. A
    # fully completed publication is enough for the counterexample; this is
    # not testing crash atomicity of the file write itself.
    with (root / "output.bin").open("xb") as output:
        output.write(PAYLOAD)
        output.flush()
        os.fsync(output.fileno())
    fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def atomic_worker(root, phase):
    conn = open_db(root)
    conn.execute("BEGIN IMMEDIATE")
    conn.execute("INSERT INTO effect VALUES (?,?)", ("a", PAYLOAD))
    if phase != "after-effect":
        conn.execute("INSERT INTO receipt VALUES (?,?)", ("a", EXPECTED))
    if phase == "after-commit":
        conn.execute("COMMIT")
    if phase != "after-commit":
        print("staged", flush=True)
        if sys.stdin.readline().rstrip("\n") != "crash":
            raise RuntimeError("crash barrier failed")
    os._exit(73)


def split_worker(root, phase):
    conn = open_db(root)
    conn.execute("BEGIN IMMEDIATE")
    conn.execute("INSERT INTO reserve VALUES (?,?,?)", ("a", "Reserved", EXPECTED))
    conn.execute("COMMIT")
    if phase == "after-publication":
        publish(root)
    os._exit(73)


def observe(root, split):
    uri = (root / "state.sqlite").as_uri() + "?mode=ro"
    conn = sqlite3.connect(uri, uri=True, timeout=3, isolation_level=None)
    try:
        conn.execute("BEGIN")
        if split:
            rows = conn.execute("SELECT id,state,expected FROM reserve ORDER BY id").fetchall()
            output = root / "output.bin"
            return {"reservation": rows, "observed_sha256": (
                hashlib.sha256(output.read_bytes()).hexdigest() if output.exists() else None
            )}
        effects = conn.execute("SELECT id,payload FROM effect ORDER BY id").fetchall()
        receipts = conn.execute("SELECT id,expected FROM receipt ORDER BY id").fetchall()
        return {
            "effect": [(op, hashlib.sha256(data).hexdigest()) for op, data in effects],
            "receipt": receipts,
        }
    finally:
        conn.close()


def child(command, root, *args, exit_code=0):
    p = subprocess.run([sys.executable, SELF, command, str(root), *args],
                       capture_output=True, timeout=10, text=True)
    assert p.returncode == exit_code, (command, p.returncode, p.stderr)
    return json.loads(p.stdout) if p.stdout.strip() else None


def staged_crash(root, phase):
    with subprocess.Popen([sys.executable, SELF, "atomic", str(root), phase],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, text=True) as worker:
        try:
            with selectors.DefaultSelector() as selector:
                selector.register(worker.stdout, selectors.EVENT_READ)
                assert selector.select(10), "worker did not reach staged barrier"
            assert worker.stdout.readline().strip() == "staged"
            live_snapshot = child("observe-atomic", root)
            worker.communicate("crash\n", timeout=10)
            assert worker.returncode == 73
        finally:
            if worker.poll() is None:
                worker.kill()
                worker.wait(timeout=10)
    return live_snapshot


def main():
    if len(sys.argv) > 1:
        command, root, *args = sys.argv[1:]
        root = Path(root)
        if command == "atomic":
            atomic_worker(root, *args)
        elif command == "split":
            split_worker(root, *args)
        elif command == "observe-atomic":
            print(json.dumps(observe(root, False)))
        elif command == "observe-split":
            print(json.dumps(observe(root, True)))
        elif command == "independent-publish":
            publish(root)
        elif command == "independent-remove":
            (root / "output.bin").unlink()
        else:
            raise ValueError(command)
        return

    with tempfile.TemporaryDirectory(prefix="transaction-visibility-") as temporary:
        base = Path(temporary)
        result = {"scope": "generated fixture only", "atomic": {}, "split_counterexample": {}}
        empty = {"effect": [], "receipt": []}
        complete = {"effect": [["a", EXPECTED]], "receipt": [["a", EXPECTED]]}
        for phase in ("after-effect", "after-receipt", "after-commit"):
            root = base / phase
            initialize(root, False)
            if phase == "after-commit":
                child("atomic", root, phase, exit_code=73)
                during = None  # no uncommitted phase observation needed here
            else:
                during = staged_crash(root, phase)
                assert during == empty
            restarted = child("observe-atomic", root)
            assert restarted == (complete if phase == "after-commit" else empty)
            result["atomic"][phase] = {"crash_exit": 73, "fresh_while_staged": during,
                                        "fresh_after_crash": restarted}

        histories = {}
        for case, phase, external_action, worker_published in (
            ("owned-publication", "after-publication", None, True),
            ("foreign-matching-bytes", "after-reserve", "independent-publish", False),
            ("no-publication", "after-reserve", None, False),
            ("published-then-removed", "after-publication", "independent-remove", True),
        ):
            root = base / case
            initialize(root, True)
            child("split", root, phase, exit_code=73)
            if external_action:
                child(external_action, root)
            seen = child("observe-split", root)
            histories[case] = {"worker_effect_happened": worker_published,
                               "crash_exit": 73, "naive_observation": seen}

        # Independent writer history differs even though the naive observer's
        # journal and output-byte projection are exactly equal.
        for left, right in (("owned-publication", "foreign-matching-bytes"),
                            ("no-publication", "published-then-removed")):
            assert histories[left]["naive_observation"] == histories[right]["naive_observation"]
            assert histories[left]["worker_effect_happened"] != histories[right]["worker_effect_happened"]
        result["split_counterexample"] = histories
        result["conclusion"] = {"matching_sha_proves_worker_published": False,
                                "absent_output_proves_no_worker_effect": False,
                                "observed_atomic_partial_commit": False}
        print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
