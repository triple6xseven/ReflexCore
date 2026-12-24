"""Independent diagnostics; does not change fit, thresholds or promotion decision."""
from dataclasses import replace
from hashlib import sha256
import json
import study


def run():
    assert study.H == 4
    sample = [study.Sample(3, 5, i, i, min(2, i)) for i in range(study.W)]
    assert study.features(sample) == study.features(
        [replace(s, run=42, generation=91, session=17, goal="other") for s in sample]
    )
    out = study.main()
    assert out == study.main()
    assert not out["predeclared_gate"]
    print("study_stdout_sha256", sha256((json.dumps(out, sort_keys=True, indent=2) + "\n").encode()).hexdigest())

    original_features = study.features
    captured = []
    def capture(samples):
        captured[:] = [v.done for v in samples]
        return original_features(samples)

    for domain in study.DOMS:
        grouped = {}
        plateau = []
        study.features = capture
        try:
            for i in range(study.EVAL):
                state, _, truth = study.timeline(domain, "eval", i)
                if state != "Known":
                    continue
                grouped.setdefault(tuple(captured), {}).setdefault(truth, i)
                if truth:
                    plateau.append(i)
        finally:
            study.features = original_features
        # The generator's driver, prefix, intervention, RNG and readback are unchanged.
        # Only the later AFTER-window evidence horizon is extended.
        short_horizon = study.H
        try:
            study.H += 24
            recovered = sum(study.timeline(domain, "eval", i)[-1] == 0 for i in plateau)
        finally:
            study.H = short_horizon
        print(domain, dict(unique_prefixes=len(grouped),
              ambiguous_prefixes=sum(len(d)==2 for d in grouped.values()),
              four_tick_plateaus=len(plateau), resumed_within_24_more=recovered))

        if domain == "db":
            witness = (0,0,0,1,1,1,1,1)
            assert len(grouped[witness]) == 2
            for y, i in sorted(grouped[witness].items()):
                try:
                    first = None
                    for h in range(1, short_horizon+25):
                        study.H = h
                        if study.timeline(domain, "eval", i)[-1] == 0:
                            first = h
                            break
                finally:
                    study.H = short_horizon
                print("witness", list(witness), dict(episode=i, no_change_at_four=y, first_change_after=first))


if __name__=="__main__":
    run()

