# Owned SQLite progress fixture (v1)

Run `python3 -m unittest -v`, then `python3 study.py --out generated`.
Python 3.11+ with SQLite, scratch space for 96 small temporary DBs, no credentials,
third-party dependencies, network, GPU, screen, account access or game input.
The temporary directory and all databases are removed after the run. The scripts
do not modify an existing DB. Runtime benchmarks are non-portable and vary.

## What is and is not proved

The source tasks are generated; SQLite transactions, writes and independent
read-only readbacks are real. Task-specific ground truth is compared on *every*
readback. This is a deterministic contract test, **not learned transfer**, a
second diagnosis runtime, or a recommendation about an actual user's session.
A missing, corrupt, incomplete or unbound observation is not a verified zero.
Observation time is a logical instruction schedule, not elapsed time. The
300 ms plateau / 150 ms gap constraints are a fixed fixture specification,
not a target-tuned threshold or a real application's timeout.

Eight explicit evaluation seeds differ from the two development seeds. Each
profile shares a seed's initial task dataset with sibling profiles so that
different timing/authority conditions are controlled. For any future training
or evaluation, group by **seed and entire run**, not by row or frame. Profile
labels, task/run/session identifiers (which include profile names), expected
outcomes, future traces and diagnosis must never enter a predictor. The suites
are public regression cases, not a secretly held-out test after publication.
No source/target fitting or per-scenario ranking is performed.

Source rows have an ID, text and integer; destination rows must match the exact
ordered prefix of transformed source rows, including exact label and numeric
type/value. New read-only connections use a snapshot; writer uses a SQL
transformation, verifier computes expected data in Python, including validating
the complete source dataset against the seed; neither writer's row count nor
its latest assertion is proof. Each case is isolated in its own local database.

The trace records source-independent context (run/session/generation/goal), seq,
tick_ms, total, completed or null, status, provenance, independent receipt,
snapshot revision and explicit permission. Rows tagged failed indicate positive
proof of data inconsistency with no verified completed count, not a stalled job.
The generic status remains unknown; the explicit reason remains in receipt.
Unknown and cancelled are different. A wrong generation produces unknown for the
requested generation. Real read lock contention also results in unknown.

At t=300 ms, slow and stalled cases are indistinguishable apart from opaque
identity. Observational plateau is a statement about *past* absence of verified
progress, not a prediction of permanent stall. Future progress is collected
before trying any recovery. A delayed, optional single-row retry proves the
transactional safeguard: BEGIN IMMEDIATE; reload task identity, generation,
cancellation, authority, revision and exact rows; only insert if state still
matches the independent earlier proof and a separate retry capability is present.
A second call using the same evidence cannot make another change. Never apply
this DB-specific retry to a game, external app, live account or different task.

Output: summary.json (environment-specific benchmark plus canonical hashes),
frames.jsonl (chronological samples), cases.jsonl (scenario labels and outcomes,
separate from model inputs). Canonical SHA-256 values hash compact normalized
JSON arrays; they are not the byte hashes of newline-delimited files.
