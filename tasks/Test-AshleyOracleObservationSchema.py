#!/usr/bin/env python3
"""Validate actual get_window_observation tool schema exported from MCP tools/list.

Requires jsonschema (the test-only Draft 2020-12 validator). No ticket,
observation request, window, runtime changes or user data are involved.
The cases are manually specified from the public two-status packet contract,
not derived from the exported schema or codec implementation.
"""
import argparse
import copy
import json
from pathlib import Path

from jsonschema import Draft202012Validator

SCHEMA = "reflexcore.oracle.observation.v1"
MAX_ORDINAL = 9007199254740991
BASE = {"schema": SCHEMA, "status": "unavailable", "execution_authority": False}
MEASUREMENTS = {
    "observation_id": "1234567890abcdef1234567890abcdef",
    "generation": 4,
    "sequence": 12,
    "width": 960,
    "height": 540,
    "age_ms": 34,
    "freshness_limit_ms": 650,
}
FRESH = dict(BASE, status="fresh_displayed", **MEASUREMENTS)


def corpus():
    cases = []

    def packet(name, value, expected, baseline_mismatch=False):
        cases.append((name, {"packet": value}, expected, baseline_mismatch))

    packet("exact unavailable", BASE, True)
    packet("exact fresh", FRESH, True)
    packet("fresh minimums", dict(FRESH, generation=1, sequence=1, width=1,
                                 height=1, age_ms=0), True)
    packet("fresh inclusive bounds", dict(FRESH, generation=MAX_ORDINAL,
                                        sequence=MAX_ORDINAL, width=960,
                                        height=2160, age_ms=650), True)

    packet("fresh without measurements", dict(BASE, status="fresh_displayed"),
           False, True)
    for name in MEASUREMENTS:
        missing = dict(FRESH)
        del missing[name]
        packet("fresh missing " + name, missing, False, True)
        packet("unavailable with " + name, dict(BASE, **{name: MEASUREMENTS[name]}),
               False, True)
        packet("unavailable with null " + name, dict(BASE, **{name: None}), False)
        packet("fresh null " + name, dict(FRESH, **{name: None}), False)
    packet("unavailable with full historical measurements",
           dict(BASE, **MEASUREMENTS), False, True)

    for name, updates in [
        ("other status", {"status": "stale"}),
        ("wrong schema", {"schema": "reflexcore.oracle.observation.v2"}),
        ("authority true", {"execution_authority": True}),
        ("authority string", {"execution_authority": "false"}),
        ("forged pixel data", {"pixels": []}),
        ("forged OCR text", {"text": "synthetic"}),
    ]:
        packet("unavailable " + name, dict(BASE, **updates), False)
        packet("fresh " + name, dict(FRESH, **updates), False)
    for required in ("schema", "status", "execution_authority"):
        for prefix, example in (("unavailable", BASE), ("fresh", FRESH)):
            missing = dict(example)
            del missing[required]
            packet(prefix + " missing base " + required, missing, False)

    for name, updates in [
        ("zero ID", {"observation_id": "0"*32}),
        ("short ID", {"observation_id": "a"*31}),
        ("uppercase ID", {"observation_id": "A"*32}),
        ("nonhex ID", {"observation_id": "z"*32}),
        ("generation zero", {"generation": 0}),
        ("generation above safe bound", {"generation": MAX_ORDINAL+1}),
        ("sequence zero", {"sequence": 0}),
        ("sequence above safe bound", {"sequence": MAX_ORDINAL+1}),
        ("width zero", {"width": 0}),
        ("width above limit", {"width": 961}),
        ("height zero", {"height": 0}),
        ("height above limit", {"height": 2161}),
        ("age negative", {"age_ms": -1}),
        ("age expired", {"age_ms": 651}),
        ("freshness limit changed", {"freshness_limit_ms": 649}),
        ("boolean ordinal", {"sequence": True}),
        ("fractional age", {"age_ms": 0.5}),
    ]:
        packet(name, dict(FRESH, **updates), False)
    cases.extend([
        ("no packet", {}, False, False),
        ("null packet", {"packet": None}, False, False),
        ("root extra field", {"packet": BASE, "receipt": {}}, False, False),
    ])
    return cases


def qualify(tool, baseline):
    assert tool["name"] == "get_window_observation"
    assert tool["annotations"] == {
        "readOnlyHint": True, "destructiveHint": False,
        "idempotentHint": False, "openWorldHint": False,
    }
    output = tool["outputSchema"]
    input_schema = tool["inputSchema"]
    Draft202012Validator.check_schema(output)
    Draft202012Validator.check_schema(input_schema)
    inputs = Draft202012Validator(input_schema)
    assert inputs.is_valid({"ticket": "1"*32})
    for invalid in ({}, {"ticket": "0"*32}, {"ticket": "a"*31},
                    {"ticket": "A"*32}, {"ticket": "1"*32, "retry": True}):
        assert not inputs.is_valid(invalid), "Ticket contract changed"

    validator = Draft202012Validator(output)
    failures = []
    predicted = []
    total = 0
    for name, example, expected, baseline_mismatch in corpus():
        total += 1
        if baseline_mismatch:
            predicted.append(name)
        actual = validator.is_valid(copy.deepcopy(example))
        if actual != expected:
            failures.append(name)
        print(f"{name}: expected={expected} actual={actual} "
              f"{'PASS' if actual == expected else 'FAIL'}")
    print(f"Passed {total-len(failures)}/{total}; mismatches={len(failures)}")
    if baseline:
        assert failures == predicted, f"Unexpected baseline mismatch set: {failures}"
        print(f"Baseline reproduced exactly {len(predicted)} predicted variant gaps.")
    else:
        assert not failures, f"Unexpected candidate mismatch set: {failures}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--schema", required=True, type=Path,
                        help="Actual JSON tool descriptor emitted by MCP tools/list")
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    qualify(json.loads(args.schema.read_text(encoding="utf-8-sig")), args.baseline)


if __name__ == "__main__":
    main()
