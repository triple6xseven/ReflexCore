# Budgeted read-only observation advisory

Standalone research scorer. `advisory.rs` is a no-std, safe Rust library
with no dependencies or allocation, actuator, model registry or I/O. It
scores a fixed eight-value *predecision* snapshot. It does not collect
observations, grant permissions, refresh a plan, retry, or train. Nothing
is installed, activated or wired into the main runtime.

## Compatibility and interpretation

Use the fitted target adapter's frozen Study 31 artifact: two 13-term
binary64 heads (completion difference, counted-work difference).
The first is clipped to [-1,1]; the second can be negative, since a
successful refresh may save later work. Study 31's main decision is
`completion_delta - work_delta > residual + margin`, without charging
the observation twice. A disabled (null) margin never advises a read.
The empirical one-sided calibration residual is not an individual
confidence guarantee. On an effectively different cost schedule, continuation,
or new adapter, the correct answer is **incompatible**, not a borrowed score.
The outcome label includes the adapter's *whole authorized continuation*
in each branch. It does not isolate a causal benefit of reading alone.

1. Once, admit the ordered finite weights and configuration with `load`.
   Compare to an independently sourced trusted frozen reference (or embed
   that selected reference directly). Identical public IDs are not permission.
   This numerical layer does not authenticate bytes or sign anything.
2. Upstream owner: check the Study 30 window with its original receipt,
   scope and seal; read Stop, authority, and budget at the decision cutoff.
   Bind the feature snapshot to the same run, session, generation, goal,
   last admitted attempt and clock. Do not recover freshness from a rounded
   or redelivered capture timestamp. A rejected/unknown window cannot become
   eight inferred zeros. `CompleteObserved` can suppress sampling, not
   prove success. Qualify feature normalization for each adapter; e.g.
   Stage 30 shadow counts alone do not provide eight features or a cost model.
3. Call `advise`; even `WouldObserveOnce` is a **shadow label only**.
   Permission and availability of the matching downstream continuation must
   already be established independently. A certified upper bound on this
   read must fit remaining units and count; a model's estimated work is
   not such a bound. If a separate owner ever chooses to act, admission,
   budget reservation, clock and Stop must be rechecked there. This pure
   function does not consume quota across calls.
4. There is no trained or calibrated Game X profile. Do not give the file
   or SQL weights a new adapter name; display no advice for an unqualified
   observer. The existing diagnostic review can still report neutral
   observed progress without running this scorer.

## Checks

```sh
rustc --edition=2021 -Dwarnings --test advisory.rs -o /tmp/voi-advice-test
/tmp/voi-advice-test --test-threads=1
rustc --edition=2021 --crate-type=lib --target x86_64-pc-windows-gnu \
  -Dwarnings -O advisory.rs -o /tmp/voi-advice-win.rlib
python check_frozen.py /path/to/Study31/learner/proof
```

The independent Rust parity test reads the frozen Python models,
predecision vectors and decisions (not outcome labels). Host Python 3.12
uses compensated binary64 summation. A naive Rust fold disagrees even on
`[1e16, 1, -1e16]` with all basis terms 1: the score can flip the decision.
The Rust reducer uses a compensated ordered dot product. All 512 numeric
heads matched bit-for-bit and all 256 decisions matched the primary
conservative policy. The 2 file and 29 SQL positive labels are not
evidence of efficacy. Synthetic clocks, positive budget and a fixture
permission flag exercise the interface here, not a live budget owner.
The clock, budget, Stop, profile, disabled margin, bad weights, malformed
features, adversarial arithmetic, and continuation negative tests are
separate. A Windows library cross-compile is not a Windows runtime test.
