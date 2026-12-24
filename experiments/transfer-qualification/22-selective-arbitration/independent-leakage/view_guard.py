"""Audit decision-state overlap independent of fixture IDs, bytes and node names.

Pass exact study-16 case dictionaries and *pre-effect* observed-prior masks.
A feature key deliberately identifies input-equivalent cases even when physical
states and outcomes differ: reuse may be valid, but is not a new decision task.
"""
from fractions import Fraction
from itertools import permutations
from hashlib import sha256
import json

def stable(value):
    return sha256(json.dumps(value,separators=(',',':'),sort_keys=True,allow_nan=False).encode()).hexdigest()

def visible_key(c,prior):
    if len(prior)!=8 or any(type(x) is not bool for x in prior):
        raise ValueError('eight measured boolean prior flags required')
    graph=c['graph']
    parents=[]
    for i,edges in enumerate(graph):
        if any(type(p)is not int or not 0<=p<i for p in edges):
            raise ValueError('expected topologically ordered dependency graph')
        parents.append(frozenset({i}).union(*(parents[p] for p in edges)))
    w=c['weights']; total=sum(w)
    def row(goals):
        sets=[parents[g] for g in goals]
        # All six 13-component vectors up to goal relabel are determined by
        # these values. Rational ratios reflect normalized weights exactly.
        return (c['cap'],tuple(str(Fraction(w[g-5],total)) for g in goals),
                tuple(map(len,sets)),tuple(sum(not prior[p] for p in s) for s in sets),
                tuple(len(sets[i]&sets[j]) for i,j in ((0,1),(0,2),(1,2))))
    return stable(min(row(o) for o in permutations((5,6,7))))

def guard(named_panels,old_groups=(),strict=True):
    # Old-vs-old collisions are reported but do not invalidate a fresh study.
    cohorts={}; collisions=[]
    for label, entries in named_panels.items():
        seen=set()
        for case,prior in entries:
            key=visible_key(case,prior)
            if key in cohorts or key in seen:
                collisions.append((label,case['id'],cohorts.get(key,label),key))
            cohorts.setdefault(key,label);seen.add(key)
    new=[r for r in collisions if r[0] not in old_groups or r[2] not in old_groups]
    if new and strict:raise ValueError(f'{len(new)} repeated visible-state orbits; first: {new[0]}')
    return {'distinct':len(cohorts),'collisions':collisions,'fresh_collisions':new}

def six_vector_key(c,prior,engine):
    """Fingerprint exactly what the frozen study-16 network can score."""
    return stable(sorted(engine.features(c,o,prior) for o in engine.ORDERS))
