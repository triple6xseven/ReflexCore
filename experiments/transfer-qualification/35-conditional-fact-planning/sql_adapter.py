"""Portable SQLite job-snapshot task. This is a physical, generated fixture, not user data.

A source-family route (train/adapt/cal) has two different checks, in its given order;
the held-out structural family has three and cannot settle without all three. Checks
are positions, not kind IDs. Identity compares a source/generation pair, coverage
compares a complete set of shards, and content hashes actual bytes. Missing evidence
is unknown, not a negative label. Query projections and independent settlement
evidence are materialized once in separate file-backed databases. Settlement requires
one sealed, coherent commit even when every individual projection is locally valid.
Only requested observations are returned; unqueried or failed routes never settle.
"""
import hashlib
import random
import sqlite3
from contextlib import closing, contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

__all__ = ["open_case"]

PROJECTIONS = """
CREATE TABLE spec(route INTEGER PRIMARY KEY, source TEXT, rev INTEGER, digest BLOB);
CREATE TABLE want(route INTEGER, shard INTEGER, PRIMARY KEY(route, shard));
CREATE TABLE origin(route INTEGER PRIMARY KEY, source TEXT, rev INTEGER);
CREATE TABLE inventory(route INTEGER PRIMARY KEY, n INTEGER);
CREATE TABLE shard(route INTEGER, shard INTEGER, PRIMARY KEY(route, shard));
CREATE TABLE blob(route INTEGER PRIMARY KEY, body BLOB);
"""

EVIDENCE = """
CREATE TABLE ticket(route INTEGER PRIMARY KEY, source TEXT, generation INTEGER, digest BLOB);
CREATE TABLE expected_shards(route INTEGER, id INTEGER, PRIMARY KEY(route,id));
CREATE TABLE commit_seal(route INTEGER PRIMARY KEY, generation INTEGER);
CREATE TABLE source_receipt(route INTEGER PRIMARY KEY, generation INTEGER, issuer TEXT, revision INTEGER);
CREATE TABLE manifest_receipt(route INTEGER PRIMARY KEY, generation INTEGER, item_count INTEGER);
CREATE TABLE manifest_item(route INTEGER, item INTEGER, PRIMARY KEY(route,item));
CREATE TABLE content_receipt(route INTEGER PRIMARY KEY, generation INTEGER, bytes BLOB);
"""

def _digest(data):
    return hashlib.sha256(data).digest()


def _kinds(case):
    if case["domain"] != "sql" or case["split"] not in ("train", "adapt", "cal", "test"):
        raise ValueError("not a supported SQL case")
    n = 3 if case["split"] == "test" else 2
    routes = case["routes"]
    result = []
    if len(routes) != 2:
        raise ValueError("expected two routes")
    for route in routes:
        ks = tuple(f["kind"] for f in route["facts"])
        if len(ks) != n or len(set(ks)) != n or not set(ks) <= {0, 1, 2}:
            raise ValueError("check kinds must be distinct and match the case family")
        result.append(ks)
    return tuple(result)


def _build(q, v, case, kinds):
    q.executescript(PROJECTIONS)
    v.executescript(EVIDENCE)
    rng = random.Random(case["seed"])
    for r, route in enumerate(case["routes"]):
        rev, src = rng.randrange(100_000, 900_000), f"provider-{r}"
        raw = rng.getrandbits(256).to_bytes(32, "big")
        wanted = tuple(sorted(rng.sample(range(100, 200), 3)))
        digest = _digest(raw)
        q.execute("INSERT INTO spec VALUES (?,?,?,?)", (r, src, rev, digest))
        v.execute("INSERT INTO ticket VALUES (?,?,?,?)", (r, src, rev, digest))
        q.executemany("INSERT INTO want VALUES (?,?)", ((r, s) for s in wanted))
        v.executemany("INSERT INTO expected_shards VALUES (?,?)", ((r, s) for s in wanted))
        # One latent route condition induces correlation, but neither a hint nor the
        # shared condition determines an answer. Consistency is a separate failure mode.
        reliability = (0.50 if rng.random() < 0.26 else 0.80) + 0.045 * route["hint"]
        # Sometimes a locally valid component belongs to a different commit, or
        # the commit was never sealed. These cannot be learned from a single query.
        wrong_commit = rng.choice(kinds[r]) if rng.random() < .09 else None
        if rng.random() >= .075:
            v.execute("INSERT INTO commit_seal VALUES (?,?)", (r, rev))
        for fact in route["facts"]:
            k = fact["kind"]
            good = rng.random() < min(.95, reliability + .055 * (fact["hint"] - 1))
            absent = not good and rng.random() < .42
            generation = rev - int(k == wrong_commit)
            if absent:
                continue
            if k == 0:
                actual = src if good else src + "-other"
                q.execute("INSERT INTO origin VALUES (?,?,?)", (r, actual, rev))
                v.execute("INSERT INTO source_receipt VALUES (?,?,?,?)", (r, generation, actual, rev))
            elif k == 1:
                shards = wanted if good else (*wanted[:-1], wanted[-1] + 100)
                q.execute("INSERT INTO inventory VALUES (?,?)", (r, len(shards)))
                q.executemany("INSERT INTO shard VALUES (?,?)", ((r, s) for s in shards))
                v.execute("INSERT INTO manifest_receipt VALUES (?,?,?)", (r, generation, len(shards)))
                v.executemany("INSERT INTO manifest_item VALUES (?,?)", ((r, s) for s in shards))
            else:
                body = raw if good else raw + b"!"
                q.execute("INSERT INTO blob VALUES (?,?)", (r, body))
                v.execute("INSERT INTO content_receipt VALUES (?,?,?)", (r, generation, body))


def _read_only(path):
    db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)
    db.execute("PRAGMA query_only=ON")
    return db


def _one(db, sql, r):
    return db.execute(sql, (r,)).fetchone()


def _set(db, sql, r):
    return {row[0] for row in db.execute(sql, (r,))}


def _query(db, r, k):
    source, revision, digest = _one(db, "SELECT source,rev,digest FROM spec WHERE route=?", r)
    if k == 0:
        row = _one(db, "SELECT source,rev FROM origin WHERE route=?", r)
        good = row == (source, revision)
    elif k == 1:
        row = _one(db, "SELECT n FROM inventory WHERE route=?", r)
        observed = _set(db, "SELECT shard FROM shard WHERE route=?", r)
        if row and row[0] != len(observed):
            return "U"  # partial manifest, not proof of wrong coverage
        good = observed == _set(db, "SELECT shard FROM want WHERE route=?", r)
    else:
        row = _one(db, "SELECT body FROM blob WHERE route=?", r)
        good = row is not None and _digest(row[0]) == digest
    return "U" if row is None else ("T" if good else "F")


def _settle(db, r, kinds):
    ticket = _one(db, "SELECT source,generation,digest FROM ticket WHERE route=?", r)
    seal = _one(db, "SELECT generation FROM commit_seal WHERE route=?", r)
    if ticket is None or seal is None:
        return "U"
    owner, rev, digest = ticket
    if seal != (rev,):
        return "F"
    for k in kinds:
        if k == 0:
            row = _one(db, "SELECT generation,issuer,revision FROM source_receipt WHERE route=?", r)
            valid = row == (rev, owner, rev)
        elif k == 1:
            row = _one(db, "SELECT generation,item_count FROM manifest_receipt WHERE route=?", r)
            actual = _set(db, "SELECT item FROM manifest_item WHERE route=?", r)
            if row and row[1] != len(actual):
                return "U"
            valid = bool(row and row[0] == rev and
                         actual == _set(db, "SELECT id FROM expected_shards WHERE route=?", r))
        else:
            row = _one(db, "SELECT generation,bytes FROM content_receipt WHERE route=?", r)
            valid = bool(row and row[0] == rev and _digest(row[1]) == digest)
        if row is None:
            return "U"
        if not valid:
            return "F"
    return "T"


class _Case:
    def __init__(self, kinds, projections, evidence):
        self._kinds, self._db, self._evidence = kinds, projections, evidence
        self._passed = [set() for _ in kinds]
        self._closed = False

    def _route(self, r):
        if self._closed:
            raise RuntimeError("SQL case is closed")
        if type(r) is not int or not 0 <= r < len(self._kinds):
            raise IndexError("invalid route")
        return self._kinds[r]

    def query(self, route, fact):
        kinds = self._route(route)
        if type(fact) is not int or not 0 <= fact < len(kinds):
            raise IndexError("invalid fact position")
        value = _query(self._db, route, kinds[fact])
        if value == "T":
            self._passed[route].add(fact)
        return value

    def verify(self, route):
        kinds = self._route(route)
        if len(self._passed[route]) != len(kinds):
            return "U"
        with closing(_read_only(self._evidence)) as db:
            db.execute("BEGIN")
            return _settle(db, route, kinds)


@contextmanager
def open_case(case):
    """Yield only positional query/verify operations; discard the private DBs on exit."""
    kinds = _kinds(case)
    with TemporaryDirectory(prefix="reflex-sql35-") as tmp:
        p = Path(tmp) / "projection.db"
        e = Path(tmp) / "settlement.db"
        with closing(sqlite3.connect(p)) as q, closing(sqlite3.connect(e)) as v:
            for db in (q, v):
                db.execute("PRAGMA journal_mode=MEMORY")
                db.execute("PRAGMA synchronous=OFF")  # disposable, never shared
            with q, v:
                _build(q, v, case, kinds)
        with closing(_read_only(p)) as db:
            obj = _Case(kinds, db, e)
            try:
                yield obj
            finally:
                obj._closed = True
