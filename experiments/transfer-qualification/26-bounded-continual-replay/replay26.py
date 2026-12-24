"""Offline bounded pairwise replay. No action execution, deployment or holdout I/O.

The caller supplies a frozen fit-ID allocation and independently admitted
within-case pairs (receipt statuses cannot be inferred from feature rows).
Only file_fit/sqlite_fit are legal. The study25 replay source and its prior
residual are pinned independently. Base MLP weights are not passed to fit.

Each two-update block shares one new sample across all policies. The second
update is new-only for warm_current, otherwise one historical example.
New-only therefore gets double the current exposure; equal update count
is not an equal-data or equal-lifetime-compute claim. The reset and scratch
controls share every index in the replay schedule with the warm policy.
"""
import hashlib
import json
import random
import struct
from itertools import permutations

PRIOR_SHA = 'f3b46698fb7a1b6eda4ad0d249a289ccc54134f242ac1a3eba50c77c0b0b4dc3'
REPLAY_SHA = 'd9e81955ddbf9ba95a2c40f64749e6df342763dffe000f56317e3b5f0da8ec35'
REPLAY_ALLOCATION_SHA = '4a69643dd31ef1d73ba62e19fa1e4ade19a2d3b0ca6041d22f30c92fbd7a241c'
SEED = 26024
MAX_SOURCE = 4096
MAX_CASES = 512
SLOTS_PER_ADAPTER = 256
SPLITS = ('file_fit', 'sqlite_fit')
ORDERS = tuple(permutations((5, 6, 7)))
VEC = struct.Struct('<24d')  # 22 normalized differences, base diff, utility diff
KEY = struct.Struct('<IBB')
FIELDS = frozenset(('id', 'left', 'right', 'left_features', 'right_features',
                    'left_score', 'right_score', 'left_utility', 'right_utility'))


def digest(obj):
    s = json.dumps(obj, sort_keys=True, separators=(',', ':'), allow_nan=False)
    return hashlib.sha256(s.encode('utf-8')).hexdigest()


def _allocation(mapping):
    if (not isinstance(mapping, dict) or not 1 <= len(mapping) <= MAX_CASES or
            any(type(i) is not int or not 0 <= i < 2**32 or split not in SPLITS
                for i, split in mapping.items())):
        raise ValueError('invalid fit allocation')
    return mapping


def _index(order):
    if (not isinstance(order, (tuple, list)) or len(order) != 3 or
            any(type(n) is not int for n in order) or tuple(order) not in ORDERS):
        raise ValueError('invalid action order')
    return ORDERS.index(tuple(order))


def _priority(key):
    return hashlib.sha256(b'replay26-fit-buffer-v1:' + key).digest(), key


def _bank(rank, rows, allocation, bounded_replay):
    """Build a bounded immutable byte bank; selection depends only on stable IDs.

    Bounds on source and scratch memory also apply before selection. Keep the
    smallest key hashes within each adapter; this is uniform by eligible pair,
    not by case. Record actual distinct cases in the audit.
    """
    if not isinstance(rows, (list, tuple)) or not 1 <= len(rows) <= MAX_SOURCE:
        raise ValueError('invalid fit pair count')
    allocation = _allocation(allocation)
    table = {}
    seen_actions = {}
    for r in rows:
        if not isinstance(r, dict) or r.keys() != FIELDS:
            raise ValueError('unexpected pair fields')
        i = r['id']
        if type(i) is not int or i not in allocation:
            raise ValueError('row outside fit allocation')
        l, h = _index(r['left']), _index(r['right'])
        if l >= h:
            raise ValueError('pair order is not canonical')
        key = KEY.pack(i, l, h)
        if key in table:
            raise ValueError('duplicate within-case pair')
        x, base, label = rank.pair(r['left_features'], r['right_features'],
                                   r['left_score'], r['right_score'],
                                   r['left_utility'], r['right_utility'])
        for n, side in ((l, 'left'), (h, 'right')):
            action = (tuple(r[side+'_features']), r[side+'_score'], r[side+'_utility'])
            if seen_actions.setdefault((i,n), action) != action:
                raise ValueError('inconsistent same-case action record')
        table[key] = (allocation[i], VEC.pack(*x, base, label))
    keys = sorted(table)
    if bounded_replay:
        strata = [[k for k in keys if table[k][0] == s] for s in SPLITS]
        if any(not ks for ks in strata):
            raise ValueError('replay requires both source adapters')
        keys = sorted(k for ks in strata for k in sorted(ks, key=_priority)[:SLOTS_PER_ADAPTER])
    return (tuple(keys), b''.join(table[k][1] for k in keys),
            {s:sum(table[k][0] == s for k in keys) for s in SPLITS})


def _cycles(n, seed):
    rng = random.Random(seed)
    while True:
        order = list(range(n))
        rng.shuffle(order)
        yield from order


def _update(rank, weights, bank, i, scratch=False):
    row = VEC.unpack_from(bank[1], i*VEC.size)
    return rank._step(weights, row[:22], 0.0 if scratch else row[22], row[23])


def _train(rank, current, replay, prior):
    total = rank.EPOCHS*len(current[0])
    if total % 2:
        raise ValueError('equal half schedule requires an even budget')
    shared = _cycles(len(current[0]), SEED)
    extra = _cycles(len(current[0]), SEED+1)
    old = _cycles(len(replay[0]), SEED+2)
    a = list(prior); b = list(prior)
    c = [0.0]*22; d = [0.0]*22
    trace = hashlib.sha256()
    for _ in range(total//2):
        i, j, k = next(shared), next(extra), next(old)
        trace.update(current[0][i] + current[0][j] + replay[0][k])
        a = _update(rank, _update(rank, a, current, i), current, j)
        b = _update(rank, _update(rank, b, current, i), replay, k)
        c = _update(rank, _update(rank, c, current, i), replay, k)
        d = _update(rank, _update(rank, d, current, i, True), replay, k, True)
    def model(v, mode):
        return {'schema':rank.SCHEMA, 'mode':mode, 'coefficients':v, 'steps':total}
    models = dict(warm_current=model(a,'residual'), warm_replay=model(b,'residual'),
                  reset_replay=model(c,'residual'), scratch_replay=model(d,'scratch'))
    return models, trace.hexdigest()


def fit(rank25, *, current_pairs, replay_pairs, current_fit_ids, replay_fit_ids, prior_model):
    """Return rank25.score-compatible models and a coefficient-free audit."""
    if digest(prior_model) != PRIOR_SHA:
        raise ValueError('wrong prior residual22')
    w, mode = rank25._checked_model(prior_model)
    if mode != 'residual' or rank25.INPUTS != 22 or rank25.EPOCHS != 20:
        raise ValueError('unsupported ranker ABI or update schedule')
    current_fit_ids, replay_fit_ids = map(_allocation, (current_fit_ids, replay_fit_ids))
    if current_fit_ids.keys() & replay_fit_ids.keys():
        raise ValueError('source and current fit IDs overlap')
    if digest(sorted(replay_fit_ids.items())) != REPLAY_ALLOCATION_SHA:
        raise ValueError('replay allocation disagrees with frozen study25 manifest')
    if not isinstance(replay_pairs, (list,tuple)) or not 1<=len(replay_pairs)<=MAX_SOURCE:
        raise ValueError('invalid replay pairs')
    if digest(replay_pairs) != REPLAY_SHA:
        raise ValueError('replay rows disagree with pinned verified study25 source')
    current = _bank(rank25, current_pairs, current_fit_ids, False)
    replay = _bank(rank25, replay_pairs, replay_fit_ids, True)
    models, schedule = _train(rank25, current, replay, w)
    steps = models['warm_current']['steps']
    if digest(prior_model) != PRIOR_SHA:
        raise AssertionError('prior was mutated')
    return models, dict(schema='balanced-fit-replay-v1', prior_sha256=PRIOR_SHA,
        prior_fit_pairs_sha256=REPLAY_SHA, replay_fit_allocation_sha256=REPLAY_ALLOCATION_SHA, seed=SEED, steps_each=steps,
        current_pairs=len(current[0]), current_steps_pure=steps,
        current_steps_mixed=steps//2, replay_steps_mixed=steps//2,
        buffer_rows=len(replay[0]), buffer_rows_per_split=replay[2],
        buffer_cases=len({KEY.unpack(k)[0] for k in replay[0]}),
        buffer_numeric_bytes=len(replay[1]), buffer_key_bytes=KEY.size*len(replay[0]),
        buffer_keys_sha256=hashlib.sha256(b''.join(replay[0])).hexdigest(),
        buffer_numeric_sha256=hashlib.sha256(replay[1]).hexdigest(),
        schedule_sha256=schedule, model_sha256={k:digest(v) for k,v in models.items()})
