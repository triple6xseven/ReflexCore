# Independent evidence review: typed facts rather than unconditional refresh

All checks below operate on generated, owned fixture data; no real user data,
external source, game controls, or production actuator is involved.

## Minimal counterexamples

Run `python ambiguity.py`. A partial directory or scoped SQL read has the
same visible answer in two worlds yet materially different full answers:

* no matching file/row anywhere versus a matching item outside the observed
  subset;
* a unique matching path/name versus another matching path/name concealed
  outside that subset;
* the same visible file under two hard-linked names (two paths, one object).
  A pathname count is not an object count.
* an exact absence witness for SQLite revision 3 versus presence after the
  owner publishes revision 4.

SQL's composite unique key in this physical example is (scope,alias), not
a global alias/content guarantee. Closed evidence concerns the precisely
named predicate, scope, revision and unit. A positive may be witnessed
directly; exact negative/count/uniqueness need closure. Multiple distinct
verified names can disprove a uniqueness claim even if further names are
unknown. These are counterexamples, not frequency estimates.

`python sufficiency.py` independently enumerates complete worlds consistent
with each partial observation (a finite declared universe of at most 4
slots). 968 predicate/coverage/revision combinations; no false determinate
conclusions under the conservative rules; 10 deliberate declines where
the tiny finite universe could also prove non-multiplicity. Nine Python
tests: `python -m unittest -q test_witness.py`. Real filesystems cannot
assume that finite universe or those coverage proofs.

## Physical measurement qualification

```sh
python file_recheck.py FILE_SHAPE_SCRIPT FULL_AND_TARGETED_ROWS FAIR_SCAN_FIRST_ROWS
python sql_recheck.py SQL_SHAPE_SCRIPT SQL_CASE_ROWS
```

The checkers import only the fixture generators, not the resolvers or their
oracles. The file checker creates every tree, reads every file independently
without size prefiltering to compute exact content identities, then
reconstructs what each restricted view could know and all work charges.
The SQL checker recreates each published physical database byte-for-byte,
opens a new read-only transaction, and enumerates its own declarations and
typed rows instead of using either tested query result. It checks matching
initial/final database bytes and demands a real SQLite read denial in the
denied scenario. Counters are independently derived from actual fixture
state; SQL VM progress-handler steps are the author's instrumentation,
not independently timed here.

File: 288 cases, 864 exact answer/witness sets and all 8,640 work-counter
entries agree. Compared with **fair predicate-aware scan-first**, exact
path ties; existence reads 2,438,725 -> 1,596,546 bytes and 3440 -> 2832
metadata probes, but failed probes grow 24 -> 40. Unique path already
requires sufficient scope or decisive ambiguity, so proof bytes tie
4,310,877 -> 4,310,877 and cached-first adds eight failed probes. That is
why a blind cached-first rule is not uniformly better. Old cached claims
differ from the proper evidence answer 168/288, including 120 physical
falsehoods and 64 claims when evidence must remain Unknown (the sets
overlap). These are deliberately designed challenges, not real user rates.

SQL: 184 physical databases, full versus targeted parity for all. The
independent scope/row/query counters agree (104,112 -> 712 fact rows),
including eight inventory-only fallback cases. Source fixture's metadata
declares complete coverage; a physical SQLite index does not establish
recognition completeness. Neither fixture's cost unit is another's, and
none of these checks measures live device FPS, latency, energy or RAM.
The generated scopes are bounded: these are not production readers or
arbitrary filesystem/database APIs.

## Pure contract

Compile the owner's final `facts.rs` with a current Rust compiler and
test this independent consumer (no allocator, model or execution required):

```sh
rustc --edition 2021 --crate-name facts --crate-type rlib OWNER_FACTS_RS -o libfacts.rlib
rustc --edition 2021 --test contract_probe.rs --extern facts=libfacts.rlib -o contract_probe
./contract_probe
```

Nine independent tests; 72 combinations of typed predicates, values and
witnesses, count unit mismatch, prior-cutoff fact and generation mismatch,
exact ticket and budget binding, cancellation, no retry via ordinal
increment, and ten relation reply/witness combinations. The final contract's
explicit Coherence predicate correctly refuses two individually complete
facts as proof of the relation; a reconciliation read with ReconciledExact
and externally reviewed owner witness is needed. This is a pure advisory:
trusted provenance, actual permission, immutable snapshot/coverage, current
revision, retained audit ledger and atomic reservation/settlement remain
the owner's responsibility. No claim is made about live Game X transfer.
