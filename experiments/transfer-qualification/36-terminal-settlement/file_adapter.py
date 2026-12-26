"""Generated file save/commit fixture. No user data, network or live input.

Two planes: locally readable fragments, and an independently readable
destination generation. The public route hint drives local reliability.
Coherence is a noisy producer hint about *destination* replication only;
conditional on seed and other descriptors it cannot alter a single local
byte. An old generation can contain the right values, but is not current.
A missing or unreadable receipt is unknown, not a confirmed mismatch.
A destination read requires every requested local observation to be T in
the same route and reader instance. The caller must not inspect fixture
internals or reconstruct generator RNG in place of a read.
"""
from contextlib import contextmanager
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import random
from tempfile import TemporaryDirectory

__all__ = ["open_case"]
NAMES = ("source.json", "manifest.txt", "payload.bin")


def _int(x, lo, hi):
    return type(x) is int and lo <= x <= hi


def _validate(c):
    if (c["domain"] != "file" or c["split"] not in ("train", "adapt", "cal", "test")
            or type(c["seed"]) is not int or type(c["id"]) is not str
            or len(c["routes"]) != 2):
        raise ValueError("invalid file case")
    n = 3 if c["split"] == "test" else 2
    for route in c["routes"]:
        facts = route["facts"]
        if (len(facts) != n or not _int(route["hint"], 0, 2)
                or not _int(route["coherence"], 0, 2)):
            raise ValueError("invalid file route")
        if any(not _int(f["kind"], 0, 2) or not _int(f["hint"], 0, 2)
               or not _int(f["cost"], 1, 2) for f in facts):
            raise ValueError("invalid file fragment")
        if len({f["kind"] for f in facts}) != n:
            raise ValueError("duplicate file fragment kind")


@dataclass(frozen=True)
class _Ticket:
    owner: str
    rev: int
    values: tuple
    kinds: tuple


def _ticket(seed, route, kinds):
    token = hashlib.sha256(f"file36/transaction/{seed}/{route}".encode()).hexdigest()
    owner = "writer-" + token[:12]
    rev = 1 + int(token[12:20], 16)
    values = (json.dumps({"owner": owner, "revision": rev}, sort_keys=True).encode(),
              ("\n".join(f"objects/{token[20:32]}-{j}" for j in range(3))+"\n").encode(),
              b"body\0" + bytes.fromhex(token))
    return _Ticket(owner, rev, values, kinds)


def _materialize(root, case):
    tickets = []
    for r, desc in enumerate(case["routes"]):
        # Independent RNG namespaces prevent a change to the terminal hint
        # or query order from modifying the local target distribution.
        base = root / str(r)
        view, applied = base / "view", base / "applied"
        view.mkdir(parents=True)
        applied.mkdir()
        t = _ticket(case["seed"], r, tuple(f["kind"] for f in desc["facts"]))
        tickets.append(t)
        local = random.Random(f"file36/local/{case['seed']}/{r}")
        final = random.Random(f"file36/destination/{case['seed']}/{r}")
        stable = local.random() < .32 + .22 * desc["hint"]
        for f in sorted(desc["facts"], key=lambda f: f["kind"]):
            k = f["kind"]
            good = local.random() < (.88 if stable else .56) + .05*(f["hint"]-1)
            if not good and local.random() < .35:
                continue
            value = t.values[k] if good else b"old-" + t.values[k]
            (view / NAMES[k]).write_bytes(value)

        # Build a destination transaction independent of the view; partial
        # uploads, stale epochs and post-commit corruption have real byte
        # representations. Requiring three fragments gives one extra failure
        # opportunity. There is no stored success label or shared answer.
        h = desc["coherence"]
        stamps = {}
        for k in sorted(t.kinds):
            stamps[str(k)] = t.rev - int(final.random() < (.29, .115, .022)[h])
            value = t.values[k] if final.random() >= .025 else t.values[k]+b"!"
            (applied / NAMES[k]).write_bytes(value)
        seal = {"owner": t.owner, "revision": t.rev, "stamps": stamps}
        draw = final.random()
        outage = (.25, .12, .035)[h]
        if draw >= outage:
            (applied / "commit.json").write_text(json.dumps(seal), encoding="utf-8")
        elif draw >= outage/2:
            (applied / "commit.json").write_bytes(b'{"stamps":')
    return tuple(tickets)


class _Reader:
    def __init__(self, base, tickets):
        self._root, self._tickets = base, tickets
        self._passed = [set(), set()]
        self._closed = False

    def _route(self, r):
        if self._closed:
            raise RuntimeError("file case closed")
        if not _int(r, 0, len(self._tickets)-1):
            raise IndexError("invalid route")
        return self._tickets[r]

    def query(self, r, f):
        t = self._route(r)
        if not _int(f, 0, len(t.kinds)-1):
            raise IndexError("invalid local fact index")
        k = t.kinds[f]
        try:
            b = (self._root / str(r) / "view" / NAMES[k]).read_bytes()
            verdict = "T" if b == t.values[k] else "F"
        except OSError:
            verdict = "U"
        self._passed[r].discard(f)
        if verdict == "T":
            self._passed[r].add(f)
        return verdict

    def verify(self, r):
        t = self._route(r)
        if len(self._passed[r]) != len(t.kinds):
            raise RuntimeError("terminal read requires all local T in route")
        dest = self._root / str(r) / "applied"
        try:
            seal = json.loads((dest / "commit.json").read_bytes())
        except (OSError, UnicodeError, ValueError):
            return "U"
        if (not isinstance(seal, dict) or type(seal.get("owner")) is not str
                or type(seal.get("revision")) is not int or not isinstance(seal.get("stamps"),dict)):
            return "U"
        mismatch = seal["owner"] != t.owner or seal["revision"] != t.rev
        unknown = False
        for k in t.kinds:
            stamp = seal["stamps"].get(str(k))
            if type(stamp) is not int:
                unknown = True
            elif stamp != t.rev:
                mismatch = True
            try:
                if (dest / NAMES[k]).read_bytes() != t.values[k]:
                    mismatch = True
            except OSError:
                unknown = True
        return "F" if mismatch else "U" if unknown else "T"


@contextmanager
def open_case(case):
    _validate(case)
    with TemporaryDirectory(prefix="reflex-file36-") as directory:
        root = Path(directory)
        reader = _Reader(root, _materialize(root, case))
        try:
            yield reader
        finally:
            reader._closed = True
