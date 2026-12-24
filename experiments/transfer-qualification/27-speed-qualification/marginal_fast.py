"""Exact factorized comparator for three goals with bounded shared prerequisites.

The old independent quarter-flip prior, charge, fixed order and first-order tie
remain unchanged. Group records by which goal closures contain them. Within a
class only the number of missing records matters: accepting any containing goal
fills the entire class, with identical cost and goal-completion consequences.
Convolve unobserved Bernoulli factors with integer masses, keeping observed bits
fixed; enumerate class *counts* instead of all concrete latent masks.

No cross-task state/cache, learned parameters, or ground-truth outcomes.
"""
from collections.abc import Mapping
from itertools import permutations, product

GOALS = (5, 6, 7)
ORDERS = tuple(permutations(GOALS))
ORDER_BITS = tuple(tuple(1 << (g - 5) for g in o) for o in ORDERS)


def _observed_view(graph, weights, cap, prior, observations):
    # Same validation contract as Study24 marginal_order._observed_view.
    if (len(graph) != 8 or type(cap) is not int or not 1 <= cap <= 8
            or len(weights) != 3 or any(type(w) is not int or w <= 0 for w in weights)
            or len(prior) != 8 or any(type(v) is not bool for v in prior)):
        raise ValueError("invalid bounded planning view")
    masks = []
    for i, parents in enumerate(graph):
        if (not isinstance(parents, (list, tuple)) or len(parents) > i
                or any(type(p) is not int or not 0 <= p < i for p in parents)
                or len(parents) != len(set(parents))):
            raise ValueError("expected unique earlier prerequisite nodes")
        m = 1 << i
        for parent in parents:
            m |= masks[parent]
        masks.append(m)
    scope = masks[5] | masks[6] | masks[7]
    observed = tuple(observations.items() if isinstance(observations, Mapping) else observations)
    if len(observed) not in (0, 2):
        raise ValueError("expected no probes or two distinct observed bits")
    mask = sum((1 << i) for i, bit in enumerate(prior) if bit) & scope
    seen = 0
    for i, bit in observed:
        if type(i) is not int or not 0 <= i < 8 or type(bit) is not bool:
            raise ValueError("invalid observation")
        flag = 1 << i
        if not (flag & scope) or (flag & seen):
            raise ValueError("unscoped or repeated observation")
        seen |= flag
        mask = (mask | flag) if bit else (mask & ~flag)
    return masks, scope, mask, seen


def _class_distribution(cls, estimate, unknown):
    """Integer coefficient for each possible count of initially missing records."""
    fixed_missing=(cls & ~estimate & ~unknown).bit_count()
    pending=cls & unknown
    prior_missing=(pending & ~estimate).bit_count()
    n=pending.bit_count()
    coefficients=[1]
    # Each unseen prior-missing record has P(missing)=3/4; prior-present has 1/4.
    for i in range(n):
        present,absent=(1,3) if i<prior_missing else (3,1)
        coefficients=([coefficients[0]*present]
                +[a*absent+b*present for a,b in zip(coefficients,coefficients[1:])]
                +[coefficients[-1]*absent])
    return tuple((fixed_missing+j,mass) for j,mass in enumerate(coefficients))


def _classes(masks):
    out=[0]*8
    for i in range(8):
        bit=1<<i
        sig=(1 if masks[5]&bit else 0) | (2 if masks[6]&bit else 0) | (4 if masks[7]&bit else 0)
        out[sig]|=bit
    return out


def _ordered_values(costs, cap, weights, gain_factor, write_factor, const_term):
    # When all three goals cannot be completed, no path can reach subset 7.
    # All reconstructions taking the same subset need exactly costs[subset].
    # Only the acceptance sequence can differ; never choose based on outcomes.
    utility_cache=[None]*7
    values=[]
    for x,y,z in ORDER_BITS:
        if costs[x]<=cap:
            if costs[x|y]<=cap:
                selected=x|y
            elif costs[x|z]<=cap:
                selected=x|z
            else:
                selected=x
        elif costs[y]<=cap:
            selected=y|z if costs[y|z]<=cap else y
        else:
            selected=z if costs[z]<=cap else 0
        value=utility_cache[selected]
        if value is None:
            writes=costs[selected]
            # Other goals may already be complete, or completed incidentally,
            # whether or not explicitly accepted in the selected order.
            gain=(weights[0] if costs[selected|1]==writes else 0) + (
                  weights[1] if costs[selected|2]==writes else 0) + (
                  weights[2] if costs[selected|4]==writes else 0)
            value=gain*gain_factor-writes*write_factor-const_term
            utility_cache[selected]=value
        values.append(value)
    return values


def _scores(graph, weights, cap, prior, observations, impute_only, counts):
    if type(impute_only) is not bool:
        raise ValueError("invalid comparator")
    masks,scope,estimate,seen=_observed_view(graph,weights,cap,prior,observations)
    unknown=0 if impute_only else scope&~seen
    n=unknown.bit_count()
    weight_sum=sum(weights)
    den=32*cap*weight_sum*4**n
    const_term=scope.bit_count()*weight_sum*cap
    gain_factor=32*cap
    write_factor=8*weight_sum
    if not unknown:
        # Imputation is a one-state model; no group construction or convolution.
        a,b,c=(m&~estimate for m in masks[5:8])
        total=(a|b|c).bit_count()
        complete=total<=cap
        if complete:
            values=[weight_sum*gain_factor-total*write_factor-const_term]*6
        else:
            costs=(0,a.bit_count(),b.bit_count(),(a|b).bit_count(),c.bit_count(),
                    (a|c).bit_count(),(b|c).bit_count(),total)
            values=_ordered_values(costs,cap,weights,gain_factor,write_factor,const_term)
        if counts is not None:
            counts.update(latent_masks=1,grouped_states=1,equal_affordable_states=int(complete),
                          old_order_outcomes=6,new_order_outcomes=0 if complete else 6)
        return {o:(num,den) for o,num in zip(ORDERS,values)}
    classes=_classes(masks)
    ds=[_class_distribution(cls,estimate,unknown) for cls in classes[1:]]
    totals=[0]*6
    grouped_states=0
    equal_affordable=0
    full_mass=0
    # Position for each class is fixed by goal-incidence mask (1 through 7).
    for ((a,p),(b,q),(c,r),(d,s),(e,t),(f,u),(g,v)) in product(*ds):
        grouped_states+=1
        mass=p*q*r*s*t*u*v
        total=a+b+c+d+e+f+g
        if total<=cap:
            # All orders complete every goal, same writes and exact utility.
            full_mass+=mass*(weight_sum*gain_factor-total*write_factor-const_term)
            equal_affordable+=1
            continue
        costs=(0,a+c+e+g,b+c+f+g,total-d,d+e+f+g,total-b,total-a,total)
        values=_ordered_values(costs,cap,weights,gain_factor,write_factor,const_term)
        for j,value in enumerate(values):
            totals[j]+=mass*value
    if counts is not None:
        counts.update(latent_masks=1 << n,grouped_states=grouped_states,
                      equal_affordable_states=equal_affordable,
                      old_order_outcomes=6*(1 << n),
                      new_order_outcomes=6*(grouped_states-equal_affordable))
    return {o:(num+full_mass,den) for o,num in zip(ORDERS,totals)}


def scores(graph, weights, cap, prior, observations, *, impute_only=False):
    """Exact numerator/denominator per order, not calibrated confidence."""
    return _scores(graph,weights,cap,prior,observations,impute_only,None)


def operation_counts(graph, weights, cap, prior, observations, *, impute_only=False):
    counts={}
    _scores(graph,weights,cap,prior,observations,impute_only,counts)
    return counts


def pick_order(graph, weights, cap, prior, observations):
    rows=scores(graph,weights,cap,prior,observations)
    return max(ORDERS,key=lambda o:rows[o][0])


def pick_imputed(graph, weights, cap, prior, observations):
    rows=scores(graph,weights,cap,prior,observations,impute_only=True)
    return max(ORDERS,key=lambda o:rows[o][0])
