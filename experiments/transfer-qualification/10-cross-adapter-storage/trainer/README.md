# Storage-repair-v3 portable decision trainer

Scoped disposable trainer and selector for the predeclared cross-adapter
storage-repair fixture study. Reads an explicit bounded JSON file and prints
JSON legal heldout choices. Does not execute repair operations, acquire
outcomes, access SQLite or actual filesystem fixtures beyond the single input
file, activate a model, dispatch input, persist parameters, call an external
provider, or read old checkpoints. The orchestrator owns fixture acquisition,
independent verification, outcome accounting, paired comparisons and
provenance. This artifact alone cannot certify that incoming training labels
were actually measured or that feature arrays contain no hidden future facts.

Exact P0 head fbf0894e501446ef4a9635080a7ce56482caf190. The original
`contract.rs`, `model.rs`, `neural_runtime/dense.rs` and `replanning.rs` were
compared independently against Git objects byte-for-byte, with their hashes in
P0-SHA256SUMS. No P0 source modifications. New protocol implementation resides
in `src/trainer/protocol.rs`, CLI in `src/main.rs`.

## Build and run

Rust stable with pinned dependencies already in Cargo cache:

```sh
sha256sum -c P0-SHA256SUMS TRAINER-SOURCE-SHA256SUMS
cargo test --release --locked --offline
cargo build --release --locked --offline
./target/release/reflex-transfer-portable INPUT.json > decisions.json
```

The separately built host release binary was `storage-repair-v3-trainer` (Linux x64,
SHA-256 cca4d5644687441224b1ce01bc964dae7c27edb7f8bbde7245fce2dee2594769).
Same host success verified; build from source on other platforms. Error
messages go to stderr with exit status 2; no result on malformed input.
CLI accepts exactly one path and limits input to 8 MiB.

## Wire contract (strict fields)

```json
{
  "schema": "storage-repair-v3",
  "families": [
    {
      "family": 0,
      "source_train": [
        {
          "observation": {
            "id": 123,
            "panel": "SourceTrain",
            "candidates": [
              {"id": 0, "legal": true, "features": [0.5, 0, 0, 0.75, 0.2, 0.3, 0.5, 0.25]}
            ]
          },
          "chosen_id": 0,
          "witness": {"status": "Verified", "metrics": [0.5, 0.25, 0.2, 1]}
        }
      ],
      "target_adapt": [],
      "source_test": [],
      "target_test": []
    }
  ]
}
```

Illustration is abbreviated; actual input **must** contain families 0 and 1,
128 SourceTrain episodes, 32 TargetAdapt episodes, 64 SourceTest observations
and 64 TargetTest observations per family. Every observation must contain six
unique legal candidate IDs 0–5, all eight finite normalized features, and
zero single-decision prior progress/stall. Panel values exactly match array
provenance. Case IDs must be unique across both families and all panels;
caller ensures a new namespace relative to prior studies. Training arrays
are in original ordinal order; chosen ID must equal ordinal mod 6 (legal IDs
sorted, regardless of vector order). Valid holdout observations accept only
id, panel and candidates — including below candidate object level. Unknown
or Interrupted witness contains only status, no metrics; Verified metrics
must be four finite normalized values and binary stopped. No old weights
or extra keys accepted. Zero verified samples results in 0 applied epochs,
unchanged weights, and an explicit receipt rather than fake fit success.

The predeclared training source and target-adaptation receipt arrays are
converted through original P0 Episode::training_sample. Fresh seed
20261224 + family, source fit 64 epochs, target-scratch fit from same fresh
seed and target-transfer fit from cloned source model, both 64 matched
target epochs from the same verified samples. All families' fits finish
before any test selection. Scores utility progress - (time + resource)/4 -
stopped. Stable lower candidate ID on exact score tie through original P0
retain/replace function. Heuristic uses coverage + freshness - effort -
demand - uncertainty, only legal candidates. No training on holdouts.

Output has `schema`, two `families` sorted by family number, each with
`family`, `training` and `arms`. Training includes `source`,
`target_scratch`, `target_transfer` count/hash receipts and initial model
hash/seed. All five arms (`heuristic`, `untrained`, `source_frozen`,
`target_scratch`, `target_transfer`) contain `source_test` and
`target_test` arrays in input holdout order, each item exactly
`{"id": <u64>, "chosen_id": <u8>}`. There are no heldout labels, metrics,
live actions, or claimed outcomes in output.

Receipt digest canonical encoding matches P0: panel byte 0/1/2/3, case ID
u64 LE, count u8, candidate id/legal u8 then eight feature f32 little-endian,
selected id u8, evidence tag 0 Verified/1 Unknown/2 Interrupted, four metric
f32 LE only if Verified. ID hashes ordered concatenated little-endian u64,
weights exact original P0 row-major f32 bytes. Counts/receipt hashes confirm
both target fits use matched sample evidence/order, but do not validate
external label acquisition.

## Qualification

15 release tests pass (10 exact copied P0 tests and 5 new protocol tests).
Malformed schema, old weights, duplicate ID/family, mixed panel, illegal or
duplicate candidate, out-of-range values, nonbinary stopped and wrong cyclic
training choice are refused. Test outcomes and metrics on unverified
training witnesses are refused; all missing source outcomes leave source
weights unchanged. Stable ties and illegal exclusion tested.
The included `the generated dummy smoke fixture (not published; actual study input is ../results/training-and-holdout-observations.json)` is an entirely dummy numeric contract
fixture, NOT the actual SQLite/filesystem study: 576 cases with 2x114
verified source and 2x28 verified adaptation labels. The release executable's
same-host smoke decision report repeated byte-identical (SHA-256
5ff0cb532f5d05a491b7630605d562b97c4131a9511cfcf3ef68d8b160593293).
Use the real orchestrator's predeclared acquisition fixture and independent
post-fit execution for the actual study; no utility improvement, live
transfer, storage repair guarantee or product admission claimed here.
