# Guided typed knowledge queries (shadow; no production promotion)

The literal EN/RU parser study (#409) accepted only 1 of 76 valid natural
queries. This experiment takes a different approach: explicit bilingual
clarification through canonical typed choices, not interpretation of prose.

The immutable session owns a vocabulary revision and caller-supplied session
identity. A stage/counter/history-bound choice selects scope, subject,
predicate, phase, mode, typed value (with explicit unit and canonical
integer where required), polarity, and then preview. No implicit default,
even for a singleton. The exact preview is bound to the confirmation choice.
Only a successful explicit confirm returns the exact typed **query descriptor**.
Cancel emits nothing; the current terminal state cannot transition.

The owner must retain the latest authoritative state, allocate unique session
IDs and cancel on external deadlines. This prototype has no clock,
persistence, durable replay registry, authenticated user click or secret
authorization token. Retaining/replaying an old immutable snapshot against
itself reproduces it. This is intentionally tested and is NOT proof of
global replay prevention. The confirm digest binds a proposition, not the
source's live truth, runtime effect or permission. No tool or application
execution is included. Source mode means a committed record assertion;
current-evidence mode remains subject to native current status and phase.

## Independent qualification

The public typed and type-domain vocabularies are pinned to previous research
(only labels/types/units/options, not fact values). The core author did not
read the independent 70-case fixture. Harness derives exact menus and states
from that vocabulary, not from claims made by the implementation.

* Systematic: 204/204 exact finalized paths across 16 semantic keys, all
  bool/enum alternatives, each integer unit × five boundary sample values,
  both modes and polarity; 410/410 unique cancellation prefixes;
  180/180 malformed integer witnesses rejected.
* Adversarial fixture: 70 scenarios, 79 sessions, 500 steps, 429/429
  accepted expected snapshots, 71/71 refused unchanged, 16/16 exact
  explicit query confirmations. All unconfirmed/cancelled responses null.
* Combined harness: 5,518 valid transitions, 2,514 expected rejections,
  8,759 view checks, 220 confirmed descriptors, zero unexpected accepts,
  rejects, exceptions, invariants breached or unconfirmed query output.
  Report SHA eac22742926d86945a54d78b58f1fd1f6681874b405d8d9ee9622e20c48c907a.
  Ten session self-test groups, five independent harness stub suites.
  Two independent exact report replays match byte for byte.
* Independent frozen-source review: 4,351 assertions/rejections, including
  3,080 wrong-preview confirms refused across 56 exact forks, all 56 exact
  confirms and terminal replays behave, 56 identical-old-state replays
  reproduce as documented. This is not a cryptographic collision proof.
* Label manifest: 226 EN/RU strings; 156 candidate-menu checks, 12 malformed/
  ambiguous controls. Display text is not an identifier; the language-neutral
  core consumes opaque choice IDs. No actual user/browser usability test.

This is synthetic transition qualification, not free natural-language
understanding, live Studio integration or evidence of productivity gains.

## Composition with exact source evidence

The separate compose script uses 16 reviewed source facts and the actual
prior portable reader-generated descriptor snapshot at 61cccc4; all 16
descriptors carry native uncertain status (shallow history). It exercises
64 explicit confirmations (each fact x two modes x two polarities).
488 pre-confirm transitions emit no query; 64 cancel branches emit none,
64 latest-terminal replay attempts fail. Exactly 64 composition results
equal direct typed comparator outputs: 16 source supported, 16 source
contradicted, 32 current mode unknown. Those modes have non-current phase;
no current authority is implied. Result SHA
0cbc376b0e0523a0d515bdba4fff790b744145b3cff359c3b594e5ba071c2e0d,
repeated byte-identically.

## Reproduce (standard Python 3)

Run from this directory; existing public vocab files live in the parent
literal-nl-parser-shadow. Reports use exclusive creation.

    python session.py
    python evaluate.py --self-test
    python test_labels.py --labels labels.json --vocabulary ../literal-nl-parser-shadow/parser-vocab.json
    python evaluate.py --engine session.py --engine-sha 79ebd6062a54196b6dcbf95934faf62cf9392224fb43f4ee852342181b96a8f6 --vocabulary ../literal-nl-parser-shadow/vocabulary.json --vocabulary-sha c1cb5ca2fa9b05e875b56dce0c384ca07db231d00b2428b54b08d7f03766d1cb --types ../literal-nl-parser-shadow/parser-vocab.json --types-sha 550eb8b8ce5d03628dfc0dfa00430f9a3b9ea74ac02b7530a2c61df52d4f65f2 --fixture adversarial.json --fixture-sha ba1e205a125015770a36e7c22ae26198d2db4e51e22f9250c4b3b406f927854d --output new-results.json

For composition, regenerate the native descriptor snapshot using the pinned
portable reader procedure from ../typed-evidence-shadow/README.md on the
exact shallow named source snapshot. Expected descriptor SHA
34d18837dd646fded234d3c87e19ab99888e28e370087c4fe9663762efc879a5.
A different native status snapshot rightly fails this exact replay pin.

    python compose.py --session session.py --engine ../typed-evidence-shadow/engine.py --facts ../typed-evidence-shadow/facts.json --descriptors "$OUT/descriptors.json" --vocab ../literal-nl-parser-shadow/vocabulary.json --types ../literal-nl-parser-shadow/parser-vocab.json --output new-composition.json

No product paths, dependencies, permissions, model or install are changed.
Keep shadow draft; before a real product, use an owner-held authoritative
session lifecycle and independent UX/security qualification with actual
human input, then use the existing exact evidence API. Rollback: discard
the isolated directory.
