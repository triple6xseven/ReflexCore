# Find a source value without supplying the answer (shadow)

The earlier guided verification prototype asks for a candidate value,
unit and polarity. That is useful for confirming an assertion, but it does
not answer an unknown-value question. Here the client selects only a reviewed
scope, subject, predicate, phase and evidence mode; no value, record ID,
digest, filename, executable path, command or permission is accepted.

The public menu reveals only admitted semantic routes (no source values).
Server-side vocabulary maps the exact selected route to a single record/field.
A trusted native read callback receives only that record/field and its
reviewed SHA pin, and is invoked at most once. A returned typed value is a
reviewed interpretation of the exact source field, not independently
established truth. Literal-only mode for unreviewed sources validates native
structure and self-digest but does not guess a value. Wrong scope, route,
digest, field, missing or conflicting review, invalid status, or snapshot
mismatch refuses rather than substituting a near match. The source mode cites
an assertion as such with its native status; current_evidence requires phase
current and active native status. Neither result is authorization, live effect,
or a claim about a running app. The callback remains a trusted boundary,
not an authenticator of fabricated self-consistent descriptors.

## Qualification

23/23 synthetic unit tests (exact identity, type/unit, foreign, corrupt
descriptor, conflict and status; no extra reads). Separate previously captured
native-status fixture: source six statuses accepted as source assertions,
current mode only active of six accepted (other five withheld text/value).
The pinned historical snapshot has 16 reviewed keys, all native uncertain.

Blind driver study: independent author saw only public slot vocabulary (not
facts or answers). 40 EN/RU questions, 24 explicit unknown-value routes
(12 source, 12 current) and 16 requiring clarification/refusal. Author froze
tasks.json SHA 0dab5a5562ee664cf9fd13327a1567930b161e7f331b68fb2c39a716505be78b.
Root projected id/text only, blind.json SHA
30baac5709ea93e730c6e5094909284e14cc40a4057dfa523645edce31781041.
Independent agent driver saw only projection and public labels/vocabulary,
not gold slot labels or values, and froze driver.json SHA
b9341e44c9ad7f617abe3d7edca9ec591fa966d6706ff944cf417ddeedcac9db.

40/40 path decisions: 24/24 valid exact routes, 16/16 abstentions, 0 wrong
selections (EN12/12 +8/8; RU12/12 +8/8). 146 modeled menu choices; five choices
per complete path. This is one simulated driver, not actual human UX,
not free-form parser accuracy and not evidence for a two-click or automatic
routing promise. A wrong route would be a gate failure; harness does not
read a wrong route merely because the simulator selected it.

Actual fresh portable native reader invoked 12 times (12 unique exact
selected source fields); 12 returned exact reviewed values + source text
with uncertain status, 12 current inquiries non-current phase refused before
reading, 16 ambiguous no read. Repository HEAD/cache unchanged. Gate passed
zero wrong route and >=80% exact valid recall each language, with null
witnesses each. Result observed-blind.json SHA
665be39981fc8e84f9da3367a0ece8c22ee50037c81cacd54f904384036796db,
independent repeat byte-identical. Additional direct all-public-slots
native coverage 16/16 source results,16/16 non-current requests no read,
all 16 actual separate reads, cache unchanged, all uncertain. Result
observed-all-native.json SHA f361789c4a924ecca1161084d763a485b564cc3fd36e5759dfb5c95aa1f9059c,
repeat byte-identical. No private data, action or host access.

## Reproduce

From this directory, standard Python. Use exact shallow named source
61cccc4e8b8c76f2d8f4987c31686fb47da11534 and pinned native portable reader
SHA 81c35fadbefd16492385434f58523b04529b7cbc5bc6440e5212ea8a6fc7d123.
Regenerate the descriptors via ../typed-evidence-shadow/README.md.
Expected exact prior snapshot digest 34d18837dd646fded234d3c87e19ab99888e28e370087c4fe9663762efc879a5;
different history/reader status appropriately fails the pin.

    python find.py
    python evaluate_blind.py --engine find.py --engine-sha 1416074d0599f2b7e187bae8f40a2dc4cfd6f62c9da50ee24c6c7c0f6e03d1ad --tasks tasks.json --tasks-sha 0dab5a5562ee664cf9fd13327a1567930b161e7f331b68fb2c39a716505be78b --driver driver.json --driver-sha b9341e44c9ad7f617abe3d7edca9ec591fa966d6706ff944cf417ddeedcac9db --vocabulary ../typed-evidence-shadow/vocabulary.json --facts ../typed-evidence-shadow/facts.json --descriptors "$OUT/descriptors.json" --reader "$PORTABLE_READER" --repo "$SOURCE_AT_61CCCC4" --output new-blind.json
    python all_native.py --engine find.py --vocabulary ../typed-evidence-shadow/vocabulary.json --facts ../typed-evidence-shadow/facts.json --descriptors "$OUT/descriptors.json" --reader "$PORTABLE_READER" --repo "$SOURCE_AT_61CCCC4" --output new-all.json

Separate research only; neither this nor the verified owner registry adds a
product endpoint, standalone executable, permissions, model or install.
Do not promote solely on the synthetic and agent-simulation results. Next
actual product decision requires owner-held connection lifecycle, explicit
human-facing selection, existing native evidence access and integration
qualification. Rollback: discard this isolated directory.
