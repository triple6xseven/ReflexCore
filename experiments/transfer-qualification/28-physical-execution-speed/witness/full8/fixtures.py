"""Load exact independent witness and owned fixture producers from prior studies."""
import hashlib
import importlib.util
from pathlib import Path
import sys
import types
import witness_fast

def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module);return module

def setup(studies):
    s=Path(studies).resolve()
    sys.path.insert(0,str(s/'16-goal-order-transfer'))
    try:
        e=load('w28_e16',s/'16-goal-order-transfer'/'experiment.py')
    finally:
        sys.path.pop(0)
    old=load('w28_integrity',s/'24-reused-observation-challenge'/'integrity.py')
    session=load('w28_session',s/'24-reused-observation-challenge'/'session24.py')
    new=types.SimpleNamespace(**{**vars(old),'pairs':witness_fast.bind(old)})
    return s,e,session,old,new

def cohort(s):
    panel=load('w28_panel26',next(s.glob('26-*'))/'panel26.py')
    cases,_=panel.build(s)
    # First 16 per each of the six declared roles: first fault block
    # per role. No results/readback used to select the cohort.
    selected=[c for c in cases if c['ordinal']<16]
    assert len(selected)==96
    return selected
