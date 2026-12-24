"""Reconstruct fit-only actions from the committed Study 25/26 pair bank."""
import base64,gzip,hashlib,importlib.util,json
from pathlib import Path

def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m

def fit_rows(study, expected_digest):
    compact=study/'compact'
    idx=json.loads((compact/'index.json').read_bytes())['pair-rows.json']
    enc=b''.join(base64.b64decode((compact/f).read_bytes().strip(),validate=True) for f in idx['parts'])
    assert hashlib.sha256(enc).hexdigest()==idx['compressed_sha256']
    raw=gzip.decompress(enc)
    assert len(raw)==idx['bytes'] and hashlib.sha256(raw).hexdigest()==idx['sha256']
    rows=json.loads(raw)
    assert all(r['id'] in expected_digest[1] for r in rows)
    # Pinned canonical JSON separately from transport SHA.
    assert expected_digest[0](rows)==expected_digest[2]
    return rows

def setup(studies):
    s=Path(studies).resolve()
    p25=s/'25-frozen-residual-ranker';p26=s/'26-bounded-continual-replay'
    if not p26.exists():
        p26=next(s.glob('26-*'))
    rank=load('rank25',p25/'residual_ranker.py')
    replay=load('replay26',p26/'replay26.py')
    p25_cases=load('p25',p25/'panel25.py').build(s)[0]
    p26_cases=load('p26',p26/'panel26.py').build(s)[0]
    old_ids={c['id']:c['split'] for c in p25_cases if c['split'].endswith('_fit')}
    new_ids={c['id']:c['split'] for c in p26_cases if c['split'].endswith('_fit')}
    training=json.loads((p26/'compact'/'training.json').read_bytes())
    previous=fit_rows(p25,(replay.digest,old_ids,replay.REPLAY_SHA))
    current=fit_rows(p26,(replay.digest,new_ids,training['current_pairs_sha']))
    old=replay.digest(sorted(old_ids.items()));assert old==replay.REPLAY_ALLOCATION_SHA
    x=[rank.pair(r['left_features'],r['right_features'],r['left_score'],r['right_score'],r['left_utility'],r['right_utility']) for r in previous]
    prior,_=rank.fit(x)
    assert replay.digest(prior)==replay.PRIOR_SHA
    args=dict(current_pairs=current,replay_pairs=previous,current_fit_ids=new_ids,replay_fit_ids=old_ids,prior_model=prior)
    return replay,rank,args,training['audit']
