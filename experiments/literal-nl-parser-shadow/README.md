# Literal EN/RU typed claim parser (shadow; rejected)

This is a reproducible negative research result, not a feature, runtime tool,
authorisation or recommended parser. The earlier typed comparison shadow
(#407, 794c4e7) showed correct comparison of *provided* typed claims. This
study asks whether a small conservative bilingual parser can extract the
same tuple from independently authored natural queries. It cannot yet.

## Isolation and method

- Underlying record vocabulary comes from exact committed source
  61cccc4e8b8c76f2d8f4987c31686fb47da11534. Parser author saw only
  the two published vocabularies with slot names and allowable value
  types/units/options, not fact values, earlier claims, panels or outcomes.
  No model, source lookup, permission or live effect was used.
- Natural panel: 64 valid claims, 32 EN/32 RU, 32 source/32 current-evidence,
  4 per each of 16 keys. Independent author derived semantics from records.
- Adversarial panel: 64, 32 EN/32 RU; 52 intended abstentions with ambiguous,
  incomplete, multi-claim, foreign, unit, polarity and spoof challenges;
  12 fully specified alternative claims. Labels concern parsed tuples,
  not source truth or execution permission.
- Each panel and parser frozen before score, evaluator authored independently.
  Gate: zero incorrect parses on either valid or abstention queries, and
  at least 80% exact valid recall independently in both languages, both
  evidence modes, three value kinds and both polarity groups. All named
  strata and a null witness per language required. A parse miss is not a
  false semantic answer, but counts against coverage.

## Observed result

| Stratum | Exact valid | Intended null correctly refused |
|---|---:|---:|
| EN | 0/38 | 26/26 |
| RU | 1/38 | 26/26 |
| Total | 1/76 | 52/52 |

Zero incorrect parses *on the frozen panel*, 75 valid abstentions, 1
parse accepted. Coverage fails every required stratum; precision on one
accepted parse provides no confidence in real traffic. No promotion.
Nine parser self-test groups and seven evaluation suites pass; they cover
controlled grammar and scoring mechanics, not natural-language recall.
Three replays (including packaged path) yielded identical result bytes.

After the holdout opened, independent source review identified a Unicode
normalisation counterexample: U+212A Kelvin sign in "clocK" folds to ASCII
"clock" and is parsed exactly like the clean control. Cyrillic substitutions
in clock and scope abstain. See diagnostic.py and unicode-counterexample.json.
This is a known limitation beyond the frozen panel, not a corrected result.
Do not retune on the opened panel or call its zero-error score a safety proof.

## Reproduce

From this directory, Python 3 standard library only:

    python parser.py
    python evaluate.py --self-test
    python evaluate.py --parser parser.py --parser-sha 46c68c6461265e5d01b1bd16075bfde56ca931eac4682e887d7246047de11631 --panel natural-panel.json --panel-sha 1c58196c281497d36257aa35ce9f3353d17471cf114bce2a18e537c329e86cde --panel adversarial-panel.json --panel-sha f7e1dcb29db32b84cd4f74c1b6ca1a54d8d7d7d00860047a9f5ac252ad43a021 --output new-results.json
    python diagnostic.py

Compare new-results.json with observed-results.json (SHA256
9f0ceecc50c93df25970c9eea1e90ce75f6b0ed4f82a0c71d68abaa3b2bbcdcd).
The parser pins both vocabulary files; evaluator pins raw parser and panel
bytes before scoring. A deterministic exact tuple is not proof of fact or
authorization; typed engine/native evidence status still independently
matter. No production paths, endpoints, permissions, model or install are
added. Rollback: discard this isolated research directory.

## Next study

Provide a guided selection/clarification contract for canonical slots rather
than guessing free-form intent. Any proposed value must be explicitly
reviewed, and no search candidate should be interpreted as permission or live
evidence. Qualify against new independent input and synthetic transition
tests; never re-label this opened panel as a new holdout.
