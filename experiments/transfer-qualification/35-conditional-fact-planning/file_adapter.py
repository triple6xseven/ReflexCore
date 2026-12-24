"""Physical file-reconciliation fixture for conditional fact queries.

Source family (train/adapt/cal): a route requires two distinct evidence kinds.
Shifted family (test): the same protocol requires all three, adding a genuine
file check, not an extra copy or feature column.  The three readable artifacts
are source identity/generation JSON, scope manifest text, and content bytes.

An adapter materializes a deterministic synthetic filesystem transaction in
an owned, disposable directory.  A route-level latent reliability condition
influences individual proof availability/correctness and revision coherence.
Public hints influence probabilities, but never determine the answer.

query() reads just the requested artifact.  verify() independently opens a
separate destination receipt, validates its actual data and checks that every
required fragment belongs to the same current revision.  Partial observations
can all look good even though that receipt is stale, incoherent or unavailable.
No query or verification result is cached.  No result for an unrequested query
is returned.  This is an API-level evidence boundary, not a security sandbox:
a policy must not inspect the private directory or reconstruct the fixture RNG.
The generated files are small synthetic inputs, not evidence from real users.
"""

from contextlib import contextmanager
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
import random
import re
from tempfile import TemporaryDirectory
from typing import Iterator


_NAMES = ("identity.json", "coverage.txt", "content.bin")
_REVISION = re.compile(r"[0-9a-f]{16}")
_ITEM = re.compile(r"items/[a-z0-9_-]+\.txt")


@dataclass(frozen=True)
class _Expected:
    route: str
    revision: str
    generation: int
    source: str
    scope: tuple[str, ...]
    payload: bytes
    kinds: tuple[int, ...]

    @property
    def family(self) -> str:
        return "paired-v1" if len(self.kinds) == 2 else "triple-v2"


def _int_in(value: object, lower: int, upper: int) -> bool:
    return type(value) is int and lower <= value <= upper


def _is_revision(value: object) -> bool:
    return isinstance(value, str) and _REVISION.fullmatch(value) is not None


def _is_scope(value: object) -> bool:
    return (
        isinstance(value, list)
        and all(isinstance(item, str) and _ITEM.fullmatch(item) for item in value)
        and len(set(value)) == len(value)
    )


def _validate(case: dict) -> None:
    if (
        case["domain"] != "file"
        or case["split"] not in {"train", "adapt", "cal", "test"}
        or not isinstance(case["id"], str)
        or type(case["seed"]) is not int
        or len(case["routes"]) != 2
    ):
        raise ValueError("invalid file fixture case")
    width = 3 if case["split"] == "test" else 2
    for route in case["routes"]:
        facts = route["facts"]
        if not _int_in(route["hint"], 0, 2) or len(facts) != width:
            raise ValueError("invalid file route or family")
        kinds = []
        for fact in facts:
            if (
                not _int_in(fact["kind"], 0, 2)
                or not _int_in(fact["hint"], 0, 2)
                or not _int_in(fact["cost"], 1, 2)
            ):
                raise ValueError("invalid file fact")
            kinds.append(fact["kind"])
        if len(set(kinds)) != width:
            raise ValueError("duplicate or missing evidence kind")


def _expected(seed: int, route_index: int, kinds: tuple[int, ...]) -> _Expected:
    key = sha256(f"conditional-file35:{seed}:{route_index}".encode()).hexdigest()
    return _Expected(
        route=key[:12],
        revision=key[12:28],
        generation=1 + int(key[28:34], 16),
        source="source-" + key[34:46],
        scope=tuple(f"items/{key[:8]}-{i}.txt" for i in range(3)),
        payload=b"reflex-file35\x00" + bytes.fromhex(key),
        kinds=kinds,
    )


def _json_bytes(value: object) -> bytes:
    return json.dumps(value, separators=(",", ":"), sort_keys=True).encode("ascii")


def _raw_record(
    rng: random.Random, expected: _Expected, kind: int, hint: int, reliable: bool
) -> dict | None:
    """Emit the producer's evidence data, never a stored answer."""
    probability_good = (0.88 if reliable else 0.35) + (0.04 if reliable else 0.11) * (hint - 1)
    draw = rng.random()
    revision = expected.revision
    if rng.random() < (0.055 if reliable else 0.19):
        # A stale snapshot may happen to have identical locally-checked values.
        revision = f"{(int(revision, 16) + 1) % (1 << 64):016x}"
    record = {"kind": kind, "revision": revision}
    matches = draw < probability_good
    if not matches and rng.random() < (0.25 if reliable else 0.40):
        # Missing proof or a malformed proof header/payload.
        return None if rng.random() < 0.5 else record
    if kind == 0:
        record.update(source=expected.source, generation=expected.generation - (not matches))
    elif kind == 1:
        record["scope"] = list(expected.scope if matches else expected.scope[:-1])
    else:
        payload = expected.payload if matches else expected.payload[:-1] + bytes([expected.payload[-1] ^ 1])
        record["payload"] = payload.hex()
    return record


def _write_observation(directory: Path, record: dict) -> None:
    kind = record["kind"]
    path = directory / _NAMES[kind]
    # The query-side representation is intentionally not the receipt schema.
    if kind == 0:
        value = {k: v for k, v in record.items() if k != "kind"}
        path.write_bytes(_json_bytes(value))
    elif kind == 1:
        lines = ["reflex-coverage-v1", record["revision"]]
        if "scope" not in record:
            # Distinct malformed syntax, not a valid empty scope.
            lines[0] = "truncated"
        else:
            lines.extend(record["scope"])
        path.write_text("\n".join(lines) + "\n", encoding="ascii")
    else:
        if "payload" not in record:
            path.write_bytes(b"truncated")
        else:
            path.write_bytes(record["revision"].encode("ascii") + b"\n" + bytes.fromhex(record["payload"]))


def _build(directory: Path, case: dict) -> tuple[_Expected, ...]:
    expectations = []
    for index, route in enumerate(case["routes"]):
        route_dir = directory / str(index)
        route_dir.mkdir()
        expected = _expected(case["seed"], index, tuple(fact["kind"] for fact in route["facts"]))
        expectations.append(expected)
        rng = random.Random(f"conditional-file35/evidence:{case['seed']}:{index}")
        reliable = rng.random() < 0.28 + 0.22 * route["hint"]
        records = []
        # Produce by kind, independent of the public ordering of fact slots.
        for fact in sorted(route["facts"], key=lambda item: item["kind"]):
            record = _raw_record(rng, expected, fact["kind"], fact["hint"], reliable)
            if record is not None:
                _write_observation(route_dir, record)
                records.append(record)
        # Separate destination evidence.  A failed receipt replication is not
        # inferable just by checking the observation files.
        availability = rng.random()
        outage = 0.055 if reliable else 0.14
        receipt_path = route_dir / "destination.json"
        if availability < outage / 2:
            continue
        if availability < outage:
            receipt_path.write_bytes(b'{"route":')
            continue
        receipt_path.write_bytes(
            _json_bytes({
                "family": expected.family,
                "route": expected.route,
                "revision": expected.revision,
                "records": records,
            })
        )
    return tuple(expectations)


class _CaseReader:
    __slots__ = ("_root", "_expectations")

    def __init__(self, directory: Path, expectations: tuple[_Expected, ...]):
        self._root = directory
        self._expectations = expectations

    def _route(self, route: int) -> _Expected:
        if not _int_in(route, 0, len(self._expectations) - 1):
            raise IndexError("route index out of bounds")
        return self._expectations[route]

    def query(self, route: int, fact: int) -> str:
        expected = self._route(route)
        if not _int_in(fact, 0, len(expected.kinds) - 1):
            raise IndexError("fact index out of bounds")
        kind = expected.kinds[fact]
        path = self._root / str(route) / _NAMES[kind]
        try:
            raw = path.read_bytes()
            if kind == 0:
                record = json.loads(raw)
                if (
                    not isinstance(record, dict)
                    or not _is_revision(record.get("revision"))
                    or not isinstance(record.get("source"), str)
                    or type(record.get("generation")) is not int
                    or record["generation"] < 0
                ):
                    return "U"
                matches = (record["source"], record["generation"]) == (expected.source, expected.generation)
            elif kind == 1:
                if not raw.endswith(b"\n"):
                    return "U"
                rows = raw.decode("ascii")[:-1].split("\n")
                if (
                    len(rows) < 2 or rows[0] != "reflex-coverage-v1"
                    or not _is_revision(rows[1]) or not _is_scope(rows[2:])
                ):
                    return "U"
                matches = set(rows[2:]) == set(expected.scope)
            else:
                revision, separator, payload = raw.partition(b"\n")
                if not separator or not _is_revision(revision.decode("ascii")):
                    return "U"
                matches = sha256(payload).digest() == sha256(expected.payload).digest()
        except (OSError, UnicodeError, ValueError):
            return "U"
        return "T" if matches else "F"

    def verify(self, route: int) -> str:
        """Read the independent destination receipt; no call to query()."""
        expected = self._route(route)
        try:
            receipt = json.loads((self._root / str(route) / "destination.json").read_bytes())
        except (OSError, UnicodeError, ValueError):
            return "U"
        if (
            not isinstance(receipt, dict)
            or not isinstance(receipt.get("route"), str)
            or not isinstance(receipt.get("family"), str)
            or not _is_revision(receipt.get("revision"))
            or not isinstance(receipt.get("records"), list)
        ):
            return "U"
        invalid_value = (
            receipt["route"] != expected.route
            or receipt["family"] != expected.family
            or receipt["revision"] != expected.revision
        )
        seen: set[int] = set()
        unknown = False
        for record in receipt["records"]:
            if (
                not isinstance(record, dict)
                or not _int_in(record.get("kind"), 0, 2)
                or not _is_revision(record.get("revision"))
            ):
                unknown = True
                continue
            kind = record["kind"]
            if kind in seen:
                unknown = True
                continue
            seen.add(kind)
            if kind not in expected.kinds or record["revision"] != receipt["revision"]:
                invalid_value = True
            if kind == 0:
                if (
                    not isinstance(record.get("source"), str)
                    or type(record.get("generation")) is not int
                    or record["generation"] < 0
                ):
                    unknown = True
                elif record["source"] != expected.source or record["generation"] != expected.generation:
                    invalid_value = True
            elif kind == 1:
                if not _is_scope(record.get("scope")):
                    unknown = True
                elif sorted(record["scope"]) != sorted(expected.scope):
                    invalid_value = True
            else:
                try:
                    stored_payload = bytes.fromhex(record["payload"])
                except (KeyError, TypeError, ValueError):
                    unknown = True
                else:
                    # Independent check compares destination bytes, not the
                    # digest returned by or read during the observation.
                    if stored_payload != expected.payload:
                        invalid_value = True
        if invalid_value:
            return "F"
        if unknown or seen != set(expected.kinds):
            return "U"
        return "T"


@contextmanager
def open_case(case: dict) -> Iterator[_CaseReader]:
    """Make a fresh isolated fixture; expose only requested read results."""
    _validate(case)
    with TemporaryDirectory(prefix="reflex-file35-") as directory:
        root = Path(directory)
        yield _CaseReader(root, _build(root, case))
