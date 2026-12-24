"""Study 35: conditional next-query witness model, standard library only.

This component describes P(T/F/U | route hint, query descriptor, admitted T
history). Prior is the *set* of independently observed T fact indices on the
same route; this module validates indexing, not the independent receipts. The
caller must enforce query/receipt provenance before constructing a sample. U
is a witnessed unknown outcome, not a surrogate for a skipped/unmade query.
Nothing is inferred from unqueried facts, identifiers, domain, or split.

The 3-way softmax has len(FEATURE_NAMES) coefficients per class. Features are
bounded, with fixed order below. Categorical interactions are one-hot; cost
(1,2) and hints (0,1,2) in history means are centered to (-1,1) and (-1,0,1).
Use a deterministic full-batch weighted gradient step each epoch (learning
rate 0.45, L2 0.005 on nonintercept coefficients). Identical feature rows
aggregate counts, in sorted feature order; repeated *observed* queries retain
their sample weight. Warm vs scratch must use the exact same target rows and
`epochs`: each has exactly `epochs` target gradient updates, each using every
target row, with the same step, L2, features, and objective. Source training
has its own budget. No model selection or calibration occurs here.

Empirical comparator: smoothed 3-way conditional frequency table using only
the supplied admitted sample rows. Nested contexts back off from exact history
kinds/hints, to history kinds, count bucket, any preceding T, route/question
context, and query/global marginals. Sibling/complement counts are used to
form backoff priors (subtract matching child from each ancestor, so the same
receipt is not counted once per nested level). Each level has six inherited
prior pseudo-counts; the global complement has one per class. An unseen
two-preceding context inherits its nearest supported parent, not a label.
"""

from collections import defaultdict
import json
import math

LABELS = ("T", "F", "U")
LEARNING_RATE = 0.45
L2 = 0.005
DEFAULT_EPOCHS = 48
MAX_EPOCHS = 500
EMPIRICAL_STRENGTH = 6.0
MODEL_SCHEMA = "study35-conditional-softmax-v1"
EMPIRICAL_SCHEMA = "study35-conditional-table-v1"

FEATURE_NAMES = (
    ("bias",)
    + tuple(f"query_kind[{k}]" for k in range(3))
    + tuple(f"query_hint[{h}]" for h in range(3))
    + ("query_cost_centered",)
    + tuple(f"route_hint[{h}]" for h in range(3))
    + tuple(f"query_kind[{k}]*query_hint[{h}]" for k in range(3) for h in range(3))
    + tuple(f"route_hint[{r}]*query_hint[{h}]" for r in range(3) for h in range(3))
    + tuple(f"query_kind[{k}]*query_cost_centered" for k in range(3))
    + tuple(f"prior_count_bucket[{i}]" for i in range(3))  # 0, 1, >=2
    + tuple(f"prior_kind_present[{k}]" for k in range(3))
    + tuple(f"prior_kind_mean_hint_centered[{k}]" for k in range(3))
    + tuple(f"query_kind[{q}]*prior_kind_present[{k}]" for q in range(3) for k in range(3))
    + (
        "prior_mean_hint_centered",
        "prior_mean_hint_centered*query_hint_centered",
        "prior_mean_hint_centered*route_hint_centered",
    )
)
DIM = len(FEATURE_NAMES)


def _index(value, count, name):
    # bool is an int subclass, but is not a valid JSON integer index here.
    if type(value) is not int or not 0 <= value < count:
        raise ValueError(f"invalid {name}: expected integer in [0,{count})")
    return value


def _choice(value, lo, hi, name):
    if type(value) is not int or not lo <= value <= hi:
        raise ValueError(f"invalid {name}: expected integer in [{lo},{hi}]")
    return value


def _mapping(obj, name):
    if not isinstance(obj, dict):
        raise ValueError(f"invalid {name}: expected dictionary")
    return obj


def _read(mapping, key):
    try:
        return mapping[key]
    except KeyError:
        raise ValueError(f"missing {key}") from None


def _sequence(value, name):
    if not isinstance(value, (list, tuple)):
        raise ValueError(f"invalid {name}: expected list or tuple")
    return value


def _descriptor(fact):
    fact = _mapping(fact, "fact descriptor")
    return (
        _choice(_read(fact, "kind"), 0, 2, "fact kind"),
        _choice(_read(fact, "hint"), 0, 2, "fact hint"),
        _choice(_read(fact, "cost"), 1, 2, "fact cost"),
    )


def _context(case, route, fact, prior):
    routes = _sequence(_read(_mapping(case, "case"), "routes"), "routes")
    if len(routes) != 2:
        raise ValueError("a case must have exactly two routes")
    route = _mapping(routes[_index(route, len(routes), "route index")], "route")
    route_hint = _choice(_read(route, "hint"), 0, 2, "route hint")
    facts = _sequence(_read(route, "facts"), "facts")
    fact = _index(fact, len(facts), "fact index")
    kind, hint, cost = _descriptor(facts[fact])
    seen = {fact}
    history = []
    for i in _sequence(prior, "prior"):
        _index(i, len(facts), "prior index")
        if i in seen:
            raise ValueError("prior repeats a fact or contains the query itself")
        seen.add(i)
        k, h, _ = _descriptor(facts[i])
        history.append((k, h))
    # Only preceding T evidence, never future facts or order-specific fact IDs.
    history.sort()
    return kind, hint, cost, route_hint, tuple(history)


def features(case, route, fact, prior):
    kind, hint, cost, route_hint, history = _context(case, route, fact, prior)
    centered_cost = 2 * cost - 3
    count = len(history)
    counts = [0, 0, 0]
    sums = [0, 0, 0]
    for k, h in history:
        counts[k] += 1
        sums[k] += h - 1
    mask = tuple(int(n > 0) for n in counts)
    means = tuple(s / n if n else 0.0 for s, n in zip(sums, counts))
    overall = sum(sums) / count if count else 0.0
    return (
        (1,)
        + tuple(int(kind == k) for k in range(3))
        + tuple(int(hint == h) for h in range(3))
        + (centered_cost,)
        + tuple(int(route_hint == h) for h in range(3))
        + tuple(int(kind == k and hint == h) for k in range(3) for h in range(3))
        + tuple(int(route_hint == r and hint == h) for r in range(3) for h in range(3))
        + tuple(int(kind == k) * centered_cost for k in range(3))
        + tuple(int(min(count, 2) == i) for i in range(3))
        + mask
        + means
        + tuple(int(kind == q) * mask[k] for q in range(3) for k in range(3))
        + (overall, overall * (hint - 1), overall * (route_hint - 1))
    )


def _admitted_rows(samples):
    # Labels and provenance are distinct: a label must be present and valid;
    # the caller supplies actual observed queries only. Fail closed on held-out
    # rows (split metadata is a fit-time guard, never a predictor feature).
    for row in samples:
        row = _mapping(row, "sample")
        case = _mapping(_read(row, "case"), "case")
        if _read(case, "split") not in ("train", "adapt"):
            raise ValueError("model fit accepts training/adaptation samples only")
        outcome = _read(row, "outcome")
        if type(outcome) is not str or outcome not in LABELS:
            raise ValueError("outcome must be an actually observed T, F or U")
        yield case, _read(row, "route"), _read(row, "fact"), _read(row, "prior"), LABELS.index(outcome)


def _softmax(scores):
    offset = max(scores)
    values = tuple(math.exp(s - offset) for s in scores)
    total = sum(values)
    return tuple(v / total for v in values)


def _check_weights(model):
    model = _mapping(model, "model")
    if model.get("schema") != MODEL_SCHEMA or model.get("labels") != list(LABELS) or model.get("features") != list(FEATURE_NAMES):
        raise ValueError("incompatible softmax model schema")
    weights = _sequence(_read(model, "weights"), "weights")
    if len(weights) != 3:
        raise ValueError("expected one weight vector per class")
    for row in weights:
        if len(_sequence(row, "weight vector")) != DIM:
            raise ValueError("incompatible softmax feature dimension")
        # Bounds prevent overflow/degenerate runtime artifacts. Trained models
        # should stay very far from this limit; if not, reject rather than clip.
        if any(type(w) not in (float, int) or abs(w) > 128 or not math.isfinite(w) for w in row):
            raise ValueError("nonfinite or unbounded model weight")
    return weights


def _sparse(vector):
    return tuple((i, v) for i, v in enumerate(vector) if v)


def _proba(weights, sparse):
    return _softmax(tuple(sum(row[i] * v for i, v in sparse) for row in weights))


def fit(samples, initial=None, epochs=DEFAULT_EPOCHS):
    """Return JSON-serializable weights; never mutate samples/initial artifact."""
    _index(epochs, MAX_EPOCHS + 1, "epochs")
    groups = defaultdict(lambda: [0, 0, 0])
    total = 0
    for case, route, fact, prior, label in _admitted_rows(samples):
        groups[features(case, route, fact, prior)][label] += 1
        total += 1
    if not total:
        raise ValueError("no observed training samples")
    weights = [list(row) for row in _check_weights(initial)] if initial is not None else [[0.0] * DIM for _ in LABELS]
    # Frequency compression preserves the objective exactly; grouping is never
    # outcome-based sampling. Sort on features to make row permutations inert.
    data = [(_sparse(vector), tuple(counts), sum(counts)) for vector, counts in sorted(groups.items())]
    step = LEARNING_RATE / total
    shrink = 1.0 - LEARNING_RATE * L2
    for _ in range(epochs):
        grad = [[0.0] * DIM for _ in LABELS]
        for sparse, counts, n in data:
            probs = _proba(weights, sparse)
            for k, row in enumerate(grad):
                delta = n * probs[k] - counts[k]
                for i, v in sparse:
                    row[i] += delta * v
        for w, g in zip(weights, grad):
            w[0] -= step * g[0]
            for i in range(1, DIM):
                w[i] = shrink * w[i] - step * g[i]
    artifact = {
        "schema": MODEL_SCHEMA,
        "labels": list(LABELS),
        "features": list(FEATURE_NAMES),
        "weights": weights,
        "training": {
            "rows": total,
            "distinct_feature_rows": len(data),
            "gradient_updates": epochs,
            "sample_presentations": total * epochs,
            "learning_rate": LEARNING_RATE,
            "l2_nonintercept": L2,
            "warm_start": initial is not None,
        },
    }
    _check_weights(artifact)
    return artifact


def predict_proba(model, case, route, fact, prior):
    return _proba(_check_weights(model), _sparse(features(case, route, fact, prior)))


def predict(model, case, route, fact, prior):
    """Probability of the next witness being T, with U distinct from F."""
    return predict_proba(model, case, route, fact, prior)[0]


def _keys(case, route, fact, prior):
    kind, hint, cost, route_hint, history = _context(case, route, fact, prior)
    # Name levels because they are statistical contexts, not full case IDs.
    # JSON array encoding has no ambiguous delimiters and is portable.
    base = (kind, hint, cost, route_hint)
    coarse = (*base, int(bool(history)))
    count = (*coarse, min(len(history), 2))
    kinds = tuple(k for k, _ in history)
    levels = (
        ("global",),
        ("query", kind, hint),
        ("query_cost", kind, hint, cost),
        ("route_query", *base),
        ("any_prior", *coarse),
        ("prior_count", *count),
        ("prior_kinds", *count, kinds),
        ("prior_exact", *count, history),
    )
    return tuple(json.dumps(level, separators=(",", ":")) for level in levels)


def empirical_fit(samples):
    counts = defaultdict(lambda: [0, 0, 0])
    total = 0
    for case, route, fact, prior, label in _admitted_rows(samples):
        for key in _keys(case, route, fact, prior):
            counts[key][label] += 1
        total += 1
    if not total:
        raise ValueError("no observed training samples")
    return {
        "schema": EMPIRICAL_SCHEMA,
        "labels": list(LABELS),
        "strength": EMPIRICAL_STRENGTH,
        "rows": total,
        "counts": dict(sorted(counts.items())),
    }


def empirical_predict_proba(model, case, route, fact, prior):
    model = _mapping(model, "empirical model")
    if model.get("schema") != EMPIRICAL_SCHEMA or model.get("labels") != list(LABELS) or model.get("strength") != EMPIRICAL_STRENGTH:
        raise ValueError("incompatible empirical model schema")
    counts = _mapping(_read(model, "counts"), "frequency table")
    path = []
    missing = False
    for key in _keys(case, route, fact, prior):
        if key not in counts:
            if not path:
                raise ValueError("missing global frequencies")
            missing = True
            continue
        if missing:
            raise ValueError("frequency table has an orphaned child")
        row = _sequence(counts[key], "frequency row")
        if len(row) != 3 or any(type(n) is not int or n < 0 for n in row):
            raise ValueError("invalid frequency row")
        if not sum(row):
            raise ValueError("empty frequency row")
        if path and any(n > parent for n, parent in zip(row, path[-1])):
            raise ValueError("child frequency exceeds parent frequency")
        path.append(row)

    probs = (1.0 / 3.0,) * 3
    # Each observed row is in at most one ring in this path. This avoids
    # converting one matching observation into several apparent observations
    # solely because the keys are nested. The deepest observed row is retained.
    for level, (row, child) in enumerate(zip(path, path[1:] + [(0, 0, 0)])):
        residual = tuple(n - c for n, c in zip(row, child))
        total = sum(residual)
        if not total:
            continue
        strength = 3 if level == 0 else int(EMPIRICAL_STRENGTH)
        denominator = total + strength
        mixing = strength / denominator
        probs = tuple(n / denominator + mixing * p for n, p in zip(residual, probs))
    return probs


def empirical_predict(model, case, route, fact, prior):
    return empirical_predict_proba(model, case, route, fact, prior)[0]
