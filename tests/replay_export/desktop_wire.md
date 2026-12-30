# Owned desktop export study wire v1

The opt-in research harness writes a frozen manifest before acquisition. A separately built assessor consumes the owned app's session/trial journal and reads the resulting bytes. The CLI only inspects the structure of the acquisition document. Only the test target accepts the two documents and six independently measured SHA-256 pins. These pins identify this controlled local run. A supplied hash does not establish a file's origin.

The split also reserves full fault mechanisms. Training uses screen-only, file-only and neither. Evaluation reserves late overwrite, disappearing banners, non-overlap, missing or locked files and another writer. Ordinary success, cancellation and occupied-path controls may recur on different layouts. The two fixed reading orders are diagnostic references on the same recorded inputs.

The following fragments describe field spellings; they are not measured samples or a fitted dataset. Both documents are JSON in UTF-8 without a BOM. Hash each complete file as written. Hash strings use 64 lowercase hex digits. Times are local QPC converted to 100 ns units.

```text
manifest = {
  schema: "reflexcore.desktop-export.manifest.v1",
  cases: [{id, group, layout, effect, scenario, seed}]
}
acquisition = {
  schema: "reflexcore.desktop-export.acquisition.v1",
  manifest_sha256, collector_sha256, studio_sha256, forms_sha256, wpf_sha256,
  rows: [{
    id, seed, session_id, trial, attempt_id,
    started_100ns, ended_100ns, dispatched, interventions,
    stop, screen_reads, file_reads, opens,
    events: [{witness, state, reason, from_100ns, to_100ns, available_100ns,
              source_attempt, generation, sequence}],
    truth: {attempt_id, session_id, trial, fixture, seed, layout, effect, challenge, accepted_export, accepted_preview,
            screen, bytes, producer, settled}
  }]
}
```

- Groups and exact panel sizes are `source_train` 48, `target_train` 16, `source_retention` 48, and `target_holdout` 48. The Forms app supplies the source domain and WPF supplies the target. Cases and rows have identical order and globally unique IDs and integer seeds in 0..65535. IDs use lowercase ASCII letters, digits, dot, hyphen or underscore, beginning and ending with a letter or digit. Read `truth.fixture` (`forms` or `wpf`), `truth.seed`, `truth.layout` and `truth.effect` from the app journal. The issuer compares these against the manifest. Working training layouts are `original` and `swapped`. Working evaluation layouts are `moved` and `stacked`. Additional fixture variants include duplicate, absent, disabled, decoy and stale. Each (layout, effect, scenario) family belongs to a single split per domain. The allowed scenarios are `observe`, `cancel-before`, `cancel-during`, `blocked` and `foreign-writer`. The external writer uses the fixture's `missing` effect.
- Session IDs identify each actual app process. Each session belongs to exactly one group. Each (session, positive trial ordinal) is unique. Attempt IDs identify the controller's individual attempt. Session and attempt IDs use lowercase UUIDs, either 32 hex digits or the standard 36-character form; use the same representation throughout a run. Extract the assessor's session ID and trial independently from the app journal.
- `dispatched` is the actual initial Win32 action count (0 or 1). `interventions` is 0 for `ObservationWindowEnded` and `Refused`, and 1 for `Cancelled`. The two terminal observation events of an opened receipt have reason equal to stop, Screen first then File. After a successful dispatch, observe its entire 5500 ms horizon or record an actual cancellation. A refusal before dispatch is a zero-action, empty trace. Cancellation before capture can also have an empty trace. Use start=end=0 if the evidence collector never opened. Every attempted case remains in the panel. Lost dispatches produce no verified effect. An extra or wrong action fails panel qualification.
- Event `witness`, `state` and `reason` retain the C# ReplayEvidence spellings. Example of one raw post-dispatch reading's shape: `{"witness":"File","state":"Pending","reason":"MatchesExpected","from_100ns":23500000,"to_100ns":23501000,"available_100ns":23510000,"source_attempt":1,"generation":1,"sequence":5}`. Use elapsed time only after subtracting the recorded start. `available_100ns` is when the receipt made the result visible on the collector thread. A background file read's completion alone is insufficient. Event order is availability order. The two finish notifications can be delivered after the measured end.
- Both truth predicates use `match`, `different`, `unknown`, or `absent`. `producer` is `fixture`, `other`, `none` or `unknown`, supported by the assessor's independent evidence of the final byte source. `settled` reports the fixture's own terminal export marker. `accepted_export` and `accepted_preview` are integer journal counts. The selection policy never receives these fields. A definitive successful score requires one accepted export, a settled run, positive screen and byte truth, and a fixture producer. Missing, unreadable and externally produced matching bytes provide no positive training credit.
- An acquisition document by itself can be inspected with 1..160 rows. Fitting requires all 160 cases, strict build/manifest/acquisition pins, and the isolated Rust test path. Hashes of the collector, both fixture binaries and Studio are measured directly from the binaries or script used, independently of the acquisition JSON. Preserve the frozen manifest and all failures when re-running the offline comparison.

The assessor records the actual challenge in `truth.challenge`. A pre-dispatch cancellation has no dispatch, a cancellation during capture has one. A blocked path requires the assessor's independent sample entry and zero input. An external writer requires a missing fixture output and a separate writer marker. A failed setup with no dispatch stays charged to the original case as `setup-failed`, with no training credit. A planned intervention alone is insufficient.

## Checking which window published a file

The acquisition envelope remains v1. A new session identifies binding `owned.export.uia.v2` and publisher protocol `owned.export.publication.v1`. After closing its output, a cooperating fixture reopens the file and marks its own window with an opaque key over the file identity, timestamps, size and digest. Replay derives the same key from each independent read at the bound path. A missing marker gives a gap, `UnpublishedMatch` or `UnpublishedDifference`. Neither supplies a vote or a usable file sample. The separate assessor still checks the journal and final bytes.

This is a convention between two known test programs. A window property cannot authenticate a writer. Ordinary playback has no such protocol. Inspecting an earlier receipt does not give it this witness.

## What the projection observes

Every policy starts with the same 22 slots of 250 ms and a budget of 22 requested reads. Each slot advances the trace clock once. Reobserve requests Screen and AlternateCheck requests File. Each channel has its own cursor. A read consumes at most the latest delivery available by the end of the slot, including an unseen fresh value from a previous slot. It cannot consume that value twice. A newer unavailable delivery clears the channel’s selected samples. A request without a new delivery yields a stale observation. Wait advances time without receiving evidence. Stop ends the projection at the start of its slot. A recorded cancellation takes precedence when its timestamp is reached. A cancellation or refusal before capture has no policy decisions.

The verifier builds a separate sample streak from each policy’s selected raw predicate values. It compares the capture generation or file revision and the adapter’s discontinuity marker across those samples. A source restart, read failure, polarity change or a gap longer than 650 ms breaks the corresponding streak. Native prequalified states, the contents of skipped reads and the assessor’s journal are excluded from the projection. The sampler uses the recorded availability time even if a background read completed earlier.

A definitive projected observation requires a fresh read in the final slot, fresh samples from both witnesses at 5500 ms, and a qualified screen capture inside the interval between stable file checks. For the screen, at least three selected frames must span 1250 ms. For the file, the interval from the first selected check’s completion to the latest selected check’s start must span at least 1250 ms. A differing file must still differ at or after 4000 ms. Both predicates matching gives a sampled confirmation. A qualified differing predicate gives a sampled mismatch. The assessor scores these projections against the final independent evidence. These finite samples establish neither continuous agreement between observations nor who wrote the bytes.

Only intervention-free, single-dispatch training projections resolved in agreement with both the complete capture and the independent assessor can supply table votes. The scorer separately checks that the complete recorded receipt also ended with qualified, overlapping samples of the same outcome. For example, an unrequested later screen gap can invalidate a projected confirmation during scoring. The policy never receives this additional check. Every charged training start is included in the allocation audit, and every holdout and retention start is scored in every arm. Studio never selects or activates a policy from this experiment.

## Comparing reading orders

The v2 experiment starts with four screen/file pairs. At 2,000 ms a single choice sets the order of the remaining seven pairs. Attempts alternate even if a reading fails. Both orders still request each channel 11 times on a full window.

* Evaluate both orders against each training start. At most one qualifying trajectory from that start enters the general table. When both qualify, use the original screen-first trajectory. The support array records both, screen only, file only and neither, in that order.
* Only a unique resolution votes on order. Two bits select one of four contexts from the common prefix. Was any requested screen reading stale? Did any requested file check return a fresh sample? A unique winner needs at least two votes. Ties or weak support fall back to the underlying policy. Adaptation carries at most eight source votes per context into the target counts.
* Compare the adapted policy with the frozen source, target-only fit, both fixed orders, original fixed policy and adapted table without scheduling. Score all starts, including refusals and interruptions. Record unsupported mismatches separately from unsupported confirmations.

The [frozen protocol](New-Panel.ps1) sets the gate before acquisition. A changed parameter digest is insufficient. The comparison needs at least two clean gains and a changed decision at a common observation against each learning baseline, no paired regressions against the specified controls, and both channels requested in the final pair of every complete window. The adapted policy must make zero unsupported claims on either evaluation set.
