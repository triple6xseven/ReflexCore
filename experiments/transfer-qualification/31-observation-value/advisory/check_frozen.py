"""Cross-language verification of frozen fitted coefficients; no outcomes opened.

Usage (Python 3.12+ and rustc on PATH):
    python check_frozen.py /path/to/learner/proof
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile


def bits(x):
    return struct.pack('>d', x).hex()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('proof', type=Path)
    p = parser.parse_args().proof
    root = Path(__file__).resolve().parent
    freeze = json.loads((p/'freeze.json').read_text())
    def checked(name):
        raw = (p/(name+'.json')).read_bytes()
        if hashlib.sha256(raw).hexdigest() != freeze[name]:
            raise ValueError(f'not frozen: {name}')
        return json.loads(raw)
    models, blind, choices = (checked(n) for n in ('models', 'blind', 'decisions'))
    if set(models) != {'file', 'sql'} or set(blind) != set(models) or set(choices) != set(models):
        raise ValueError('incomplete adapter panel')
    out = {}
    with tempfile.TemporaryDirectory() as tmp:
        lib = Path(tmp)/'libadvisory.rlib'
        exe = Path(tmp)/'parity'
        rust = os.environ.get('RUSTC', 'rustc')
        for flags in [
            ['--crate-type=rlib', '--crate-name=advisory', str(root/'advisory.rs'), '-o', str(lib)],
            [str(root/'parity.rs'), '--extern', 'advisory='+str(lib), '-o', str(exe)]
        ]:
            subprocess.run([rust, '--edition=2021', '-O', '-Dwarnings', *flags], check=True)
        for domain in ('file','sql'):
            m = models[domain]['warm_conservative']
            if m['margin'] is None:
                raise ValueError('frozen profile has disabled margin; no scored case parity possible')
            if len(m['w0']) != 13 or len(m['w1']) != 13:
                raise ValueError('wrong frozen dimensionality')
            payload = [' '.join(bits(v) for v in m['w0']+m['w1']+[m['residual'], m['margin']])]
            pred = {r['id']: r for r in choices[domain]}
            if len(pred) != len(choices[domain]) or len(pred) != 128 or set(pred)!=set(r['id'] for r in blind[domain]) or len(blind[domain]) != len(pred):
                raise ValueError('missing or duplicate frozen seeds')
            positive = 0
            for r in blind[domain]:
                if type(r['admissible']) != bool or len(r['features']) != 8:
                    raise ValueError('invalid blind row')
                d = pred[r['id']]
                positive += d['choices']['warm_conservative']
                payload.append(' '.join([str(int(r['admissible'])), *map(bits,r['features']),
                                         *map(bits,d['warm_predictions']),str(int(d['choices']['warm_conservative']))]))
            res = subprocess.run([exe, domain], text=True, input='\n'.join(payload)+'\n',
                                 capture_output=True, check=True)
            n, yes = map(int,res.stdout.split())
            if (n, yes) != (len(pred), positive): raise ValueError('unmatched verified outcomes')
            out[domain] = {'frozen_cases':n,'exact_f64_head_outputs':2*n,'choices_matched':n,'would_observe':yes}
    print(json.dumps(out, indent=2, sort_keys=True))


if __name__ == '__main__':
    main()
