"""Pure offline comparison to the archived 13-input feature ABI (no effects)."""
from importlib.util import spec_from_file_location,module_from_spec
import json,pathlib,sys
import residual_ranker as m

def load(name,p):
    spec=spec_from_file_location(name,p);out=module_from_spec(spec);spec.loader.exec_module(out);return out
def main(studies):
    studies=pathlib.Path(studies).resolve()
    sys.path.insert(0,str(studies/'16-goal-order-transfer'))
    e=load('original16',studies/'16-goal-order-transfer'/'experiment.py')
    p24=load('challenge24',studies/'24-reused-observation-challenge'/'panel24.py')
    cases,_=p24.build(studies);cases+=p24.ordinary_control(studies)
    checks=0;ext_changes=0
    for c in cases:
        for mode in ('stale','reuse'):
            old=c['old'];obs=tuple((i,c['expected'][i]==c['initial'][i]) for i in p24.probe_indices(c)) if mode=='reuse' else ()
            mix=old.copy()
            for i,b in obs:mix[i]=b
            for order in e.ORDERS:
                v=m.features(c['graph'],c['weights'],c['cap'],old,obs,order)
                assert v[:13]==tuple(e.features(c,order,mix))
                ext_changes+=int(any(v[13:]));checks+=1
    return {'cases':len(cases),'exact_prior_feature_checks':checks,'nonzero_observation_extension':ext_changes,'effect_executions':0}
if __name__=='__main__':print(json.dumps(main(sys.argv[1]),sort_keys=True,indent=2))
