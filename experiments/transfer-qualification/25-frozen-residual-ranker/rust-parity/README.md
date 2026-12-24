# Portable Rust parity bridge — study 25

Research-only independent feature extraction and ranking on a pinned disposable
generated panel. No storage access, policy activation, fitting, live adapter,
or production code. The loader bounds the input to 8 MiB and 1,024 cases, requires
the caller's exact expected SHA256 before parsing, and refuses duplicate case
IDs, wrong graph/order, nonfinite or over-bound coefficients, unnormalized
features and wrong schemas. The two current observations must be the fixed
scope-multiplicity selector in order; an empty observed list remains valid.
The bridge does not attest that observations were acquired legitimately or
that the pin came from an independent review: those are study boundaries.

The 22 feature positions are printed in the report. Internally independent
bitset transitive closures and the explicit mixed mask derive the overlapping
closure counts, observed missing and disagreement groups. MLP score is the
frozen 13-feature prefix, warm residual adds a 22-term dot product, scratch is
the dot product alone. Expansion summation checks cancellation/half-even
rounding; the tanh implementation remains a platform-dependent numerical
boundary. All six lexicographic orders are evaluated; exact Python/Rust
argmax mismatch is a failing diagnostic, not hidden by a tie tolerance.
Results use a 1e-12 numerical tolerance and require exact feature bit and
selection parity. No inference-time or Windows runtime performance claim.

## Reproduce

From this directory (assuming it is nested inside study 25), with Cargo able
to resolve the pinned dependencies and with generated files outside Git:

```sh
cargo test --locked
D=$(mktemp -d)
STUDIES="$(cd ../.. && pwd)"
PIN=$(python controls.py "$STUDIES" "$D/control.json")
cargo run --locked -- "$D/control.json" "$PIN"
```

The Python control regenerates 144 historic synthetic cases and independent
reference scores using a fresh disposable random MLP and linear coefficients.
They are **not trained models**, physical effects or new holdout cases. Its
2,592 scores, 864 order vectors and 432 model choices matched bit-exactly
(see control-parity.json).

For the actual study, use the parent experiment's documented
`--rust-input "$D/new-panel.json"` option to regenerate private base
and trained coefficients and the fresh evaluation panel. Then run:

```sh
cargo run --locked -- "$D/new-panel.json" 3f1f867beb612dbb5946cbc177ddad77ce8bba1269659fe6143cf07c3d4b125b
```

That exact frozen input produced 128 cases × 6 orders × 3 ranker scores =
2,304 scalar scores, all exact in this Linux/Python/Rust environment.
16,896 feature scalar entries matched bit-exactly, and zero choices changed.
See study25-parity.json. Other platforms may differ in elementary functions;
rerun the bridge rather than claiming universal bit identity.

Ten Rust tests cover exact extraction, ordering and observation shape,
normalized bounds, cancellation, half-even rounding, finite coefficients,
schema/digest/size, duplicate cases, absent or reordered orders and forged
reference values. Keep all generated panel files, actual model artifacts and
target/ outside Git. Only source and aggregate parity reports belong here.
