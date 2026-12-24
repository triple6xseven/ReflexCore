"""Study 29 compact sparse-support preparation for the pinned offline replay.

Keep the immutable Study 26 numeric bank. Retain only fixed-width byte metadata
for the exact Study 27 sparse arithmetic. Decode at most three rows per shared
update block; do not retain Python float tuples for the whole fitting bank.
Call only behind the reference fit admission.
"""
import hashlib
import math
from pathlib import Path

COMPILED_SHA="1cb7a385b7f23e349c474524568a0079a3faa74f0895c6979c0eda14fc9108cc"
WIDTH=22
STRIDE=WIDTH+1
CURRENT_LIMIT=4096
REPLAY_LIMIT=512
MAX_SUPPORT_BYTES=STRIDE*(CURRENT_LIMIT+REPLAY_LIMIT)


def _support(replay,bank,limit):
    keys,encoded,_=bank
    if (type(encoded) is not bytes or not 1<=len(keys)<=limit
            or len(encoded)!=replay.VEC.size*len(keys)):
        raise ValueError("invalid bounded numeric bank")
    # Row layout: one count, up to 22 ordered coordinate indices, zero padding.
    # No floats, dynamic row objects, or platform-native int widths retained.
    metadata=bytearray(len(keys)*STRIDE)
    for i,row in enumerate(replay.VEC.iter_unpack(encoded)):
        if (not all(map(math.isfinite,row)) or any(not -1<=x<=1 for x in row[:WIDTH])
                or not -2<=row[23]<=2):
            raise ValueError("invalid decoded fit row")
        indices=bytes(j for j in range(WIDTH) if row[j]!=0.0)
        start=i*STRIDE
        metadata[start]=len(indices)
        metadata[start+1:start+1+len(indices)]=indices
    return bytes(metadata)


def _decode(replay,bank,metadata,i):
    start=i*STRIDE
    return replay.VEC.unpack_from(bank[1],i*replay.VEC.size),metadata[start+1:start+1+metadata[start]]


def bind(compiled):
    """Reuse the already qualified numeric update implementation, unchanged."""
    if hashlib.sha256(Path(compiled.__file__).read_bytes()).hexdigest()!=COMPILED_SHA:
        raise ValueError("unqualified compiled replay source")
    step=compiled._step
    def train(replay,rank,current,previous,prior):
        compiled.verify_reference(replay,rank)
        if (replay.MAX_SOURCE!=CURRENT_LIMIT or replay.SLOTS_PER_ADAPTER*2!=REPLAY_LIMIT
                or len(prior)!=WIDTH or not all(type(v) in (int,float) and math.isfinite(v) for v in prior)):
            raise ValueError("invalid replay ABI or prior")
        total=rank.EPOCHS*len(current[0])
        if total%2:
            raise ValueError("equal half schedule requires an even budget")
        new_support=_support(replay,current,CURRENT_LIMIT)
        old_support=_support(replay,previous,REPLAY_LIMIT)
        shared=replay._cycles(len(current[0]),replay.SEED)
        extra=replay._cycles(len(current[0]),replay.SEED+1)
        old=replay._cycles(len(previous[0]),replay.SEED+2)
        a=list(prior);b=list(prior);c=[0.0]*WIDTH;d=[0.0]*WIDTH
        trace=hashlib.sha256()
        lr=rank.LR;reg=2*rank.L2
        for _ in range(total//2):
            i,j,k=next(shared),next(extra),next(old)
            trace.update(current[0][i]+current[0][j]+previous[0][k])
            u=_decode(replay,current,new_support,i)
            v=u if i==j else _decode(replay,current,new_support,j)
            w=_decode(replay,previous,old_support,k)
            a=step(step(a,u,lr,reg),v,lr,reg)
            b=step(step(b,u,lr,reg),w,lr,reg)
            c=step(step(c,u,lr,reg),w,lr,reg)
            d=step(step(d,u,lr,reg,True),w,lr,reg,True)
        def model(v,mode):
            return dict(schema=rank.SCHEMA,mode=mode,coefficients=v,steps=total)
        return dict(warm_current=model(a,"residual"),warm_replay=model(b,"residual"),
                    reset_replay=model(c,"residual"),scratch_replay=model(d,"scratch")),trace.hexdigest()
    return train
