#!/usr/bin/env python3
"""Authoritative in-memory owner registry for guided read-only queries.

The host must supply its already trusted owner identity. A string here is
not authentication, an authorization token, or proof of a user's action.
The registry owns the latest immutable core State; no externally supplied
State, core object, session ID or restore path is accepted.

One process-local lock linearizes create/view/transition/cancel/receipt and
expiry. A fixed monotonic creation deadline never renews; expired entries
are removed, and terminal receipts/tombstones occupy bounded capacity until
that deadline. A successful confirmation emits one read-only query. A lost
response can be recovered as a separate immutable receipt snapshot, not by
replaying confirmation. Neither a query nor receipt proves an effect or
authorizes execution. Process restart loses all sessions/receipts; there is
no cross-process replay protection or durable guarantee.
"""
from __future__ import annotations

import hashlib
import json
import math
import os
import re
import secrets
import stat
import threading
import time
import types
import unittest
from pathlib import Path
from typing import NamedTuple

CORE_SHA256 = "79ebd6062a54196b6dcbf95934faf62cf9392224fb43f4ee852342181b96a8f6"
SCHEMA = "reflexcore.owner-receipt.v1"
OWNER = re.compile(r"[A-Za-z0-9._:-]{1,128}\Z")
SESSION = re.compile(r"[0-9a-f]{64}\Z")
MAX_CORE_BYTES = 1_048_576
MAX_TTL_SECONDS = 3600
MAX_CAPACITY = 1024
MAX_COUNTER = (1 << 128) - 1
TERMINALS = frozenset({"confirmed", "cancelled"})
UNAVAILABLE = "Owner session unavailable"


def need(ok, message):
    if not ok:
        raise ValueError(message)


def matches(regex, value):
    return type(value) is str and regex.fullmatch(value) is not None


def canonical(value):
    return json.dumps(value, ensure_ascii=True, sort_keys=True,
                      separators=(",", ":"), allow_nan=False).encode("utf-8")


def sha(value):
    return hashlib.sha256(value).hexdigest()


def fresh(value):
    # All public responses are plain JSON data detached from owned state,
    # receipt bytes and other caller-held response objects.
    return json.loads(canonical(value))


def default_core_path():
    here = Path(__file__).absolute().parent
    core = next((here / n for n in ("zxc-guided-session.py", "guided-session.py", "session.py")
                 if (here / n).is_file()), None)
    need(core is not None, "Pinned guided core unavailable")
    return core


def load_pinned_core(core_path=None):
    """Compile the exact checked regular local bytes; never reread for import."""
    path = Path(core_path) if core_path is not None else default_core_path()
    before = path.lstat()
    need(stat.S_ISREG(before.st_mode) and 0 < before.st_size <= MAX_CORE_BYTES,
         "Expected bounded regular guided core file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        need(stat.S_ISREG(opened.st_mode)
             and (before.st_dev, before.st_ino, before.st_size)
             == (opened.st_dev, opened.st_ino, opened.st_size),
             "Guided core file identity changed")
        raw = stream.read(before.st_size + 1)
    need(len(raw) == before.st_size and sha(raw) == CORE_SHA256,
         "Pinned guided core digest mismatch")
    core = types.ModuleType("_zxc_pinned_guided_core")
    core.__file__ = str(path)
    exec(compile(raw, str(path), "exec"), core.__dict__)
    return core


class _Entry(NamedTuple):
    owner: str
    state: object  # private State from the exact pinned core
    deadline: int | float
    receipt: bytes | None


class OwnerRegistry:
    def __init__(self, vocabulary_rows, type_rows, *, clock=time.monotonic,
                 ttl_seconds=300, capacity=128, core_path=None):
        need(callable(clock), "Expected monotonic clock")
        need(type(ttl_seconds) is int and 1 <= ttl_seconds <= MAX_TTL_SECONDS,
             "Invalid fixed session TTL")
        need(type(capacity) is int and 1 <= capacity <= MAX_CAPACITY, "Invalid session capacity")
        # No externally instantiated/mutable guided core is accepted.
        core = load_pinned_core(core_path)
        self._guided = core.GuidedQuery(vocabulary_rows, type_rows)
        self._clock = clock
        self._ttl_seconds = ttl_seconds
        self._capacity = capacity
        self._entries: dict[str, _Entry] = {}
        self._lock = threading.Lock()
        self._last_now: int | float | None = None
        # The random namespace separates registry instances; a locked bounded
        # counter guarantees no reuse *within* this registry even after purge.
        # Neither the ID nor the namespace grants authority.
        self._namespace = secrets.token_hex(16)
        self._counter = 0

    @property
    def vocab_revision(self):
        return self._guided.vocab_revision

    @property
    def ttl_seconds(self):
        return self._ttl_seconds

    @property
    def capacity(self):
        return self._capacity

    def _identity(self, owner, session_id=None, *, creating=False):
        need(matches(OWNER, owner), UNAVAILABLE)
        if not creating:
            need(matches(SESSION, session_id), UNAVAILABLE)

    def _now_locked(self):
        # A supplied clock must be monotonic and non-reentrant. Exactly one
        # sample under the lock is the operation's expiry linearization point.
        try:
            now = self._clock()
            finite = type(now) in (int, float) and math.isfinite(now)
        except (ValueError, OverflowError, TypeError):
            raise ValueError("Invalid monotonic clock") from None
        need(finite, "Invalid monotonic clock")
        need(self._last_now is None or now >= self._last_now,
             "Monotonic clock moved backwards")
        self._last_now = now
        return now

    def _prune_locked(self, now):
        expired = [session_id for session_id, entry in self._entries.items() if now >= entry.deadline]
        for session_id in expired:
            del self._entries[session_id]
        return len(expired)

    def _prepare_locked(self):
        now = self._now_locked()
        self._prune_locked(now)
        return now

    def _entry_locked(self, owner, session_id, *, active=False, confirmed=False):
        entry = self._entries.get(session_id)
        # One generic error for absent/expired/closed/wrong-owner, rather than
        # revealing whether an untrusted ID exists or who owns it.
        need(entry is not None and entry.owner == owner, UNAVAILABLE)
        if active:
            need(entry.state.stage not in TERMINALS, UNAVAILABLE)
        if confirmed:
            need(entry.state.stage == "confirmed" and entry.receipt is not None, UNAVAILABLE)
        return entry

    def _new_id_locked(self):
        need(self._counter <= MAX_COUNTER, "Session ID namespace exhausted")
        session_id = self._namespace + f"{self._counter:032x}"
        self._counter += 1
        need(matches(SESSION, session_id) and session_id not in self._entries,
             "Session ID collision")
        return session_id

    def create(self, owner):
        self._identity(owner, creating=True)
        with self._lock:
            now = self._prepare_locked()
            need(len(self._entries) < self._capacity, "Owner session capacity exhausted")
            deadline = now + self._ttl_seconds
            try:
                valid = math.isfinite(deadline) and deadline > now
            except (ValueError, OverflowError, TypeError):
                valid = False
            need(valid, "Invalid monotonic deadline")
            session_id = self._new_id_locked()
            state = self._guided.start(session_id)
            view = fresh(self._guided.view(state))
            self._entries[session_id] = _Entry(owner, state, deadline, None)
            return view

    def view(self, owner, session_id):
        self._identity(owner, session_id)
        with self._lock:
            self._prepare_locked()
            entry = self._entry_locked(owner, session_id, active=True)
            return fresh(self._guided.view(entry.state))

    def _step_locked(self, entry, session_id, request):
        # Snapshot one plain request and present only the registry-owned
        # latest State to the exact core. Core validates exact stage/session/
        # revision, typed value and choice binding. No external State accepted.
        need(type(request) is dict, "Invalid guided request")
        checked_request = dict(request)
        transition = self._guided.transition(entry.state, checked_request)
        state = transition["state"]
        view = fresh(transition["next_view"])
        query = transition["query"]
        receipt_id = None
        receipt_bytes = None
        if state.stage == "confirmed":
            need(entry.state.stage == "preview" and query is not None
                 and entry.receipt is None, "Invalid guided confirmation")
            # Verify the confirmed tuple equals the separately visible
            # preview; a receipt binds this confirmation, not evidence/status.
            preview = self._guided.view(entry.state).get("preview")
            need(canonical(query) == canonical(preview), "Confirmed query differs from preview")
            snapshot = {
                "session_id": session_id, "vocab_revision": self.vocab_revision,
                "confirmed_revision": state.revision, "claim": query,
            }
            receipt_id = sha(canonical({"schema": SCHEMA, "owner": entry.owner, **snapshot}))
            receipt_bytes = canonical(dict(snapshot, receipt_id=receipt_id))
            query = fresh(query)
        else:
            need(query is None and entry.receipt is None, "Unexpected read-only query output")
        # Construct all detached outputs and receipt bytes before committing
        # one latest state. Never re-run a confirmation to recover an answer.
        result = {"next_view": view, "query": query, "receipt_id": receipt_id}
        self._entries[session_id] = _Entry(entry.owner, state, entry.deadline, receipt_bytes)
        return result

    def transition(self, owner, session_id, request):
        self._identity(owner, session_id)
        with self._lock:
            self._prepare_locked()
            entry = self._entry_locked(owner, session_id, active=True)
            return self._step_locked(entry, session_id, request)

    def cancel(self, owner, session_id, expected_revision):
        """Explicit owner cancellation with CAS; stale revisions never cancel."""
        self._identity(owner, session_id)
        with self._lock:
            self._prepare_locked()
            entry = self._entry_locked(owner, session_id, active=True)
            need(type(expected_revision) is int and expected_revision == entry.state.revision,
                 "Stale owner revision")
            view = self._guided.view(entry.state)
            choice = [c["id"] for c in view["choices"] if type(c["value"]) is str and c["value"] == "cancel"]
            need(len(choice) == 1, "Missing explicit cancellation choice")
            request = {k: view[k] for k in ("session_id", "vocab_revision", "stage", "revision")}
            request["choice_id"] = choice[0]
            return self._step_locked(entry, session_id, request)

    def receipt(self, owner, session_id):
        """Repeatable read-only copy of one past confirmed query, never reissue."""
        self._identity(owner, session_id)
        with self._lock:
            self._prepare_locked()
            entry = self._entry_locked(owner, session_id, confirmed=True)
            return json.loads(entry.receipt)

    def expire(self):
        """Trusted service maintenance; no owner data or query is returned."""
        with self._lock:
            return self._prune_locked(self._now_locked())


# Independent synthetic test fixtures; only the pinned core file is read.
def fixture_vocab():
    identities = [
        ("bridge", "alpha", "state", "current", "bool", ()),
        ("bridge", "alpha", "count", "current", "int", ("bytes", "items")),
        ("mcp", "beta", "mode", "review", "enum", ("one", "two")),
    ]
    vocabulary, specs = [], []
    for i, (scope, subject, predicate, phase, kind, options) in enumerate(identities):
        row = dict(scope=scope, subject=subject, predicate=predicate, phase=phase)
        vocabulary.append(dict(row, record_id=f"id-{i}", field="statement"))
        spec = dict(row, kind=kind)
        if kind != "bool":
            spec["units" if kind == "int" else "options"] = list(options)
        specs.append(spec)
    return vocabulary, specs


class FakeClock:
    def __init__(self, now=0):
        self.now = now
        self.calls = 0

    def __call__(self):
        self.calls += 1
        return self.now


def request_for(view, choice_value, **extra):
    matches = [c for c in view["choices"]
               if type(c["value"]) is type(choice_value) and c["value"] == choice_value]
    if len(matches) != 1:
        raise AssertionError(f"fixture choice not found: {view['stage']} {choice_value!r}")
    request = {k: view[k] for k in ("session_id", "vocab_revision", "stage", "revision")}
    return dict(request, choice_id=matches[0]["id"], **extra)


class Tests(unittest.TestCase):
    def setUp(self):
        self.rows, self.specs = fixture_vocab()
        self.clock = FakeClock()
        self.registry = OwnerRegistry(self.rows, self.specs, clock=self.clock, ttl_seconds=10, capacity=16)

    def advance(self, choices, view=None, owner="owner-A"):
        view = self.registry.create(owner) if view is None else view
        for item in choices:
            choice, extra = item if type(item) is tuple else (item, {})
            old = view
            result = self.registry.transition(owner, old["session_id"], request_for(old, choice, **extra))
            self.assertEqual(set(result), {"next_view", "query", "receipt_id"})
            self.assertIsNone(result["query"])
            self.assertIsNone(result["receipt_id"])
            view = result["next_view"]
            self.assertEqual(view["revision"], old["revision"] + 1)
            self.assertEqual(view, self.registry.view(owner, old["session_id"]))
            self.assertNotIn("state", result)
        return view

    def preview(self, value=True, owner="owner-A"):
        return self.advance(["bridge","alpha","state","current","source",value,"affirmed"], owner=owner)

    def confirm(self, preview, owner="owner-A"):
        return self.registry.transition(owner, preview["session_id"], request_for(preview, "confirm"))

    def test_confirm_once_and_lost_response_receipt(self):
        preview = self.preview()
        claim = preview["preview"]
        session = preview["session_id"]
        with self.assertRaises(ValueError):
            self.registry.receipt("owner-A",session)
        result = self.confirm(preview)
        self.assertEqual(result["query"], claim)
        self.assertEqual(result["next_view"]["stage"], "confirmed")
        self.assertTrue(matches(SESSION,result["receipt_id"]))
        expected = {
            "session_id": session, "receipt_id": result["receipt_id"], "vocab_revision": self.registry.vocab_revision,
            "confirmed_revision": result["next_view"]["revision"], "claim": claim,
        }
        # The original transition response may be lost; retrieving its
        # receipt does not invoke transition or emit a new query.
        self.assertEqual(self.registry.receipt("owner-A",session), expected)
        self.assertNotIn("query", expected)
        for _ in range(3):
            self.assertEqual(self.registry.receipt("owner-A",session), expected)
            with self.assertRaises(ValueError):
                self.confirm(preview)
        for operation in (lambda: self.registry.view("owner-A",session),
                          lambda: self.registry.cancel("owner-A",session,8)):
            with self.assertRaises(ValueError):
                operation()

    def test_wrong_owner_cannot_observe_change_cancel_or_recover(self):
        preview = self.preview()
        session = preview["session_id"]
        for operation in (
            lambda: self.registry.view("owner-a",session),
            lambda: self.registry.transition("owner-B",session,request_for(preview,"confirm")),
            lambda: self.registry.cancel("owner-B",session,preview["revision"]),
            lambda: self.registry.receipt("owner-B",session),
            lambda: self.registry.view("owner-A","0"*64),
        ):
            with self.assertRaisesRegex(ValueError, UNAVAILABLE):
                operation()
        self.assertEqual(self.registry.view("owner-A",session),preview)
        self.confirm(preview)
        with self.assertRaisesRegex(ValueError, UNAVAILABLE):
            self.registry.receipt("owner-B",session)

    def test_latest_state_only_and_foreign_session_cas(self):
        first = self.registry.create("owner-A")
        second = self.registry.create("owner-A")
        sid = first["session_id"]
        self.assertNotEqual(sid,second["session_id"])
        old = request_for(first,"bridge")
        current = self.advance(["bridge"],first)
        with self.assertRaises(ValueError):
            self.registry.transition("owner-A",sid,old)
        with self.assertRaises(ValueError):
            self.registry.transition("owner-A",sid,dict(old,stage=current["stage"],revision=current["revision"]))
        with self.assertRaises(ValueError):
            self.registry.transition("owner-A",sid,request_for(second,"bridge"))
        with self.assertRaises(ValueError):
            self.registry.cancel("owner-A",sid,first["revision"])
        # Direct/external state or replacement state is not accepted.
        with self.assertRaises(ValueError):
            self.registry.transition("owner-A", first, old)
        with self.assertRaises(ValueError):
            self.registry.transition("owner-A",sid,dict(request_for(current,"alpha"),state=first))
        self.assertEqual(self.registry.view("owner-A",sid),current)
        result = self.registry.cancel("owner-A",sid,current["revision"])
        self.assertEqual(result["next_view"]["stage"],"cancelled")
        self.assertIsNone(result["query"])
        self.assertIsNone(result["receipt_id"])
        with self.assertRaises(ValueError):
            self.registry.receipt("owner-A",sid)
        with self.assertRaises(ValueError):
            self.registry.transition("owner-A",sid,request_for(current,"alpha"))

    def test_fixed_ttl_boundary_no_sliding_renewal(self):
        view = self.registry.create("owner-A")
        self.clock.now = 9.5
        latest = self.advance(["bridge"],view)
        self.assertEqual(self.registry.view("owner-A",view["session_id"]),latest)
        self.clock.now = 10
        with self.assertRaisesRegex(ValueError, UNAVAILABLE):
            self.registry.transition("owner-A",view["session_id"],request_for(latest,"alpha"))
        self.assertEqual(self.registry.expire(),0)  # previous call purged
        new = self.registry.create("owner-A")
        self.assertNotEqual(new["session_id"],view["session_id"])

    def test_bounded_capacity_including_cancelled_and_confirmed_receipts(self):
        self.registry = OwnerRegistry(self.rows,self.specs,clock=self.clock,ttl_seconds=5,capacity=2)
        cancelled = self.registry.create("owner-A")
        self.registry.cancel("owner-A",cancelled["session_id"],0)
        preview = self.preview()
        confirm = self.confirm(preview)
        with self.assertRaisesRegex(ValueError, "capacity"):
            self.registry.create("owner-A")
        self.clock.now = 4
        self.assertEqual(self.registry.receipt("owner-A",preview["session_id"])["receipt_id"],confirm["receipt_id"])
        self.clock.now = 5
        self.assertEqual(self.registry.expire(),2)
        for sid in (cancelled["session_id"],preview["session_id"]):
            with self.assertRaisesRegex(ValueError, UNAVAILABLE):
                self.registry.receipt("owner-A",sid)
        new = [self.registry.create("owner-A")["session_id"] for _ in range(2)]
        self.assertEqual(len(set(new + [cancelled["session_id"],preview["session_id"]])),4)

    def test_clock_fail_closed_without_resurrection(self):
        view = self.registry.create("owner-A")
        self.clock.now = 3
        self.registry.view("owner-A",view["session_id"])
        for invalid in (2, True, float("nan"), float("inf"), float("-inf"), "4", 10**1000):
            self.clock.now = invalid
            with self.subTest(clock=repr(invalid)[:60]):
                with self.assertRaises(ValueError):
                    self.registry.view("owner-A",view["session_id"])
        self.clock.now = 3
        self.assertEqual(self.registry.view("owner-A",view["session_id"]),view)
        self.clock.now = 10
        self.assertEqual(self.registry.expire(),1)
        self.clock.now = 0
        with self.assertRaises(ValueError):
            self.registry.view("owner-A",view["session_id"])
        self.clock.now = 10
        with self.assertRaisesRegex(ValueError,UNAVAILABLE):
            self.registry.view("owner-A",view["session_id"])

    def test_response_detachment_and_integer_request_not_mutable(self):
        view = self.advance(["bridge","alpha","count","current","source","int","bytes"])
        view["input"]["unit"] = "items"
        sid = view["session_id"]
        actual = self.registry.view("owner-A",sid)
        self.assertEqual(actual["input"]["unit"],"bytes")
        request = request_for(actual,"enter-integer",value="17")
        polarity = self.registry.transition("owner-A",sid,request)["next_view"]
        request["value"] = "19"
        preview = self.advance(["negated"],polarity)
        guess = preview["preview"]
        self.assertEqual(guess["value"],{"kind":"int","value":17,"unit":"bytes"})
        preview["preview"]["value"]["value"] = 99
        result = self.confirm(preview)
        result["query"]["value"]["value"] = 500
        receipt = self.registry.receipt("owner-A",sid)
        self.assertEqual(receipt["claim"]["value"]["value"],17)
        receipt["claim"]["value"]["value"] = 700
        self.assertEqual(self.registry.receipt("owner-A",sid)["claim"]["value"]["value"],17)

    def race(self, *operations):
        barrier = threading.Barrier(len(operations))
        results = []
        guard = threading.Lock()

        def run(operation):
            barrier.wait(timeout=5)
            try:
                result = ("ok", operation())
            except ValueError as exc:
                result = ("refused", str(exc))
            except BaseException as exc:
                result = ("unexpected", repr(exc))
            with guard:
                results.append(result)

        threads = [threading.Thread(target=run,args=(op,)) for op in operations]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join(timeout=5)
            self.assertFalse(thread.is_alive(), "owner lock race did not finish")
        self.assertEqual(len(results),len(operations))
        self.assertFalse(any(status=="unexpected" for status,_ in results),results)
        return results

    def test_concurrent_duplicate_confirm_emits_exactly_one_query(self):
        preview = self.preview()
        sid = preview["session_id"]
        req = request_for(preview,"confirm")
        results = self.race(*[lambda: self.registry.transition("owner-A",sid,req) for _ in range(12)])
        successful = [value for status,value in results if status=="ok"]
        self.assertEqual(len(successful),1)
        self.assertEqual(successful[0]["query"],preview["preview"])
        self.assertEqual(self.registry.receipt("owner-A",sid)["receipt_id"],successful[0]["receipt_id"])

    def test_concurrent_confirm_cancel_linearizes_one_terminal(self):
        for _ in range(8):
            preview = self.preview()
            sid = preview["session_id"]
            results = self.race(
                lambda: self.confirm(preview),
                lambda: self.registry.cancel("owner-A",sid,preview["revision"]),
            )
            successful = [value for status,value in results if status=="ok"]
            self.assertEqual(len(successful),1)
            result = successful[0]
            if result["next_view"]["stage"] == "confirmed":
                self.assertEqual(result["query"],preview["preview"])
                self.assertIsNotNone(self.registry.receipt("owner-A",sid))
            else:
                self.assertEqual(result["next_view"]["stage"],"cancelled")
                self.assertIsNone(result["query"])
                with self.assertRaises(ValueError):
                    self.registry.receipt("owner-A",sid)

    def test_confirmation_at_deadline_cannot_beat_expiration(self):
        preview = self.preview()
        self.clock.now = 10
        results = self.race(lambda: self.confirm(preview), self.registry.expire)
        self.assertEqual(len([v for s,v in results if s=="ok"]),1)
        self.assertEqual(len([v for s,v in results if s=="refused"]),1)
        self.assertTrue(all(type(v) is int for s,v in results if s=="ok"))
        with self.assertRaises(ValueError):
            self.registry.receipt("owner-A",preview["session_id"])

    def test_core_pin_options_and_owner_validation(self):
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            OwnerRegistry(self.rows,self.specs,core_path=__file__)
        for options in ({"ttl_seconds":True},{"ttl_seconds":0},{"ttl_seconds":MAX_TTL_SECONDS+1},
                        {"capacity":False},{"capacity":0},{"capacity":MAX_CAPACITY+1},{"clock":None}):
            with self.assertRaises(ValueError):
                OwnerRegistry(self.rows,self.specs,**options)
        for owner in ("",None,123,"a b","a/b","a"*129,"владелец"):
            with self.assertRaises(ValueError):
                self.registry.create(owner)
        initial = self.registry.create("owner-A")
        self.assertTrue(matches(SESSION,initial["session_id"]))
        with self.assertRaises(ValueError):
            self.registry.view("owner-A",initial["session_id"].upper())
        # Fresh process/registry lifecycle has no previous state or receipt.
        other = OwnerRegistry(self.rows,self.specs,clock=self.clock,ttl_seconds=10)
        with self.assertRaisesRegex(ValueError,UNAVAILABLE):
            other.view("owner-A",initial["session_id"])
        self.assertNotEqual(other.create("owner-A")["session_id"],initial["session_id"])


if __name__ == "__main__":
    unittest.main()
