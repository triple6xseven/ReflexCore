"""Small deterministic shared scorer for an isolated experiment only.

13 predecision features, one scalar verified utility label, 8 tanh hidden
units and a linear readout. No IO, IDs, services, model activation or holdouts.
"""
from __future__ import annotations

import math
import random

INPUTS = 13
HIDDEN = 8
LEARNING_RATE = 0.03
MAX_SAMPLES = 40 * 48 * 6  # frozen study maximum source update count
MAX_EPOCHS = 256
SCHEMA = "shared-utility-mlp-13x8x1-v1"
SHUFFLE_SEED_XOR = 0xD147_A43C_2B6D_5891


def _finite(value):
    if type(value) not in (float, int):
        return False
    try:
        return math.isfinite(value)
    except OverflowError:
        return False


def _features(values):
    if (not isinstance(values, (list, tuple)) or len(values) != INPUTS
            or any(not _finite(v) or not 0 <= v <= 1 for v in values)):
        raise ValueError("features must be exactly thirteen normalized finite numbers")
    return [float(v) for v in values]


def _seed(seed):
    if type(seed) is not int or not 0 <= seed < 2**64:
        raise ValueError("seed must be an unsigned 64-bit integer")
    return seed


def _fresh(seed):
    # Fixed Xavier-like initialization. A distinct RNG owns the training order.
    rng = random.Random(_seed(seed))
    input_bound = math.sqrt(6.0 / (INPUTS + HIDDEN))
    output_bound = math.sqrt(6.0 / (HIDDEN + 1))
    return {
        "schema": SCHEMA,
        "input_weights": [[rng.uniform(-input_bound,input_bound) for _ in range(INPUTS)]
                          for _ in range(HIDDEN)],
        "hidden_bias": [0.0]*HIDDEN,
        "output_weights": [rng.uniform(-output_bound,output_bound) for _ in range(HIDDEN)],
        "output_bias": 0.0,
    }


def _vector(values, length):
    if (not isinstance(values,list) or len(values)!=length
            or any(not _finite(v) for v in values)):
        raise ValueError("invalid model vector")
    return [float(v) for v in values]


def _copy_model(model):
    if (not isinstance(model,dict) or set(model)!={
            "schema","input_weights","hidden_bias","output_weights","output_bias"}
            or model["schema"]!=SCHEMA):
        raise ValueError("incompatible model schema")
    matrix=model["input_weights"]
    if not isinstance(matrix,list) or len(matrix)!=HIDDEN or not _finite(model["output_bias"]):
        raise ValueError("invalid model shape or bias")
    return {
        "schema":SCHEMA,
        "input_weights":[_vector(r,INPUTS) for r in matrix],
        "hidden_bias":_vector(model["hidden_bias"],HIDDEN),
        "output_weights":_vector(model["output_weights"],HIDDEN),
        "output_bias":float(model["output_bias"]),
    }


def _forward(model,x):
    try:
        h=[math.tanh(math.fsum(w*v for w,v in zip(row,x))+b)
           for row,b in zip(model["input_weights"],model["hidden_bias"])]
        y=math.fsum(w*v for w,v in zip(model["output_weights"],h))+model["output_bias"]
    except (OverflowError, ValueError) as err:
        raise ValueError("nonfinite model forward") from err
    if not math.isfinite(y) or any(not math.isfinite(v) for v in h):
        raise ValueError("nonfinite model forward")
    return h,y


def predict(model,features):
    """Finite scalar prediction, explicitly linear (unclipped)."""
    return _forward(_copy_model(model),_features(features))[1]


def _sample_orders(size,seed,epochs):
    # Crucial: initialization never consumes this RNG, so identical target
    # rows/seed/epochs ⇒ identical SGD order for scratch and adapted arms.
    rng=random.Random(_seed(seed)^SHUFFLE_SEED_XOR)
    for _ in range(epochs):
        order=list(range(size))
        rng.shuffle(order)
        yield order


def _step(model,x,label):
    h,y=_forward(model,x)
    delta=2.0*(y-label)   # d squared error / d linear output
    # Compute hidden errors from **pre-update** readout weights. Both layers
    # use the same forward pass and the same scalar residual.
    hidden_delta=[(1.0-v*v)*w*delta for v,w in zip(h,model["output_weights"])]
    for j in range(HIDDEN):
        model["output_weights"][j] -= LEARNING_RATE*delta*h[j]
        model["hidden_bias"][j] -= LEARNING_RATE*hidden_delta[j]
        for i in range(INPUTS):
            model["input_weights"][j][i] -= LEARNING_RATE*hidden_delta[j]*x[i]
    model["output_bias"] -= LEARNING_RATE*delta
    if (not _finite(model["output_bias"])
            or any(not _finite(v) for v in model["hidden_bias"]+model["output_weights"])
            or any(not _finite(v) for row in model["input_weights"] for v in row)):
        raise ValueError("nonfinite parameters during fit")


def fit(rows,seed,initial=None,epochs=20):
    """Fit a fresh clone only, to caller-provided verified selected labels.

    No sample is generated, no holdout queried and no label reconstructed.
    The caller owns receipt admission and the frozen split. Same ordered rows,
    shuffle seed and epochs imply exact same target SGD steps in both arms.
    """
    _seed(seed)
    if type(epochs) is not int or not 1<=epochs<=MAX_EPOCHS:
        raise ValueError("invalid bounded epoch count")
    if not isinstance(rows,list) or not 1<=len(rows)<=MAX_SAMPLES:
        raise ValueError("invalid bounded nonempty sample list")
    samples=[]
    for row in rows:
        if (not isinstance(row,dict) or set(row)!={"features","label"}
                or not _finite(row["label"]) or not -1<=row["label"]<=1):
            raise ValueError("row must contain features and a finite utility in [-1,1]")
        samples.append((_features(row["features"]),float(row["label"])))
    candidate=_fresh(seed) if initial is None else _copy_model(initial)
    for order in _sample_orders(len(samples),seed,epochs):
        for i in order:
            _step(candidate,*samples[i])
    return candidate
