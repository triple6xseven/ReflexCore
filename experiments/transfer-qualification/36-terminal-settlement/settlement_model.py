"""Predict independent terminal settlement *conditional on all local facts T*.

No class is synthesized for skipped verification. Upstream must bind each
training row to an actual terminal verifier receipt for an all-T route;
{case, route, outcome} alone cannot prove its provenance. T/F/U respectively
mean verified completion, definitive noncompletion and unknown. Predictions
are not confirmation, and never authorize an action.

The learner consumes predecision descriptors of the selected route only,
without split/domain/identifier/seed, terminal artifacts, or other routes'
contents. Fact descriptors are aggregated without regard to query order.
Single full-batch gradient update per epoch, using every supplied row,
with identical optimizer and budget for warm and scratch target adaptation.
Repeating a row repeats its weight: acquisition must not duplicate a receipt.
Empirical control backs off route-hint within coherence, then coherence, then
global; child counts are subtracted before estimating each parent prior.
"""
from collections import Counter
import math

LABELS = ("T", "F", "U")
FEATURE_NAMES = (
    "bias", "coherence_center", "coherence_extreme",
    "route_hint_center", "route_hint_extreme", "mean_fact_hint_center",
    "fraction_middle_fact_hint", "mean_fact_cost_center",
    "fraction_kind0", "fraction_kind1",
    "coherence_by_route_hint", "coherence_by_mean_fact_hint",
)
DIM = len(FEATURE_NAMES)
FEATURE_SCHEMA = "study36-terminal-route-v1"
SCHEMA = "study36-terminal-softmax-v1"
EMPIRICAL_SCHEMA = "study36-terminal-frequency-v1"
RATE = 0.4
L2 = 0.005
STRENGTH = 6.0


def _integer(v, low, high, name):
    if type(v) is not int or not low <= v <= high:
        raise ValueError(f"{name} must be an integer in [{low},{high}]")
    return v


def _field(d, k):
    if not isinstance(d, dict) or k not in d:
        raise ValueError(f"missing field {k}")
    return d[k]


def _flag(v):
    if type(v) is not bool:
        raise ValueError("blind must be boolean")
    return v


def _descriptor(case, route):
    routes = _field(case, "routes")
    if not isinstance(routes, (list, tuple)) or len(routes) != 2:
        raise ValueError("expected two routes")
    r = routes[_integer(route, 0, 1, "route")]
    c = _integer(_field(r, "coherence"), 0, 2, "coherence")
    h = _integer(_field(r, "hint"), 0, 2, "route hint")
    fs = _field(r, "facts")
    if not isinstance(fs, (list, tuple)) or len(fs) not in (2, 3):
        raise ValueError("expected two or three facts")
    values = tuple((
        _integer(_field(f, "kind"), 0, 2, "kind"),
        _integer(_field(f, "hint"), 0, 2, "fact hint"),
        _integer(_field(f, "cost"), 1, 2, "fact cost"),
    ) for f in fs)
    if len({k for k, _, _ in values}) != len(values):
        raise ValueError("fact kinds must be distinct")
    return c, h, values


def features(case, route, blind=False):
    c, h, fs = _descriptor(case, route)
    blind = _flag(blind)
    n = len(fs)
    x = float(0 if blind else c - 1)
    z = float(h - 1)
    u = sum(v - 1 for _, v, _ in fs) / n
    return (1.0, x, x*x, z, z*z, u, sum(v == 1 for _, v, _ in fs)/n,
            sum(2 * v - 3 for _, _, v in fs)/n, sum(k == 0 for k, _, _ in fs)/n,
            sum(k == 1 for k, _, _ in fs)/n, x*z, x*u)


def _rows(samples):
    for sample in samples:
        y = _field(sample, "outcome")
        if type(y) is not str or y not in LABELS:
            raise ValueError("expected an observed terminal T/F/U outcome")
        yield _field(sample, "case"), _field(sample, "route"), LABELS.index(y)


def _probs(weights, x):
    scores = [sum(w*a for w, a in zip(row, x)) for row in weights]
    if not all(map(math.isfinite, scores)):
        raise ValueError("nonfinite model logits")
    m = max(scores)
    e = [math.exp(s - m) for s in scores]
    total = sum(e)
    return tuple(v/total for v in e)


def _validate_model(m):
    if (not isinstance(m, dict) or m.get("schema") != SCHEMA or
            m.get("feature_schema") != FEATURE_SCHEMA or m.get("labels") != list(LABELS)):
        raise ValueError("incompatible terminal model")
    blind = _flag(_field(m, "blind"))
    w = _field(m, "weights")
    if (not isinstance(w, list) or len(w) != 3 or
            any(not isinstance(row, list) or len(row) != DIM for row in w)):
        raise ValueError("invalid weight shape")
    for row in w:
        for v in row:
            if type(v) not in (int, float) or not abs(v) <= 1e100:
                raise ValueError("invalid numeric weight")
    return w, blind


def fit(samples, epochs=40, initial=None, blind=False):
    blind = _flag(blind)
    _integer(epochs, 0, 500, "epochs")
    if initial is None:
        w = [[0.0] * DIM for _ in LABELS]
    else:
        source_weights, mask = _validate_model(initial)
        if mask != blind:
            raise ValueError("incompatible blind and full feature modes")
        w = [list(map(float, row)) for row in source_weights]
    grouped = Counter((features(c, r, blind), y) for c, r, y in _rows(samples))
    n = sum(grouped.values())
    if not n:
        raise ValueError("no observed terminal receipts")
    groups = sorted(grouped.items())
    for _ in range(epochs):
        grad = [[0.0] * DIM for _ in LABELS]
        for (x, y), mult in groups:
            p = _probs(w, x)
            for k, prob in enumerate(p):
                d = (prob - int(k == y)) * mult
                for j, a in enumerate(x):
                    grad[k][j] += d * a
        for k, row in enumerate(w):
            for j, v in enumerate(row):
                row[j] = v - RATE * (grad[k][j] / n + (L2*v if j else 0.0))
    return {"schema":SCHEMA, "feature_schema":FEATURE_SCHEMA, "labels":list(LABELS),
            "blind":blind, "weights":w, "training":{"samples":n,
            "gradient_updates":epochs,"sample_presentations":epochs*n}}


def predict(model, case, route):
    w, blind = _validate_model(model)
    return _probs(w, features(case, route, blind))


def empirical_fit(samples):
    counts = [[[0,0,0] for _ in range(3)] for _ in range(3)]
    for case, route, y in _rows(samples):
        c, h, _ = _descriptor(case, route)
        counts[c][h][y] += 1
    if not any(n for group in counts for row in group for n in row):
        raise ValueError("no observed terminal receipts")
    return {"schema":EMPIRICAL_SCHEMA,"labels":list(LABELS),"counts":counts}


def empirical_predict(model, case, route):
    c, h, _ = _descriptor(case, route)
    if (not isinstance(model, dict) or model.get("schema") != EMPIRICAL_SCHEMA
            or model.get("labels") != list(LABELS)):
        raise ValueError("incompatible empirical terminal model")
    cs = _field(model,"counts")
    if (not isinstance(cs,list) or len(cs)!=3 or any(not isinstance(g,list)
            or len(g)!=3 or any(not isinstance(row,list) or len(row)!=3
            or any(type(v) is not int or not 0<=v<=2**53-1 for v in row)
            for row in g) for g in cs)):
        raise ValueError("invalid counts")
    outside = [sum(cs[i][j][k] for i in range(3) if i!=c for j in range(3)) for k in range(3)]
    sibling = [sum(cs[c][j][k] for j in range(3) if j!=h) for k in range(3)]
    p = [(v+1)/(sum(outside)+3) for v in outside]
    for part in (sibling, cs[c][h]):
        p = [(v+STRENGTH*p[k])/(sum(part)+STRENGTH) for k,v in enumerate(part)]
    return tuple(p)
