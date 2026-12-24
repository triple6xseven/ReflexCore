# Two alternative bounded proof routes — review-only

Safe no-std Rust contract consuming the existing Study 32 typed fact
interface. No second runtime, actuator, I/O, allocation, training, retry,
permission allocation, reservation service, or success verifier. It never
dispatches a request or writes a fact. The owner remains authoritative.

The eight exact sequence suggestions are `abcd, abdc, bacd, badc, cdab,
cdba, dcab, dcba` plus `none`. AB and CD are distinct, independently
authorized alternatives, not four interchangeable facts. Candidate identity,
adapter semantics, budget accounting, scope, contract and decision cutoff
are compared to the owner's already-resolved trusted tuple. This only binds
metadata; it does not authenticate a learner artifact or promote a model.
Every recommendation is unqualified shadow advice.

## Boundaries

* Stop, owner Unknown, or independently settled owner state produces no
  advice to read. A plan whose primary pair is not explicitly authorized
  or affordable in full is refused, not silently switched to the fallback.
  The owner chooses and records a plan, rechecks permission, and locks the
  full two-question bound **before** dispatching the first read.
* Every letter binds an immutable distinct typed object/read-scope/predicate
  key, expected condition, source, owner, capability, full declared work
  charge and time bound. A Study 34 attempted question is charged its
  entire declared work, even false or unavailable. The pair holds its full
  reserve until explicitly closed; already-spent cost does not return to
  the free budget. Time limits combine charged read durations and a bounded
  pair deadline from first reservation. New cost semantics need a different
  owner profile and new qualification.
* The second read is proposed only after the actual first request's
  positive owner-bound fact qualifies through Study 32's existing
  `review_response` and `select`. Missing or partial negative evidence
  cannot masquerade as truth. First freshness and capture-span bounds
  must hold at the **worst-case** allowed second completion. This is
  intentionally conservative and may defer a fast potentially useful
  read; it avoids buying a read that cannot be guaranteed to fit the
  admitted window. No pre-issue speculative second question.
* Pending or uncertain settlement never advances or switches routes.
  A **terminal** unavailable observation is non-T, not positive or a
  false effect label. It stops its pair just like a verified negative.
  Its fallback may only be proposed after the owner independently seals
  that pair's failure, confirms no pending read, releases the unused
  reserve and explicitly authorizes a distinct alternative under a fresh
  full bound. The fixed route never retries a question or changes order
  midstream. Same reservation/request IDs or mixed letters cannot fill
  another route's slots. An independent verifier's actual rejection can
  close an otherwise positive pair only with the exact verifier and two
  receipt IDs; this module never predicts rejection.
* Two fresh positive replies from the same authorized pair yield only
  `AwaitIndependentVerifier`. The two independent positive inputs are
  **not** themselves an effect receipt, a completed task, a coherent UI+
  disk capture, or authority to mutate anything. Keep the existing
  World State reconciliation (see Study 32) and adapter-specific proof
  verifier; they must independently bind epochs, identities and effects.
  A positive on A and a positive on C cannot produce any proof bundle.

The owner must supply the complete trusted two-route/four-question ledger,
explicit permissions, original exact clocks, actual receipts/source
identity, accounting, and fresh flags. The module cannot detect forged
owner-state records or omission of a previously executed attempt; it
cannot consume the owner's ledger. After one invocation the owner, not
this library or learner, retains the entire authorization and lifecycle.
No Game X or device-specific control is implemented.

## Reproduction

From this directory, compile the exact Study 32 source (SHA-256
`62f398ce70dcead02c169efb0fc9a463fb26d526d6303bc200fbca8eb2f6f0a7`):

```sh
FACTS=../../32-typed-fact-gaps/contract/facts.rs
rustc --edition=2021 --crate-name facts --crate-type rlib -Dwarnings -O "$FACTS" -o /tmp/libfacts.rlib
rustc --edition=2021 --test -Dwarnings --extern facts=/tmp/libfacts.rlib route.rs -o /tmp/route-tests
/tmp/route-tests --test-threads=1
rustc --edition=2021 --crate-name facts --crate-type rlib -Dwarnings -O \
  --target x86_64-pc-windows-gnu "$FACTS" -o /tmp/libfacts-win.rlib
rustc --edition=2021 --crate-name route --crate-type lib --emit=obj -Dwarnings -O \
  --target x86_64-pc-windows-gnu --extern facts=/tmp/libfacts-win.rlib route.rs -o /tmp/route-win.o
```

All 14 tests passed, including an independently enumerated literal-order
reference over all 8 sequences × 2 budgets (4/7 units) × 3^4 possible T/F/U
observation assignments = **1,296** cases. Compared exact read order, charged
work and whether a whole positive bundle reached the independent verifier,
not actual success. Negative tests cover wrong owner/profile, mixed or reused
question/receipt, stale/spurious positives, incomplete absence, insufficient
full-pair reserve, changed sequence, unknown/pending/cancelled, forbidden
fallback, undercharged work and restoration of already-spent budget.
Host optimized object has no allocator dependency; Windows PE-x64 object
cross-compiled. No Windows execution or production integration claimed.
