"""Owned synthetic transaction evidence, never a production execution authority."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import stat
from contextlib import closing

PHASES = ("before_reserve", "after_reserve", "after_effect", "after_receipt", "after_commit", "normal")
ADAPTERS = ("atomic", "file")
VERSION = hashlib.sha256(Path(__file__).read_bytes()).hexdigest()

def digest(b):
    return hashlib.sha256(b).hexdigest()

def identity(path, directory=False):
    st = path.lstat()
    if not (stat.S_ISDIR(st.st_mode) if directory else stat.S_ISREG(st.st_mode)):
        raise ValueError("unexpected path type")
    return [st.st_dev, st.st_ino]

def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"))

def db_path(root):
    return root / "state.db"

def connect(root, readonly=False, initialize=False):
    if readonly:
        return sqlite3.connect(db_path(root).as_uri() + "?mode=ro", uri=True, timeout=3)
    c = sqlite3.connect(db_path(root).as_uri() + ("?mode=rwc" if initialize else "?mode=rw"), uri=True, timeout=3)
    c.execute("PRAGMA journal_mode=WAL")
    c.execute("PRAGMA synchronous=FULL")
    return c

def create(root, adapter, namespace):
    root.mkdir()
    with closing(connect(root, initialize=True)) as c, c:
        c.executescript("""
        CREATE TABLE authority (binding TEXT NOT NULL);
        CREATE TABLE reservation (op TEXT PRIMARY KEY, binding TEXT NOT NULL);
        CREATE TABLE effect (op TEXT PRIMARY KEY, value BLOB NOT NULL);
        CREATE TABLE receipt (op TEXT PRIMARY KEY, binding TEXT NOT NULL, evidence TEXT NOT NULL);
        """)
    payload = ("owned fixture:" + namespace).encode()
    m = dict(adapter=adapter, root_id=identity(root, True), db_id=identity(db_path(root)),
             namespace=namespace, op="write:" + namespace, sha=digest(payload), version=VERSION)
    with closing(connect(root)) as c, c:
        c.execute("INSERT INTO authority VALUES (?)", (canonical(m),))
    return m

def payload(m):
    return ("owned fixture:" + m["namespace"]).encode()

def validate(root, m):
    if (set(m) != {"adapter", "root_id", "db_id", "namespace", "op", "sha", "version"}
        or m["adapter"] not in ADAPTERS or m["version"] != VERSION
        or m["op"] != "write:" + m["namespace"] or m["sha"] != digest(payload(m))
        or identity(root, True) != m["root_id"] or identity(db_path(root)) != m["db_id"]):
        raise ValueError("binding mismatch")

def check_authority(c, binding):
    if c.execute("SELECT binding FROM authority").fetchall() != [(binding,)]:
        raise ValueError("unrecognized authority")

def file_evidence(root):
    p = root / "effect.bin"
    fd = os.open(p, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as f:
        st = os.fstat(f.fileno())
        if not stat.S_ISREG(st.st_mode):
            raise ValueError("not a file")
        data = f.read(4097)
        if len(data) > 4096:
            raise ValueError("oversized")
        st2 = os.fstat(f.fileno())
    if (st.st_size, st.st_mtime_ns, st.st_ctime_ns) != (st2.st_size, st2.st_mtime_ns, st2.st_ctime_ns):
        raise ValueError("changed during read")
    if identity(p) != [st.st_dev, st.st_ino]:
        raise ValueError("replaced during read")
    return dict(sha=digest(data), file_id=[st.st_dev, st.st_ino], size=st.st_size, mtime_ns=st.st_mtime_ns, ctime_ns=st.st_ctime_ns)

def exit_at(phase, boundary):
    if phase == boundary:
        os._exit(73)

def act(root, m, phase):
    validate(root, m)
    op, binding = m["op"], canonical(m)
    exit_at(phase, "before_reserve")
    with closing(connect(root)) as c, c:
        c.execute("BEGIN IMMEDIATE")
        validate(root, m)
        check_authority(c, binding)
        if any(c.execute("SELECT 1 FROM " + table + " LIMIT 1").fetchone() for table in ("reservation","effect","receipt")):
            raise ValueError("already reserved or nonempty")
        c.execute("INSERT INTO reservation VALUES (?,?)", (op, binding))
    exit_at(phase, "after_reserve")
    with closing(connect(root)) as c, c:
        c.execute("BEGIN IMMEDIATE")
        validate(root, m)
        check_authority(c, binding)
        if (c.execute("SELECT op,binding FROM reservation").fetchall() != [(op,binding)]
            or c.execute("SELECT 1 FROM effect LIMIT 1").fetchone()
            or c.execute("SELECT 1 FROM receipt LIMIT 1").fetchone()):
            raise ValueError("changed reservation or state")
        if m["adapter"] == "atomic":
            c.execute("INSERT INTO effect VALUES (?,?)", (op, payload(m)))
            evidence = {"sha": m["sha"]}
        else:
            p = root / "effect.bin"
            with p.open("xb") as f:
                f.write(payload(m))
                f.flush()
                os.fsync(f.fileno())
            fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.fsync(fd)
            finally:
                os.close(fd)
            evidence = file_evidence(root)
        exit_at(phase, "after_effect")
        c.execute("INSERT INTO receipt VALUES (?,?,?)", (op, binding, canonical(evidence)))
        exit_at(phase, "after_receipt")
    exit_at(phase, "after_commit")

def inspect(root, m):
    """Read-only classification; never grants permission to run or rerun."""
    try:
        validate(root, m)
        op, binding = m["op"], canonical(m)
        c = connect(root, True)
        try:
            c.execute("BEGIN")
            check_authority(c, binding)
            reservation = c.execute("SELECT op,binding FROM reservation").fetchall()
            effects = c.execute("SELECT op,value FROM effect").fetchall()
            receipts = c.execute("SELECT op,binding,evidence FROM receipt").fetchall()
            if m["adapter"] == "atomic":
                if effects not in ([], [(op, payload(m))]):
                    return "Unknown"
                observed = {"sha": digest(effects[0][1])} if effects else None
                if (root / "effect.bin").exists() or (root / "effect.bin").is_symlink():
                    return "Unknown"
            else:
                if effects:
                    return "Unknown"
                try:
                    observed = file_evidence(root)
                except FileNotFoundError:
                    observed = None
            if not reservation:
                result = "NotStarted" if not receipts and observed is None else "Unknown"
            elif reservation != [(op, binding)]:
                result = "Unknown"
            elif not receipts:
                result = "NoCommittedEffect" if m["adapter"] == "atomic" and observed is None else "Unknown"
            elif len(receipts) == 1 and observed is not None and observed["sha"] == m["sha"] and receipts[0] == (op, binding, canonical(observed)):
                result = "Verified"
            else:
                result = "Unknown"
            validate(root, m)
            # Fresh identity and readback after the snapshot; does not promise future stability.
            if m["adapter"] == "file" and observed is not None and file_evidence(root) != observed:
                return "Unknown"
            return result
        finally:
            c.close()
    except (OSError, sqlite3.Error, ValueError, TypeError, KeyError):
        return "Unknown"

def bytes_only(root, m):
    try:
        if m["adapter"] == "file":
            return file_evidence(root)["sha"] == m["sha"]
        with closing(connect(root, True)) as c, c:
            row = c.execute("SELECT value FROM effect WHERE op=?", (m["op"],)).fetchone()
            return row is not None and digest(row[0]) == m["sha"]
    except (OSError, sqlite3.Error, ValueError):
        return False

def main():
    p = argparse.ArgumentParser()
    p.add_argument("command", choices=["act", "inspect"])
    p.add_argument("root", type=Path)
    p.add_argument("manifest", type=Path)
    p.add_argument("phase", nargs="?", choices=PHASES)
    a = p.parse_args()
    m = json.loads(a.manifest.read_text())
    if a.command == "act":
        act(a.root, m, a.phase)
    else:
        print(inspect(a.root, m))

if __name__ == "__main__":
    main()
