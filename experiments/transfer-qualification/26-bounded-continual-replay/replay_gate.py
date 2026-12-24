"""Offline-only Study 26 calibration gate. No scoring, action, or label inference.

Only utility independently verified for exactly the selected action is a label.
Unverified/unknown/blocked/revoked or absent outcomes must be None, never 0.
The model_sha should bind the complete scorer (including its base and schema).
The source split/orbit checks and actual order scores are owned by the runner.
Freeze and pin the returned sha256 BEFORE evaluating, not after reading labels.
A matching digest detects accidental change; it is not an authenticity proof.
"""
import hashlib
import json
import math
from itertools import permutations

ADAPTERS = ('file', 'sqlite')
ORDERS = tuple(permutations((5, 6, 7)))
GRID = (0., .005, .01, .02, .04, .08, .16, .32)
MIN_SUPPORT = 12
MIN_GAIN = .001
MAX_PANEL = 4096
SCHEMA = 'offline-replay-over-fixed-quarter-marginal-v1'
POLICY = dict(thresholds=list(GRID), comparison='strictly_greater', min_support=MIN_SUPPORT,
              min_gain_per_attempt=MIN_GAIN, max_harms=0, max_missing_overrides=0,
              select='first_admissible_low_to_high')
KEYS = {'id','adapter','margin','candidate','baseline','candidate_u','baseline_u'}


def digest(body):
    return hashlib.sha256(json.dumps(body, sort_keys=True, separators=(',',':'),
                                     allow_nan=False).encode()).hexdigest()


def _sha(s):
    if type(s) is not str or len(s) != 64 or any(c not in '0123456789abcdef' for c in s):
        raise ValueError('invalid scorer digest')
    return s


def _id(x):
    if type(x) is not int or not 0 <= x < (1 << 63):
        raise ValueError('invalid case id')
    return x


def _ids(values):
    out=[]
    for i in values:
        if len(out)==MAX_PANEL:
            raise ValueError('panel too large')
        out.append(_id(i))
    if not out or len(set(out)) != len(out):
        raise ValueError('empty or duplicate case ids')
    return sorted(out)


def _number(x):
    if type(x) not in (int,float) or not -1.7976931348623157e308 <= x <= 1.7976931348623157e308:
        raise ValueError('invalid finite scalar')
    return float(x) if x else 0.


def _order(x):
    if (type(x) not in (tuple,list) or len(x) != 3 or
            any(type(n) is not int for n in x) or tuple(x) not in ORDERS):
        raise ValueError('invalid action order')
    return tuple(x)


def _choice(adapter,margin,candidate,baseline):
    c,b = _order(candidate),_order(baseline)
    m = _number(margin)
    if adapter not in ADAPTERS or m < 0 or (c == b and m != 0):
        raise ValueError('invalid adapter or claimed score advantage')
    return c,b,m


def _utility(x):
    if x is None:
        return None
    u = _number(x)
    if not -1 <= u <= 1:
        raise ValueError('utility outside declared range')
    return u


def _panel(rows, ids):
    seen=set()
    expected=set(ids)
    out=[]
    for r in rows:
        if type(r) is not dict or set(r) != KEYS:
            raise ValueError('invalid paired row')
        i=_id(r['id'])
        if i not in expected or i in seen:
            raise ValueError('unexpected or duplicate case')
        seen.add(i)
        c,b,m=_choice(r['adapter'],r['margin'],r['candidate'],r['baseline'])
        cu,bu=_utility(r['candidate_u']),_utility(r['baseline_u'])
        if c==b and cu!=bu:
            raise ValueError('same action must reference same receipt')
        out.append(dict(id=i,adapter=r['adapter'],margin=m,candidate=c,baseline=b,
                        candidate_u=cu,baseline_u=bu))
    if seen!=expected or {r['adapter'] for r in out}!=set(ADAPTERS):
        raise ValueError('missing allocated cases or adapter')
    return sorted(out,key=lambda r:r['id'])


def _over(r,t):
    return t is not None and r['candidate']!=r['baseline'] and r['margin']>t


def _metrics(rows,t):
    wins=ties=harms=miss=0
    known=[]; lo=[]; hi=[]
    paired=0; abs_g=[];abs_b=[]
    n=len(rows)
    for r in rows:
        override=_over(r,t)
        c,b=r['candidate_u'],r['baseline_u']
        u=c if override else b
        if b is not None and u is not None:
            paired+=1;abs_g.append(u);abs_b.append(b)
        if not override:
            # Decision-rule contrast is identically zero when selecting the same order;
            # an unknown underlying utility still does NOT contribute to paired means.
            continue
        if c is None or b is None:
            miss+=1
            lo.append((c if c is not None else -1.)-(b if b is not None else 1.))
            hi.append((c if c is not None else 1.)-(b if b is not None else -1.))
            continue
        d=c-b
        wins+=int(d>0);ties+=int(d==0);harms+=int(d<0);known.append(d);lo.append(d);hi.append(d)
    over=wins+ties+harms+miss
    return dict(attempts=n,disagreements=sum(r['candidate']!=r['baseline'] for r in rows),
                overrides=over,verified_overrides=over-miss,unresolved_overrides=miss,
                wins=wins,ties=ties,harms=harms,paired=paired,unresolved_pairs=n-paired,
                paired_gate_mean=math.fsum(abs_g)/paired if paired else None,
                paired_baseline_mean=math.fsum(abs_b)/paired if paired else None,
                gain_per_attempt=math.fsum(known)/n if not miss else None,
                gain_bounds=[math.fsum(lo)/n,math.fsum(hi)/n])


def calibrate(rows, *, model_sha, calibration_ids, evaluation_ids):
    """Fit thresholds using only complete allocated calibration rows; use IDs only for eval."""
    _sha(model_sha)
    ca,ev=_ids(calibration_ids),_ids(evaluation_ids)
    if set(ca)&set(ev):
        raise ValueError('calibration/evaluation overlap')
    panel=_panel(rows,ca)
    trace={}; thresholds={}
    for a in ADAPTERS:
        trace[a]=[]
        chosen=None
        ar=[r for r in panel if r['adapter']==a]
        for t in GRID:
            stat=_metrics(ar,t)
            ok=(stat['verified_overrides']>=MIN_SUPPORT and not stat['unresolved_overrides']
                and not stat['harms'] and stat['gain_per_attempt']>MIN_GAIN)
            trace[a].append(dict(threshold=t,admissible=ok,**stat))
            if ok and chosen is None:
                chosen=t
        thresholds[a]=chosen
    body=dict(schema=SCHEMA,policy={**POLICY,'thresholds':list(GRID)},model_sha=model_sha,
              calibration_sha=digest(panel),calibration_ids=ca,evaluation_ids=ev,
              thresholds=thresholds,calibration=trace)
    return {**body,'sha256':digest(body)}


def _verify(freeze,model_sha):
    if type(freeze) is not dict or set(freeze)!={'schema','policy','model_sha','calibration_sha',
            'calibration_ids','evaluation_ids','thresholds','calibration','sha256'}:
        raise ValueError('invalid gate schema')
    if (freeze['model_sha']!=_sha(model_sha) or freeze['schema']!=SCHEMA or freeze['policy']!=POLICY
            or freeze['sha256']!=digest({k:v for k,v in freeze.items() if k!='sha256'})):
        raise ValueError('frozen gate mismatch')


def choose(freeze, *, id,adapter,margin,candidate,baseline,model_sha):
    """Label-free choice on a preallocated eval id. Wrong artifact/panel raises, never acts."""
    _verify(freeze,model_sha)
    if _id(id) not in freeze['evaluation_ids']:
        raise ValueError('not an allocated evaluation case')
    c,b,m=_choice(adapter,margin,candidate,baseline)
    t=freeze['thresholds'][adapter]
    return c if t is not None and m>t else b


def measure(rows,freeze,*,model_sha):
    """Apply the already frozen rule to all attempts and report paired bounded contrasts."""
    _verify(freeze,model_sha)
    panel=_panel(rows,freeze['evaluation_ids'])
    return {a:_metrics([r for r in panel if r['adapter']==a],freeze['thresholds'][a])
            for a in ADAPTERS}
