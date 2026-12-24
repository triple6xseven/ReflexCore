# Owned training admission (research only)

The `admitted_training` section of `learning transfer benchmark` v8 exercises
an actual closed producer-to-fitter path alongside the legacy compatibility
study. It does not expose a new command that accepts externally claimed
training evidence.

* `fixtures::run_owned_episode` creates a private, non-deserializable receipt
  after the actual owned fixture executes. The terminal witness is minted
  at the read that returned Match/Mismatch, not by inspecting a serialized
  episode afterwards. A cancelled read before acquisition is not a witness.
* The issuing allocation is fixed to ordered TRAIN case ordinals and a
  known in-process teacher or the previously fitted admitted candidate. Autonomous batches pin both the collector capsule and its exact lineage; a different parent cannot claim them. The
  sealed batch checks exact case, policy, environment, split, and actual
  terminal witness. It retains all charged attempts and identifies the
  actual selected representatives. Unsupported or incomplete attempts
  cannot produce votes.
* The new fit path uses the bounded existing table fitter; the inactive
  capsule is still portable through the existing inspect/run-fixture CLI.
  Admission lineage is a separate private, non-deserializable in-memory
  capability. Reimporting an exported capsule, audit report, causal v2
  envelope, or legacy corpus cannot reconstruct that capability.
* Effective configuration identity is policy-independent. Two different
  episode IDs of the same resolved fixture configuration cannot contribute
  two votes along a lineage. The sealed batch uses the first verified
  representative deterministically, checks conflicting resolved outcomes,
  and keeps all paid trials. Repeating the same logical case plus policy
  revision is rejected even if it yielded no witness. A new policy can
  retry a previously unresolved configuration, but not multiply support
  from an already credited configuration.
* The bounded ledger accumulates all admitted logical attempt keys, even
  those with no final readback. A complete zero-witness batch updates the
  accounting ledger for an existing candidate without changing its artifact
  or fit generation. The first candidate requires at least one verified
  configuration. Invalid or over-budget batches leave the previous
  candidate unchanged. A batch that is reused by separate comparison arms
  is shared evidence, not independent support.
* The actual benchmark uses the same 48 Source/16 Target teacher resets
  already collected for the older study. It then freezes the admitted
  adapted candidate, executes 8 new Target TRAIN ordinals and refits with
  the new independently resolved configurations. No extra held-out run is
  used to qualify the new admitted path; behavioral equivalence to legacy
  fitting is measured separately from capsule identity and generalization.

The legacy raw JSON `fit` CLI remains a descriptive, inactive synthetic
compatibility interface. It does not authenticate origin, and a policy-
salted episode ID is not independent evidence. The new in-process gate
does not authorize an external adapter, persist a cross-process replay
ledger, or establish that a dispatch caused the effect; the actual fixture
readback establishes only resolution of the pending-effect predicate.
A separate trusted adapter and durable admission protocol are necessary
before real Game X evidence can enter training.
