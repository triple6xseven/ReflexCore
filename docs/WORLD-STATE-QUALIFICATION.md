# World State Engine 0.8.4 qualification

The Windows fixture qualification connects existing components through the
normal operator boundary. The read-only preview observes its own fixture, tracks
and reconciles the current generation, and proposes the registered four-step
copy route. The preview exits and removes its artifact. A separate request
uses the same queue path as Studio. The test operator reviews and approves the
exact request. The runtime creates a new fixture and publishes an independent
output. The terminal record is checked for the actual task, attempt, step count
and result. The harness reopens and compares the original and derived files
byte for byte, independently of the queue receipt.

Run from the source root on an unlocked Windows desktop with the existing
`psutil` and `pywinpty` test environment.

```powershell
cargo test --locked
cargo build --locked --release
python tasks/Test-WorldStateQualification.py --pairs 12
python tasks/Test-WorldPlanning.py
cargo test --locked live_ambiguity_does_not_retire_generation -- --ignored
powershell.exe -NoProfile -STA -File tasks/Test-Handoff.ps1 -WorldStateQualification -CrashDuringTerminalMove
```

The paired runner uses the same queue, WinForms background adapter, four steps,
suffix, exact review, synthetic approval and independent readback in both arms.
Fresh destinations are unique to each trial. The preview arm adds a live preview
before submission. A test fixture invokes the same queue approval method as
Studio. Human deliberation is zero by design and is separate from measured
review and approval processing. The queue execution interval includes the
runtime's verification and terminal commit. The independently timed external
readback reopens both files after the receipt.

Live checks include a satisfied predicate with an empty plan, the four-step
proposal, separate approval, actual terminal output, expiry, replacement,
retirement, frame supersession, conflict, missing and locked disk data,
ambiguous ownership, stalled observation and recovery, cancellation before
approval and during running composition, and replay and altered-report refusal.
A wrong source byte is injected only in a copied fixture script. Its real save
is visible to the independent verifier, and the attempt fails with no derived
output. The crash-boundary test kills the owned supervisor after the worker
produces verified evidence and before terminal commit. Two recovery passes keep
one interrupted unverified record and preserve the pre-existing outputs. The
worker is never automatically rerun.

The release tests use real Windows reads and a synthetic operator, with no
production grants. Pass --baseline with the qualified prior executable to check
normal and SDK-admitted experience and refusal of a revoked SDK package. Both-false agreement, cross-session and cross-generation
evidence mixing, identity loss between individual UI and disk reads, alternate
graph ties, terminal derived-byte mismatch and deterministic clock edge cases are contract tests. Inspection is
limited to the owned WinForms fixture; this qualification establishes the
boundary between diagnostic proposals and separately authorized execution.
Reports provide no reusable authorization, and a satisfied predicate says
nothing about whether a mutation was performed. Sampling can miss child
processes and transient focus switches. See the [measurements](BENCHMARKS.md#084-world-state-qualification).

## 0.8.5 first implementation checkpoint

Introduce a read-only typed router decision over the existing deterministic
Reflex path. Use trusted scoped World State states, reconciliation and Goal
outcomes as inputs. Retain the existing authority checks and executor.
Qualify the following policy as the first small checkpoint before introducing
a model or connecting a route decision to dispatch.

- A fresh supported plan or satisfied goal stays on the deterministic path.
- Expiry, provider timeout or missing evidence permits one bounded refresh of
  the same owned scope, using the existing 650 ms UIA request, supervisor
  allowance and property TTLs. Cancellation, lost ownership or a replaced
  generation invalidates the original decision. Never widen the target.
- Persistent disagreement, incompatible evidence and unsupported graphs return
  explicit refusal or escalation. A well-scoped supported request that
  deterministic planning cannot resolve may be marked as needing additional
  reasoning. The first implementation records that outcome with a zero-token,
  zero-model-call budget. A later checkpoint can qualify higher budgets and
  reasoning paths separately.
- Emit stable reasons for satisfied, ready, refresh required, ambiguous owner,
  retired generation, conflict, insufficient evidence, capability denied,
  unsupported goal, reasoning required, budget exhausted and cancelled.
  Test those decisions independently of execution, repeatability and resource
  bounds. A route advisory never creates approval.
