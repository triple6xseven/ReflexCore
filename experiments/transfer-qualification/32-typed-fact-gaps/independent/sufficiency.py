"""Finite witness oracle independent of implementation and intended for typed observation contracts.

The universe is an explicit declared owner scope (not the world). A partial query may
still prove positive existence or non-uniqueness. It cannot prove a missing name or
uniqueness without completeness over the requested predicate and revision.
"""
from itertools import product
from pathlib import Path
import json

TRUTHS=('present','absent','unique','multiple')
UNKNOWN='unknown'


def powerset(n):
    for bits in range(1<<n):
        yield frozenset(i for i in range(n) if bits>>i&1)


def worlds_for(scope, inspected, seen):
    """Enumerate all worlds consistent with physically observed positive AND negative results."""
    assert seen<=inspected<=scope
    for extra in powerset(len(scope)):
        world=seen | (extra & (scope-inspected))
        if world<=scope:yield world


def truthful(kind, universe):
    return {'present':bool(universe),'absent':not universe,
            'unique':len(universe)==1,'multiple':len(universe)>=2}[kind]


def independent_answer(kind,scope,coverage,matched,at_same_revision=True):
    if not at_same_revision:return UNKNOWN
    possibilities={truthful(kind,w) for w in worlds_for(scope,coverage,matched)}
    return possibilities.pop() if len(possibilities)==1 else UNKNOWN


def fast_rule(kind,scope,coverage,matched,at_same_revision=True):
    if not at_same_revision: return UNKNOWN
    complete=coverage==scope
    if kind=='present':return True if matched else False if complete else UNKNOWN
    if kind=='absent':return False if matched else True if complete else UNKNOWN
    if kind=='multiple':return True if len(matched)>=2 else False if complete else UNKNOWN
    if kind=='unique':
        if len(matched)>=2:return False
        return len(matched)==1 if complete else UNKNOWN
    raise ValueError(kind)


def study():
    checked=0; mismatches=[]; unknown={k:0 for k in TRUTHS}; conservative={k:0 for k in TRUTHS}
    for n in range(5):
        scope=frozenset(range(n))
        for coverage in powerset(n):
            for positive in powerset(n):
                if not positive<=coverage:continue
                for revision_equal in (True,False):
                    for kind in TRUTHS:
                        y=independent_answer(kind,scope,coverage,positive,revision_equal)
                        x=fast_rule(kind,scope,coverage,positive,revision_equal)
                        if x!=UNKNOWN and x!=y:
                            mismatches.append([n,sorted(coverage),sorted(positive),kind,revision_equal])
                        if x==UNKNOWN and y!=UNKNOWN:conservative[kind]+=1
                        checked+=1
                        if y==UNKNOWN:unknown[kind]+=1
    assert checked==968 and not mismatches  # 4 predicates × 2 revisions × sum(3^n, 0..4)
    # Finite declared scope can in special cases prove uniqueness (or its negation)
    # before full coverage; the conservative fast rule does not use this proof.
    return {'comparisons':checked,'unknown':unknown,'mismatches':mismatches,
            'safe_conservative_declines':conservative,'bounded_domain_only':True}


if __name__=='__main__':print(json.dumps(study(),sort_keys=True,indent=2))
