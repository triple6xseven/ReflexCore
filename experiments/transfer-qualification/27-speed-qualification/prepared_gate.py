"""One-time verified calibration artifact, immutable decision view (offline only).

The caller must supply a trusted external freeze pin from the calibration phase.
The preparation boundary snapshots a bounded JSON object after validation;
subsequent label-free calls never consult the mutable caller's artifact.
This is not an authorization or adversarial in-process security boundary.
"""
from dataclasses import dataclass
import json
import replay_gate as original

@dataclass(frozen=True, slots=True)
class PreparedGate:
    _model_sha: str
    _pin: str
    _eval: frozenset
    _thresholds: tuple

    @classmethod
    def prepare(cls,freeze,*,model_sha,expected_pin):
        original._sha(expected_pin)
        # Input is a generated JSON envelope, not arbitrary objects. Copy
        # through JSON to bind the verification and retained immutable view
        # to exactly one artifact. Bound encoded size before decoding.
        if type(freeze) is not dict:
            raise ValueError('invalid gate schema')
        raw=json.dumps(freeze,sort_keys=True,separators=(',',':'),allow_nan=False)
        if len(raw)>1024*1024:
            raise ValueError('gate artifact too large')
        view=json.loads(raw)
        original._verify(view,model_sha)
        if view['sha256']!=expected_pin:
            raise ValueError('external freeze pin mismatch')
        ca,ev=original._ids(view['calibration_ids']),original._ids(view['evaluation_ids'])
        if ca!=view['calibration_ids'] or ev!=view['evaluation_ids'] or set(ca)&set(ev):
            raise ValueError('invalid frozen allocations')
        thresholds=view['thresholds']
        if type(thresholds) is not dict or set(thresholds)!=set(original.ADAPTERS):
            raise ValueError('invalid thresholds')
        values=tuple(thresholds[a] for a in original.ADAPTERS)
        if any(t is not None and (type(t) not in (int,float) or t not in original.GRID) for t in values):
            raise ValueError('invalid threshold grid')
        return cls(model_sha,expected_pin,frozenset(ev),values)

    def choose(self,*,id,adapter,margin,candidate,baseline:object,model_sha):
        # Match verified baseline's validation order for per-call input.
        if type(model_sha) is not str or model_sha!=self._model_sha:
            raise ValueError('wrong scorer')
        if original._id(id) not in self._eval:
            raise ValueError('not an allocated evaluation case')
        c,b,m=original._choice(adapter,margin,candidate,baseline)
        t=self._thresholds[0 if adapter=='file' else 1]
        return c if t is not None and m>t else b

    def choose_lazy(self,*,id,adapter,baseline,model_sha,candidate_scores):
        """Execution-only path. With a disabled threshold, no candidate is scored.

        The trusted caller still validates environment/observations and fixed
        baseline independently. Diagnostics must use the eager path. An unused
        candidate callback has no required output and must have no side effects.
        """
        if type(model_sha) is not str or model_sha!=self._model_sha:
            raise ValueError('wrong scorer')
        if original._id(id) not in self._eval or adapter not in original.ADAPTERS:
            raise ValueError('invalid case or adapter')
        b=original._order(baseline)
        t=self._thresholds[0 if adapter=='file' else 1]
        if t is None:
            return b
        c,margin=candidate_scores()
        return self.choose(id=id,adapter=adapter,margin=margin,candidate=c,baseline=b,model_sha=model_sha)
