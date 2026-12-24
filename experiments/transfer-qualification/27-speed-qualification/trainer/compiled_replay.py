"""Numerically exact execution kernel for the pinned Study 26 fit.

Use only behind replay26.fit's existing admission and immutable bank
construction. This changes neither the fit allocation, replay sampling nor
model schema. No model persistence, holdout access or production activation.
"""
import hashlib
import math
from pathlib import Path

REFERENCE_REPLAY_SHA = "03031bb3dffdf2a75b264a9b5d87fb0d55d78864a4221c0b2c50e2728b0a59e3"
REFERENCE_RANK_SHA = "5c8ea28b51d9ec29a0f96132842a008dc4cfebea148708bee1a786a8f893abc5"


def verify_reference(replay, rank):
    """Refuse to silently carry arithmetic assumptions to another trainer."""
    for module, pin in ((replay, REFERENCE_REPLAY_SHA), (rank, REFERENCE_RANK_SHA)):
        if hashlib.sha256(Path(module.__file__).read_bytes()).hexdigest() != pin:
            raise ValueError("unqualified replay or ranker source")
    if (rank.INPUTS, rank.EPOCHS, rank.LR, rank.L2, replay.VEC.size) != (22,20,0.02,0.001,192):
        raise ValueError("unqualified replay or ranker ABI")


def _compile(replay, bank, limit):
    keys, encoded, _ = bank
    if not 1 <= len(keys) <= limit or len(encoded) != replay.VEC.size*len(keys):
        raise ValueError("invalid bounded numeric bank")
    # Keep one immutable decoded row, not one per update/event. Sparse index
    # positions retain the original coordinate order.
    result = []
    for row in replay.VEC.iter_unpack(encoded):
        if (not all(map(math.isfinite,row)) or any(not -1 <= t <= 1 for t in row[:22])
                or not -2 <= row[23] <= 2):
            raise ValueError("invalid decoded fit row")
        result.append((row,tuple(j for j in range(22) if row[j] != 0.0)))
    return tuple(result)


def _step(weights, packed, lr, regularization, scratch=False):
    row, nonzero = packed
    # Dropping signed-zero products from an ordered finite math.fsum leaves
    # its result unchanged; all nonzero terms keep their original order.
    # Every coefficient still receives the *same* regularization update,
    # including zero-difference entries. Do not combine error arithmetic or
    # replace fsum with sum, a BLAS dot, or a reassociated multiply-add.
    offset = 0.0 if scratch else row[22]
    d = 2*(offset + math.fsum([weights[j]*row[j] for j in nonzero]) - row[23])
    out = [a-lr*(d*t+regularization*a) for a,t in zip(weights,row)]
    # VEC produces floats; the checked prior and all subsequent outputs are
    # finite floats, so _finite's repeated dynamic int/float test is redundant.
    if not all(map(math.isfinite,out)):
        raise ValueError("nonfinite pair update")
    return out


def train(replay, rank, current, previous, prior):
    """Drop-in internal kernel: call with verified study26.bank outputs only."""
    verify_reference(replay,rank)
    if len(prior)!=22 or not all(type(v) in (int,float) and math.isfinite(v) for v in prior):
        raise ValueError("invalid finite prior")
    total = rank.EPOCHS*len(current[0])
    if total%2:
        raise ValueError("equal half schedule requires an even budget")
    new_rows = _compile(replay,current,replay.MAX_SOURCE)
    old_rows = _compile(replay,previous,2*replay.SLOTS_PER_ADAPTER)
    shared = replay._cycles(len(new_rows),replay.SEED)
    extra = replay._cycles(len(new_rows),replay.SEED+1)
    old = replay._cycles(len(old_rows),replay.SEED+2)
    a=list(prior); b=list(prior); c=[0.0]*22; d=[0.0]*22
    trace=hashlib.sha256()
    lr=rank.LR; reg=2*rank.L2
    for _ in range(total//2):
        i,j,k=next(shared),next(extra),next(old)
        trace.update(current[0][i]+current[0][j]+previous[0][k])
        u,v,w=new_rows[i],new_rows[j],old_rows[k]
        a=_step(_step(a,u,lr,reg),v,lr,reg)
        b=_step(_step(b,u,lr,reg),w,lr,reg)
        c=_step(_step(c,u,lr,reg),w,lr,reg)
        d=_step(_step(d,u,lr,reg,True),w,lr,reg,True)
    def model(v,mode):
        return dict(schema=rank.SCHEMA,mode=mode,coefficients=v,steps=total)
    return dict(warm_current=model(a,"residual"),warm_replay=model(b,"residual"),
                reset_replay=model(c,"residual"),scratch_replay=model(d,"scratch")), trace.hexdigest()
