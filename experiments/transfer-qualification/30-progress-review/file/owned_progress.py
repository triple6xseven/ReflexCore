"""Portable, deterministic evidence harness for an owned file-materialization task.

Python 3.10+; no network, application, or native input; no third-party packages.
"""
import hashlib
import json
import stat
import tempfile
from dataclasses import dataclass, replace
from pathlib import Path


def digest(b):
    return hashlib.sha256(b).hexdigest()


PAYLOAD = (b'alpha\n', b'beta\n', b'gamma\n')
EXPECTED = tuple(digest(b) for b in PAYLOAD)
NAMES = ('a.txt', 'b.txt', 'c.txt')
MANIFEST = digest(json.dumps(list(zip(NAMES, EXPECTED)), separators=(',', ':')).encode())


@dataclass(frozen=True)
class Read:
    run: str
    session: str
    generation: int
    goal: str
    seq: int
    tick_ms: int
    mask: int | None
    status: str = 'ok'
    provenance: str = 'independent_readback'

    def normalized(self, stopped=False):
        return dict(run_id=self.run, session_id=self.session, generation=self.generation,
                    goal_id=self.goal, seq=self.seq, tick_ms=self.tick_ms, total=3,
                    completed=self.mask.bit_count() if self.mask is not None else None,
                    status='cancelled' if stopped else ('verified' if self.status=='ok' and self.mask is not None and self.provenance=='independent_readback' else 'unknown'),
                    provenance=self.provenance, member_mask=self.mask, read_status=self.status)


def witness(folder):
    """Read back named bytes; absence is known, unreadable/foreign bytes are not.

    The root is a private TemporaryDirectory, only this fixture can write it.
    No symlink follow, no directory traversal, max three generated regular files.
    """
    mask = 0
    for i, name in enumerate(NAMES):
        p = folder / name
        try:
            st = p.lstat()
        except FileNotFoundError:
            continue
        except OSError:
            return None, 'inaccessible'
        if not stat.S_ISREG(st.st_mode) or st.st_size > 64:
            return None, 'unexpected-entry'
        try:
            with p.open('rb') as f:
                data = f.read(65)
        except OSError:
            return None, 'inaccessible'
        if digest(data) != EXPECTED[i]:
            return None, 'unexpected-content'
        mask |= 1 << i
    return mask, 'ok'


class Window:
    """Three identical full snapshots over 400+ ms, maximum inter-read gap 500 ms.

    Only continuity of sampled observations is claimed; changes inside a sampling
    interval cannot be observed. Unknown breaks the window; Stop latches.
    """
    def __init__(self, scope):
        self.scope = scope
        self.last = None
        self.high_seq = self.high_tick = -1
        self.since = self.count = None
        self.stopped = False

    def clear(self):
        self.last = self.since = self.count = None

    def stop(self):
        self.stopped = True
        self.clear()

    def feed(self, obs):
        if self.stopped:
            return 'stopped'
        if (obs.run, obs.session, obs.generation, obs.goal) != self.scope:
            self.clear()
            return 'unknown-scope'
        if obs.seq <= self.high_seq or obs.tick_ms <= self.high_tick:
            self.clear()
            return 'unknown-order'
        gap = self.high_seq >= 0 and (obs.seq != self.high_seq + 1 or obs.tick_ms - self.high_tick > 500)
        self.high_seq, self.high_tick = obs.seq, obs.tick_ms
        if obs.provenance != 'independent_readback' or obs.mask is None or obs.status != 'ok' or type(obs.mask) is not int or not 0 <= obs.mask <= 7:
            self.clear()
            return 'unknown-reading'
        prior = self.last
        if not prior or gap or prior.mask != obs.mask:
            self.since, self.count = obs.tick_ms, 1
        else:
            self.count += 1
        self.last = obs
        if gap:
            return 'unknown-gap'
        if obs.mask == 7:
            return 'complete'
        if prior and (prior.mask & ~obs.mask):
            return 'changed-regressed'
        if prior and obs.mask != prior.mask:
            return 'progress'
        return 'sampled-plateau' if self.count >= 3 and obs.tick_ms-self.since >= 400 else 'observe'


def execute(folder, scenario, strategy):
    """The repair only refreshes the owned manifest cursor; normal writes use xb.

    Initial a.txt is valid. A stale plan keeps proposing it instead of b.txt. A
    healthy plan starts on b.txt. A stale cursor models a cached selection bug,
    not a timing-, random-, game- or policy-derived label.
    """
    (folder / NAMES[0]).write_bytes(PAYLOAD[0])
    cursor = 1 if scenario == 'healthy' else 0
    scope = ('owned-file-01', 'session-01', 1, MANIFEST)
    gate = Window(scope)
    operations, observations = [], []
    for step in range(8):
        if scenario == 'stop' and step == 2:
            gate.stop()
        mask, status = witness(folder)
        # Partial collector failure: suppress the measuring channel, not the
        # independent terminal validator, and never pretend missing equals zero.
        if scenario == 'partial' and step >= 1:
            mask, status = None, 'collector-missing-item'
        tick = (step * 1000 if scenario == 'sparse' else step * 200)
        obs = Read(*scope, step, tick, mask, status)
        signal = gate.feed(obs)
        observations.append({**obs.normalized(gate.stopped), 'signal': signal})
        if signal in ('stopped', 'complete'):
            break
        if signal.startswith('unknown-') or signal == 'changed-regressed':
            operations.append('defer')
            continue
        refresh = (strategy == 'always-refresh' or strategy == 'evidence' and signal == 'sampled-plateau')
        if refresh:
            cursor = next(i for i in range(3) if not (mask >> i & 1))
            operations.append('refresh')
        # Example action in the fixture; the observer never writes to the filesystem.
        try:
            with (folder / NAMES[cursor]).open('xb') as f:
                f.write(PAYLOAD[cursor])
            operations.append('create:' + NAMES[cursor])
            cursor = min(2, cursor + 1)
        except FileExistsError:
            operations.append('already-exists:' + NAMES[cursor])
    final_mask, final_status = witness(folder)
    return dict(scenario=scenario, strategy=strategy, observations=observations,
                operations=operations, final_mask=final_mask, final_status=final_status,
                success=final_status=='ok' and final_mask==7)


def selftest():
    scope = ('r', 's', 2, MANIFEST)
    o = Read(*scope, 1, 200, 1)
    def feed(rows):
        w = Window(scope)
        return [w.feed(row) for row in rows]
    b=replace(o, seq=2,tick_ms=400); c=replace(o,seq=3,tick_ms=600)
    assert feed([o,b,c])==['observe','observe','sampled-plateau']
    # Count alone cannot witness unchanged state: mask 1 and mask 2 differ.
    assert feed([o,b,replace(c,mask=2)])[-1]=='changed-regressed'
    assert feed([o,b,replace(c,mask=3)])[-1]=='progress'
    assert feed([o,b,replace(c,mask=7)])[-1]=='complete'
    for k,v in [('run','r2'),('session','s2'),('generation',3),('goal','other')]:
        assert feed([o,replace(b,**{k:v}),c])[-2:] == ['unknown-scope','unknown-gap']
    for bad in [replace(b,mask=None), replace(b,status='partial'),replace(b,mask=8),replace(b,provenance='adapter_status')]:
        assert feed([o,bad,c]) == ['observe','unknown-reading','observe']
    for bad in [o,replace(b,tick_ms=199),replace(b,tick_ms=200)]:
        assert feed([o,bad])[-1]=='unknown-order'
    assert feed([o, replace(b,seq=3)])[-1]=='unknown-gap'
    assert feed([o, replace(b,tick_ms=701)])[-1]=='unknown-gap'
    w=Window(scope); w.feed(o); w.feed(b); w.stop()
    assert w.feed(c)=='stopped' and w.feed(replace(c,mask=7))=='stopped'
    with tempfile.TemporaryDirectory() as td:
        d=Path(td); p=d/NAMES[0]; p.write_bytes(b'wrong')
        assert witness(d)==(None,'unexpected-content')
        p.unlink(); p.symlink_to(d/NAMES[1])
        assert witness(d)==(None,'unexpected-entry')
    rows=[]
    for strategy in ('no-refresh', 'always-refresh', 'evidence'):
        for scenario in ('healthy','stale','sparse','partial','stop'):
            with tempfile.TemporaryDirectory() as td:
                rows.append(execute(Path(td), scenario, strategy))
    idx={(r['strategy'],r['scenario']):r for r in rows}
    assert [idx[x,'stale']['success'] for x in ('no-refresh','always-refresh','evidence')]==[False,True,True]
    for x in ('no-refresh','always-refresh','evidence'):
        assert idx[x,'healthy']['success']
        for k in ('sparse','partial','stop'):
            r=idx[x,k]
            # Always-refresh is an intentionally aggressive comparison: it
            # can act on its initial good observation before later faults.
            if x!='always-refresh':
                assert not r['success'] and not any(op=='refresh' for op in r['operations'])
    assert idx['evidence','stop']['observations'][-1]['signal']=='stopped'
    assert idx['evidence','healthy']['operations'].count('refresh')==0
    assert idx['evidence','stale']['operations'].count('refresh')==1
    return rows


if __name__ == '__main__':
    print(json.dumps({'version':1, 'clock':'deterministic fixture ticks, not wall time',
                      'manifest_sha256':MANIFEST, 'rows':selftest()}, indent=2))
