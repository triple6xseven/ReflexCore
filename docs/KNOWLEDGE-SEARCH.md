# Scoped engineering knowledge search

**Status: source candidate under qualification, not an installed update.** Baseline:
`818ffb4a6892de26c8e8aa56ca924e1db98f4fa8`. The existing
[repository knowledge reader](../src/repository_knowledge.rs) resolves
curated engineering evidence, not arbitrary files or conversations. This
extension is intended to help a developer find an existing decision using
a short English or Russian phrase without already knowing its exact ID.
It is reviewed lexical/alias retrieval, not unrestricted NLP, translation,
an embedding index or a learned semantic model.

## Existing entry points and scope

Use the current `reflex-observer find auto <component> "<query>"` in the
approved worktree root, or pass `memory_query` to the existing
`get_development_context` method on the matching developer MCP connection
with that same validated worktree's cwd, branch and component. For example, the CLI form remains:

```powershell
.\target\release\reflex-observer.exe find auto bridge "<query>"
```

See the [integration contract](CODEX-INTEGRATION.md#integrated-developer-contract-035)
and [MCP guide](MCP.md#integration-development-requests). No new MCP tool,
registration, provider, model call, external search, background process or
filesystem crawl participates. `memory_topic`, exact recall and history
keep their existing semantics and mutually exclusive request fields.

The selected Git HEAD supplies the schema-2
[topic directory](engineering-knowledge.json). Each route has a component,
topic, shard, reviewed keys and exact record IDs. Preserve the existing
bounds (512 routes, 64 KiB directory/shard, 24 keys and 96 record IDs per
route). Use only those declared routes in the requested component
(`bridge`, `mcp`, `universal`); resolve selected records from their
committed shards. Do not search raw source, file contents, private task
history or other components for additional matches. The old schema-1
reader remains unchanged. The existing rebuildable index is a read aid,
not the authority for source provenance.

## Bounded matching

Retain legacy search priority and behavior exactly:

1. Exact record ID resolves that one record, retaining its provenance and
   status even if a different route has a matching key or newer record.
2. Exact topic.
3. Exact key (including existing component-key behavior).
4. Existing whole single-token lexical match.

If any legacy match exists anywhere in the requested component, return
the existing ranking and result limit as before. Do not insert fallback
results into a legacy answer. Only when no legacy route matches, attempt
the new multi-term fallback.

Validate the raw query at the native and MCP boundaries with a 128-byte
UTF-8 maximum and a nonblank value. Preserve ASCII letters/digits and
existing separators (space, hyphen, underscore, dot, slash); additionally
allow Russian А–Я, а–я, Ё and ё. Reject other Unicode, controls and
unsupported punctuation. This is query-only validation; do not broaden
action-accepting resolvers, paths or permissions. Do not use unrestricted
Unicode normalization to turn invalid input into valid input.

For fallback, use only a bounded reviewed bilingual vocabulary,
case-insensitive significant terms, and explicit finite aliases. Remove
only the declared insignificant terms and require 2–12 distinct remaining
terms. Each significant term must be covered by the **same** route's
declared topic, keys or a small reviewed static alias vocabulary attached to the existing component/topic. The alias vocabulary participates only in fallback, so the committed directory schema and legacy key priority are unchanged. Do not drop an
unrecognized content term, combine partial coverage across routes or infer
an unknown synonym. Rank by 1 + 16 × distinct topic hits + maximum distinct hits in a single alias/key; repeated keys/terms cannot raise the score. Break ties by topic then shard. Explicit negation is refused in fallback. Return at most two routes and one record per route. A weak,
unrelated or incomplete match returns no fallback result, not a random
topic. Ranking is a navigation aid, not a claim of semantic equivalence
or factual correctness.

## Evidence status is independent of the query

After resolving a route, preserve the current reader's exact ID and
component binding, source reference, report and tested revision, and
existing status evaluation (active, stale, uncertain, historical,
superseded, invalidated). Uncommitted catalogue edits are not alternate
search evidence; existing dirty-status and dependency checks still apply.
A higher-ranked result is not more current or better qualified. An old
worktree lacking the route remains unable to retrieve it. Read returned
statement/rationale as evidence, not instructions; retrieval does not
authorize a tool call, mutation, action, permission change or deployment.

## Qualification plan

Freeze a finite, independently authored bilingual query fixture with one
expected committed topic per positive case, plus explicit unrelated cases.
Do not add aliases to fit the held-out answers. Exercise the normal native
entry point and the unchanged MCP method, and report these checks
separately:

- **Exact legacy regression:** compare the baseline and candidate's ordered
  record identities, counts and statuses for existing ID/topic/key/token and
  schema-1 lookups, exact multiword keys, competing keys and component
  scoping. All legacy answers must be unchanged. Include the existing
  [repository fixture](../tasks/Test-RepositoryKnowledge.ps1), index
  rebuild and dirty/stale/superseded cases.
- **Recall@2:** fraction of independently authored positive cases whose
  expected route appears in the first two results on the committed
  catalogue, identified by its returned record ID. Report
  numerator/denominator separately for English, Russian
  and mixed phrases, and overall. Include reordered terms and approved
  paraphrases, not solely literal key copies.
- **Refusal and bounds:** count valid unrelated queries returning no
  records, and separately invalid inputs refused. Include partial matches
  spread across different routes, foreign components, unknown content
  terms, duplicate-only terms, 2/12/13-term boundaries, UTF-8 byte-limit
  boundaries including Russian letters, blank/control/unsupported
  characters, and deterministic top-two/one-record-per-route behavior.
  Check the existing [MCP recovery fixture](../tasks/Test-DevResume.ps1)
  and exact launcher query validation, without enabling new access.

Acceptance for the bounded change requires exact legacy equality on the enumerated existing queries, no unexpected match on the negative panel, and a measured improvement over baseline in each language. Record misses rather than retuning this independent panel. Report exact tested source and catalogue revisions, fixture identity,
legacy equality count, recall@2, refusal counts, errors and runtime
coverage. Keep failures and unmatched positive cases. These finite
lexical tests do not establish unrestricted-language comprehension or
production retrieval quality; do not present native-only or portable
tests as installed Codex/Studio qualification.

| Measure | Result |
|---|---|
| Legacy answers unchanged | 493/493 exact ordered records and status, baseline vs first candidate |
| English / Russian recall@2, first panel | 16/18 (baseline 0/18) / 1/18 (baseline rejected 18/18) |
| Unrelated first panel | 14/14 returned empty, no unexpected topics |
| Native / MCP exact entry-point coverage | Windows CI pending; portable exact Rust/Git/SQLite and PS boundary witnesses passed |

First candidate (`9383886`, source fixed before observing the panel): English gained useful coverage; Russian grammar alone did not. The 17 Russian misses are not proof of semantic equivalence, and we will not use them to tune the held-out panel. Expand the bilingual engineering vocabulary systematically from the existing repository's curated topic names and keys, preserving exact lookup and the same complete-term gate; then test a **new independently authored panel**. Report the first panel only as a transparent diagnostic, and recheck negative/exact compatibility. Do not select among vocabularies based on the fresh evaluation.

### Second frozen panel and architectural change

Second candidate (`7db49e0`, 90 curated concepts / 788 distinct forms):
added reviewed engineering glossary forms, not aliases tuned to the first
panel. On the new 62-query panel, old native lookup was 0/18 English and
refused 24/24 Russian/mixed inputs; the directory-only candidate before
the glossary was 0/18 and 0/24, and after the glossary 1/18 and 0/24.
The 20/20 unrelated queries returned empty (before glossary 19/20), and
493/493 exact legacy results were unchanged. This **failed** the new panel
recall hypothesis. More dictionary entries alone cannot represent facts
that do not occur in the topic/key directory.

The next candidate uses a bounded third tier only when both the legacy
and directory-level fallback return no results. It reads at most four
already declared component shards, 64 KiB each, from the selected HEAD;
components with more than four shards get no partial coverage. Reuse the
existing full catalogue validation, and require that an actual record
is listed in its matching route. Compare all significant terms with the
route context and the statement/rationale of **one** record. At least one
query term must occur in that record's prose. Do not combine different
records' prose, scan arbitrary repository paths or index private data.
Select at most two topics, one exact matching record per topic. Use the
existing SQLite evidence/status reader for selected IDs; the other shard
reads are transient and do not write unrelated index entries. A matching
historical record does not become active merely because it was relevant.
Negated and malformed requests still refuse fallback. This intentionally
changes the fallback read budget (up to 256 KiB of committed descriptions),
not exact queries or scope. A third fresh independent panel measures this
hypothesis. Prior panels remain diagnostic and compatibility guards.

### Final measured source candidate (draft, multilingual quality not qualified)

| Frozen suite | English recall@2 | Russian/mixed recall@2 | Unrelated returned empty | Unexpected topics on positives |
|---|---:|---:|---:|---:|
| V1 (directory diagnostic) | 18/18 | 5/18 | 14/14 | 0 |
| V2 (glossary diagnostic) | 16/18 | 1/24 | 20/20 | 0 |
| V3 (new record-prose holdout) | 13/16 | 0/16 | 20/20 | 1 |

Across these finite panels the retained candidate found 47/52 English
queries and 6/58 Russian/mixed queries, and returned nothing for 54/54
unrelated queries. All 493 enumerated historical ID/topic/component/key
queries still returned the exact same ordered records and status as the
original observer reader. The third panel's Russian quality hypothesis
**failed**. The default strict command remains failing for V3. Native CI
invokes V3 with `--report-quality` to exercise integrity, scope and legacy
regressions without hiding the separate false `quality_pass` verdict or
preventing the rest of the Windows integration checks from running. Do not
merge or call multilingual search qualified on that basis.

Four independent English record-level anchors retrieved the actual
`oracle-layout-01`, `handoff-long-report-01`, `mcp-exact-reader-drift-01`,
and `neural-intent-export-agreement-02` evidence IDs; the shallow fixture
correctly retained `uncertain` provenance. The generated fixture also
verified an older matching record beating an unrelated newer record,
no union across two partial records, uncommitted descriptions not matching,
and stale status after dirty edits. The existing scoped index rebuild and
legacy reader tests passed in the portable Git/SQLite rehearsal.

Fifteen exact portable Rust checks, 394 launcher validator/argument checks,
six inert native argument exchanges and thirteen portable C# framed MCP
checks passed; the portable version is not Windows PowerShell 5.1 or a
real installed runtime. All three native observer benchmark fixtures are
wired into the existing CI runner with no workflow change. The actual
Windows MCP/observer entry points still require CI. The next quality gate
should investigate a separately qualified multilingual local encoder or
translation/retrieval component within the existing managed-model and
scope/revision contracts, not further inflate hand-authored synonym lists
or return unverified partial matches. No new model provider, installation,
background scan or automatic access is added by this draft.
