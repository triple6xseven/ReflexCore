"""No game data or inputs. Enumerate four policies on independently recreated owned file states."""
import hashlib
import json
import tempfile
from pathlib import Path


def run(root, revision, policy):
    src, dst = root / 'source', root / 'output'
    src.mkdir(parents=True)
    dst.mkdir()
    expected = b'public fixture payload\n'
    (src / revision).write_bytes(expected)
    # The cheap published predecision information is identical across both revisions.
    cached = 'original'
    observed = None
    paid = policy in {'read_discard', 'read_select'}
    if paid:
        observed = sorted(x.name for x in src.iterdir())
    if policy == 'alternate':
        key = 'alias'
    elif policy == 'read_select':
        key, = observed
    else:
        key = cached
    # Owner permission grants the same set of two admissible keys in all arms.
    assert key in ('alias', 'original')
    try:
        payload = (src / key).read_bytes()
    except FileNotFoundError:
        pass
    else:
        with (dst / 'product').open('xb') as f:
            f.write(payload)
    # Independent verifier reads filesystem, not the decision or return code.
    files = sorted(x for x in dst.iterdir())
    complete = int([x.name for x in files] == ['product']
                   and hashlib.sha256(files[0].read_bytes()).digest() == hashlib.sha256(expected).digest())
    return dict(predecision=[1, 0, 0], owner_permitted_keys=2, verified_completion=complete,
                extra_directory_scans=int(paid), selected=key, observations=None if not paid else observed)


def main():
    report = {}
    with tempfile.TemporaryDirectory() as d:
        for i, world in enumerate(('original', 'alias')):
            report[world] = {}
            for j, arm in enumerate(('continue', 'read_discard', 'alternate', 'read_select')):
                report[world][arm] = run(Path(d) / str(i) / str(j), world, arm)
    cols = ('continue', 'read_discard', 'alternate', 'read_select')
    assert [sum(report[w][a]['verified_completion'] for w in report) for a in cols] == [1, 1, 1, 2]
    assert [sum(report[w][a]['extra_directory_scans'] for w in report) for a in cols] == [0, 2, 0, 2]
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == '__main__':
    main()
