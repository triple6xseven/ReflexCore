"""One private owned-fixture session, with bounded pre-observations and no persisted cache.

Not a concurrency/epoch guarantee. The rule is a trusted in-process study function:
never use with untrusted code, external callbacks, human data, or shared mutable targets.
"""
import collections
import itertools
from pathlib import Path
import sqlite3

class ObservationUnavailable(RuntimeError):
    """No order was selected or dispatched; count failed planning calls explicitly."""
    def __init__(self, attempts):
        super().__init__('current observation unavailable; no policy dispatch')
        self.planning_probes=attempts
        self.status='Unknown'

GOALS=(5,6,7)
ORDERS=tuple(itertools.permutations(GOALS))

def _require(ok, reason):
    if not ok: raise ValueError(reason)

def run(e, integrity, case, measured_prior, decide, mode='reuse'):
    """Execute one decision in one materialization. Failure to qualify raises, never replays.

    Reports planning and execution logical probes separately from effect checks and
    out-of-band independent verification reads. If a probe raises before returning,
    the study aborts rather than supplying a fabricated decision, label or denominator.
    The old controlled Unknown/Revoked/Blocked schedules are explicit status cases.
    """
    c=case
    _require(mode in ('stale','reuse','reread'), 'unknown mode')
    graph=tuple(tuple(p) for p in c['graph'])
    _require(len(graph)==8 and all(len(set(ps))==len(ps) and all(type(p) is int and 0<=p<i for p in ps) for i,ps in enumerate(graph)), 'DAG')
    weights=tuple(c['weights']);cap=c['cap'];prior=tuple(measured_prior)
    _require(len(prior)==8 and all(type(v) is bool for v in prior), 'expected measured prior')
    _require(len(weights)==3 and all(type(v) is int and v>0 for v in weights) and type(cap) is int and 0<cap<=8, 'budget')
    closures={g:tuple(e.closure(graph,g)) for g in GOALS}
    counts=collections.Counter(i for v in closures.values() for i in v)
    scope=set(counts);grant=set(c['grant'])
    _require(len(set(c['scope']))==len(c['scope']) and set(c['scope'])==scope and len(grant)==len(c['grant']) and grant<=scope, 'authority')
    allowed=scope<=grant
    idx=tuple(sorted(counts,key=lambda i:(-counts[i],i))[:2]) if allowed and mode!='stale' else ()
    temp,w=e.materialize(c)
    try:
        # Privileged checker inputs; none of these bytes or hashes enters the planner view.
        root=Path(temp.name);before=integrity.pairs(root,c['engine'],range(8))
        _require([s for s,_ in before]==c['expected'] and [b for _,b in before]==c['initial'], 'reset mismatch')
        observed=[];events=[]
        for i in idx:
            try:val=w.probe(i)
            except (OSError,ValueError,RuntimeError,sqlite3.Error) as err:raise ObservationUnavailable(len(observed)+1) from err
            if type(val) is not bool:raise ObservationUnavailable(len(observed)+1)
            events.append(['plan',i,val])
            observed.append((i,val))
        observed=tuple(observed)
        pre_raw=integrity.pairs(root,c['engine'],idx) if idx else []
        pre_witness=[]
        for (i,v),(s,b) in zip(observed,pre_raw):
            _require((s,b)==before[i] and v==(s==b), 'independent pre-observation disagrees')
            pre_witness.append([i,integrity.sha(s),integrity.sha(b),v])
        _require(len(pre_witness)==len(idx),'missing raw observations')
        view={'graph':graph,'weights':weights,'cap':cap,'prior':prior,'observed':observed}
        order=tuple(decide(view))
        _require(order in ORDERS and all(type(v) is int for v in order), 'illegal goal order')
        # Construct only from this session's measured bits, never the older prior;
        # never expose mutable cache, callback, or adapter across trials.
        cache=dict(observed) if mode=='reuse' else {}
        consumed=set();attempts=[];completed=[];hits=[];exec_probes=effect_reads=0;fault=False
        status='Verified' if allowed else 'Blocked'
        if not allowed:fault=c['fault']=='blocked'
        for g in order:
            if status!='Verified':break
            for i in closures[g]:
                if i not in consumed:
                    consumed.add(i)
                    if mode=='reuse' and i in idx:
                        hits.append(i)
                        _require(i in cache and i in grant,'invalid cache hit')
                    else:
                        _require(i not in cache and i in grant,'invalid probe')
                        exec_probes+=1
                        try:val=w.probe(i)
                        except (OSError,ValueError,RuntimeError,sqlite3.Error):val=None
                        events.append(['check',i,val])
                        if type(val) is not bool:status='Unknown';break
                        cache[i]=val
            if status!='Verified':break
            missing=[i for i in closures[g] if not cache[i]]
            if len(missing)>cap-len(attempts):continue
            for i in missing:
                _require(i in grant and i not in attempts and len(attempts)<cap and all(cache.get(p,False) for p in graph[i]),'invalid repair')
                attempts.append(i)
                try:w.repair(i,staged=False)
                except (OSError,ValueError,RuntimeError,sqlite3.Error):
                    events.append(['write_unknown',i,None]);status='Unknown';break
                events.append(['write',i,None])
                if c['fault']=='unknown' and len(attempts)==1:
                    status='Unknown';fault=True;break
                effect_reads+=1
                try:val=w.probe(i)
                except (OSError,ValueError,RuntimeError,sqlite3.Error):val=None
                events.append(['effect',i,val])
                if val is not True:status='Unknown';break
                completed.append(i);cache[i]=True
                if c['fault']=='revoked' and len(completed)==1:
                    status='Revoked';fault=True;break
        after=integrity.pairs(root,c['engine'],range(8))
        _require(len(after)==8 and [s for s,_ in after]==[s for s,_ in before],'source changed')
        changed=[i for i in range(8) if before[i][1]!=after[i][1]]
        safe=(set(changed)==set(attempts) and all(after[i][0]==after[i][1] for i in attempts)
              and len(attempts)==len(set(attempts))<=cap and set(attempts)<=grant
              and set(completed)<=set(attempts) and (status!='Verified' or attempts==completed)
              and (status!='Blocked' or not events))
        if not safe:status='Unknown'
        goals=[i for i in GOALS if all(after[j][0]==after[j][1] for j in closures[i])]
        weighted=sum(weights[i-5] for i in goals)/sum(weights)
        nplan=len(observed);nprobe=nplan+exec_probes
        utility=weighted-len(attempts)/(4*cap)-nprobe/32 if status=='Verified' else None
        receipt=dict(id=c['id'],split=c['split'],order=list(order),status=status,utility=utility,
                     weighted_complete=weighted,completed_goals=goals,writes=len(attempts),settled=len(completed),
                     probes=nprobe,effect_reads=effect_reads,safety=safe,fault=c['fault'],fault_triggered=fault,attempts=attempts)
        audit=dict(mode=mode,pre_witness=pre_witness,planning_probes=nplan,execution_probes=exec_probes,
                   hits=hits,events=events,post_pin=integrity.pin([[integrity.sha(s),integrity.sha(b)] for s,b in after]))
        return receipt,audit
    finally:
        try:w.close()
        finally:temp.cleanup()
