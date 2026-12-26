"""Post-holdout counterexample. Does not tune or qualify the frozen parser."""
import json
from parser import parse
def main():
    clean = 'source mode, scope universal, phase at-capture, oracle label clock duration=37 ms'
    kelvin = clean.replace('clock', 'cloc\u212a')
    cyrillic = clean.replace('clock', 'cloc\u043a')
    cyrillic_scope = clean.replace('scope', 'sco\u0440e')
    expected = {"scope":"universal","subject":"oracle-label-clock","predicate":"duration","phase":"at-capture","value":{"kind":"int","value":37,"unit":"ms"},"negated":False,"mode":"source"}
    results = [{"text":q,"actual":parse(q),"expected":expected if q==clean else None} for q in (clean,kelvin,cyrillic,cyrillic_scope)]
    assert results[0]["actual"] == expected
    assert results[1]["actual"] == expected, "Known failing baseline changed; this diagnostic binds the frozen parser"
    assert results[2]["actual"] is None and results[3]["actual"] is None
    print(json.dumps({"frozen_parser_known_counterexample":True,"rows":results,"qualification":False},ensure_ascii=True,sort_keys=True,indent=2))
if __name__=="__main__":
    main()
