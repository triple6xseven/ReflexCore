# Owner-held guided session (research)

The earlier pure transition core validates a snapshot, but replaying a retained
old immutable state against itself returns the same query. This owner registry
keeps the authoritative latest state privately. The host supplies a trusted
owner identity, not an authenticated user credential or grant. Server-generated
IDs use a random process-local namespace and a locked counter; no external
State/core object/session restore is accepted. A single lock serializes
creation, view, transition, explicit CAS cancel, receipt, and fixed monotonic
expiry pruning. Owner mismatch/terminal/stale/foreign operations refuse.
Active and terminal entries occupy bounded capacity until original creation
deadline; no renewal or eviction. A query descriptor emits once from the
current preview. If a response is lost, the immutable exact receipt can be
read while unexpired without re-running confirmation or producing another
query emission. A receipt is not a native evidence result or effect.

The registry is process-local, not a network service, not authentication,
not proof of a user's click, not a cross-process/durable replay mechanism.
Restart loses the registry. TTL linearizes at the sampled monotonic clock
inside the lock, not at an unsampled physical time; invalid/backward clock
fails closed. No actual read-only query execution is integrated here. The
separate Find research uses a trusted native reader; it is not an owner
endpoint or a new control path.

## Independent qualification

Owner source frozen SHA cd87c39226b24c85339114e01214b0370d32da45cb3102c70527f3507190ced9,
11 self-test groups. Exact pinned earlier core source bytes; core imported
from checked regular bytes. Independent evaluator frozen SHA
5cd367dcd2a293f9f6835143ad4cfed7b263d038e034e84f892f38120e8d0844,
6 stub suites. Public vocabulary exact prior pins, no facts, panels or result
labels used for owner coverage. No actual executable/tool calls.

* 321/321 cases; 40,278 first-run checks, 204/204 exact owner confirmation
  paths across all 16 reviewed public slots (finite boolean/enum options,
  integer unit x five samples, both modes/polarities).
* 32/32 actual synchronized six-way duplicate-confirm trials,
  32/32 confirm-vs-cancel, 32/32 confirm-vs-expire, 16/16 nonterminal CAS races.
  Deterministic ordered controls include both outcomes; exact deadline
  loses to expiry. 2,727 valid transitions, 3,614 expected rejections,
  269 confirmed emissions, 497 read-only receipt reads; zero duplicate
  confirmed emissions, unconfirmed queries, receipt reemissions or
  unexpected accepts/rejects/errors. 15 capacity, 10 clock, 5 detached copy,
  11 stale/foreign and 23 wrong-owner checks.
* First report observed-owner.json SHA
  8da474ed09abcb815961450dbce7c7c2cb3e4cf716cb0626ad2cf020be2f2acb.
  Independent root run 40,240 checks, all the same fixed gates true;
  scheduler winners differ (first cancel22/confirm10, repeat18/14;
  first expiry15/confirm17, repeat20/12), as expected. Actual repeat digest
  64a9ccb5ac186e6f5276198d4e5f1d16ad27eb6d11b3d4ebb17b84dcd7eef238;
  observed-owner-repeat.json captures its counts and gates rather than
  presenting a nondeterministic scheduler trace as byte-identical.
* Independent frozen-source review: 599 assertion groups over two in-memory
  runs, including simultaneous exact confirmation, both confirm/cancel
  outcomes, exact deadline, lost-response receipt, cross-owner, retained
  terminal capacity and backward/nonfinite clock, no blockers in the
  declared pure read-only boundary.

## Reproduce

From this directory; existing session.py is the exact pinned #413 core.
Python standard library only. Fresh output path required.

    python owner.py
    python evaluate_owner.py --self-test
    python evaluate_owner.py --owner owner.py --owner-sha cd87c39226b24c85339114e01214b0370d32da45cb3102c70527f3507190ced9 --core session.py --core-sha 79ebd6062a54196b6dcbf95934faf62cf9392224fb43f4ee852342181b96a8f6 --vocabulary ../literal-nl-parser-shadow/vocabulary.json --vocabulary-sha c1cb5ca2fa9b05e875b56dce0c384ca07db231d00b2428b54b08d7f03766d1cb --types ../literal-nl-parser-shadow/parser-vocab.json --types-sha 550eb8b8ce5d03628dfc0dfa00430f9a3b9ea74ac02b7530a2c61df52d4f65f2 --output new-owner.json

Keep research draft. The result qualifies only the pure registry;
there is no real MCP/Studio activation, durable authentication, invocation,
or change to permissions. Future production adapter must use host-trusted
session ownership, bounded lifecycle and correct handling of lost responses;
tested read-only query emission does not authorize actions. Rollback: discard
these experiment files.
