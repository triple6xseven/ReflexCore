"""Owned-file, three-arm read/plan adoption mechanism witness; not a learning dataset."""
import hashlib
import json
import tempfile
from pathlib import Path
from collections import Counter

def sha(b):
    return hashlib.sha256(b).hexdigest()

def content(seed, slot):
    return hashlib.sha256(f"31C3:{seed}:{slot}".encode()).digest()*4

def run(seed, scenario, arm, base):
    base.mkdir()
    src=base/'source'; src.mkdir()
    dst=base/'destination'; dst.mkdir()
    goal={str(i):sha(content(seed,i)) for i in range(3)}
    for revision in range(3):
        for i in range(3):
            (src/f'r{revision}-{i}.bin').write_bytes(content(seed,i))
    manifest=base/'manifest.json'
    def publish(revision):
        manifest.write_text(json.dumps({'generation':revision,'names':[f'r{revision}-{i}.bin' for i in range(3)]},sort_keys=True))
    publish(0)
    old=json.loads(manifest.read_text())
    # Physical branches differ only by their choice; mutation schedule is shared.
    if scenario in ('stale','race','read_failure','stopped','budget_exhausted'):
        publish(1)
    work=Counter(); writes=[]; observation=None; chosen=old
    stopped=scenario=='stopped'
    remaining=0 if scenario=='budget_exhausted' else 1
    refusal=None
    def read_manifest():
        work['information_attempts']+=1
        if scenario=='read_failure':
            raise OSError('fixture measurement unavailable')
        b=manifest.read_bytes()
        work['information_bytes']+=len(b)
        return json.loads(b)
    if arm!='continue':
        if stopped: refusal='stopped'
        elif not remaining: refusal='budget_exhausted'
        else:
            remaining-=1  # charge attempt, even if no usable response
            try:
                observation=read_manifest()
            except OSError:
                refusal='unknown'
            if observation is not None and arm=='adopt':
                chosen=observation
    if scenario=='race':
        # The owner changes the inventory after the extra read, before the use.
        publish(2)
    if not stopped and refusal not in ('unknown','budget_exhausted'):
        # Owner-controlled fence, not authority to execute. The read/revision
        # validation isn't an atomic guarantee for arbitrary OS processes.
        current=manifest.read_bytes()
        work['fence_reads']+=1; work['fence_bytes']+=len(current)
        if json.loads(current)!=chosen:
            refusal='generation_changed'
        else:
            for i,name in enumerate(chosen['names']):
                b=(src/name).read_bytes()
                work['source_reads']+=1; work['source_bytes']+=len(b)
                # Independent goal expectation and exclusive create.
                if sha(b)!=goal[str(i)]: raise AssertionError('unexpected source')
                with (dst/f'{i}.bin').open('xb') as f: f.write(b)
                writes.append(i); work['writes']+=1; work['written_bytes']+=len(b)
    elif stopped: refusal='stopped'
    # Independent verifier reads output without chosen manifest or writer count.
    observed={p.stem:sha(p.read_bytes()) for p in dst.iterdir() if p.is_file()}
    assert set(observed)<=set(goal)
    assert all(observed[k]==goal[k] for k in observed)
    return dict(seed=seed,scenario=scenario,arm=arm,verified=len(observed),expected=len(goal),
        refusal=refusal,work=dict(sorted(work.items())),remaining=remaining,
        previous_generation=old['generation'],observed_generation=None if observation is None else observation['generation'],
        used_generation=chosen['generation'],wrote=len(writes),post_read_generation=json.loads(manifest.read_text())['generation'])

def study():
    result=[]
    with tempfile.TemporaryDirectory(prefix='voi31-') as d:
        for i in range(16):
            seed=0x31C320261224+i
            for scenario in ('healthy','stale','race','read_failure','stopped','budget_exhausted'):
                for arm in ('continue','read_discard','adopt'):
                    result.append(run(seed,scenario,arm,Path(d)/f'{i}-{scenario}-{arm}'))
    return result

def verify(rows):
    for i in range(0,len(rows),3):
        old,discard,adopt=rows[i:i+3]
        assert len({(r['seed'],r['scenario']) for r in (old,discard,adopt)})==1
        s=old['scenario']
        scores=tuple(r['verified'] for r in (old,discard,adopt))
        want={'healthy':(3,3,3),'stale':(0,0,3),'race':(0,0,0),'read_failure':(0,0,0),'stopped':(0,0,0),'budget_exhausted':(0,0,0)}[s]
        assert scores==want,(s,scores)
        if s=='read_failure':
            assert adopt['remaining']==0 and adopt['observed_generation'] is None
            assert adopt['work']['information_attempts']==1 and not adopt['wrote']
        if s in ('stopped','budget_exhausted'):
            assert 'information_attempts' not in adopt['work'] and not adopt['wrote']
        if s=='race':
            assert adopt['observed_generation']==1 and adopt['post_read_generation']==2 and adopt['refusal']=='generation_changed'
    assert len(rows)==288

if __name__=='__main__':
    rows=study(); verify(rows)
    print(json.dumps(rows,sort_keys=True,separators=(',',':')))
