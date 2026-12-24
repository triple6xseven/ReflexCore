# File adapter: value of a fresh inventory

An offline matched-branch measurement, not an engine patch. Inputs, directories, work orders and goal content are generated locally. No user files, app access, game control, network, model calls or platform-specific privileges. Python 3.10+ standard library.

## Reproduce

From this directory:

```sh
python3 -B file_voi.py --out proof
python3 -B common_gate.py --in proof --out common
python3 -B -m unittest -v test_file_voi.py test_common_gate.py
```

All stored receipts are deterministic. Another full run produced byte-identical physical row and witness files; six test IDs also matched with physical branch creation order reversed. Source inspected on upstream main `876a17c52a0aea6b606e592926479a16480b7e88`; this independent fixture does not install or run the product.

| Artifact | SHA-256 |
| --- | --- |
| Frozen outcome generator `file_voi.py` | `f70dc7cf9935599ffad2489dbbb92a7ae364d4b4f402d6f4503f190570d62fbb` |
| Permission-only arm records `proof/rows.jsonl` | `f14057f6296fe69d0e32874c12c4f34bf89366b54532a15641bc411e686a316a` |
| Raw physical witnesses `proof/witness.jsonl` | `5e76c0582a4724ebdadebad9980f76fa6f83a45e13c5bd522cdf363685f4b564` |
| Common gate transform `common_gate.py` | `d4aa1816769a89e512907b4c7ae6fc1887af2e80ff36c2890ae05b0759188ce5` |
| **Use these** common-policy rows `common/rows.jsonl` | `802be355ef13f8b78024271aadbefcef4f66aa643858eddde433f82c9303d58e` |

## Design and units

The 320 episode IDs are fixed: `file:0` to `file:319`, RNG seed `0x31F120261224 + index`. A whole episode is either train (0–127), calibration (128–191) or eval (192–319); never split its two physical branches or individual reads. The File and SQL adapters are separate **constructed distributions**, not sampled production traffic. New RNG seeds are not evidence of qualitatively novel maps or features.

Each branch independently creates an equivalent source directory, old path plan, immutable goal digest manifest, completed destination subset and five predecision observation attempts. We physically read each available destination snapshot; a missed attempt is unknown, not zero. Each branch has exactly the same prestate content/filename digest, goal and predecision features. Then perform one **previously unattempted**, bounded, already approved batch of the outstanding work items. The continue branch uses cached source names; the fresh branch may pay to enumerate and digest the current source, replacing only the in-memory paths of *the same* already authorized items. It does not retry/overwrite an earlier write; destination creation is exclusive. Absent/corrupt sources are not turned into arbitrary replacement files; ambiguous fresh matches are not used. If a scan is over budget or unavailable, the old plan is used, and the attempted scan remains charged. All filenames and directories are owned by the fixture. The example is not a secure general-purpose arbitrary-directory walker and does not model concurrent changes during enumeration.

The terminal witness does not accept a writer's claimed success: it reopens files, constructs expected contents independently from seed and objective, checks all SHA-256s, and rejects corrupt or extra files. A coherent but incomplete goal is a real observed fraction; an unavailable terminal witness yields null on both arms. Completion and costs are distinct. **Costs are fixed logical units, not elapsed time/energy.** One request to inventory costs one unit even if it fails; accessible enumeration additionally costs 1 + number of actual entries listed, each file read or copied costs 1 + ceil(bytes/256) for I/O. A missing source probe costs one unit. Persisted row costs divide by 1024. Common setup and independent evaluation reads are excluded symmetrically; no claim that real directory reads cost this much. The estimate feature uses the *historical* plan-time inventory, not an uncharged fresh lookup. Both measured costs remain known even with unknown terminal completion.

Model inputs, in order: last verified completion fraction (0 only as a placeholder if no known observation), number of trailing equal adjacent observations/4 (unknown breaks), age of latest known observation/20 (1 when missing), plan age/64, previous refresh count/3, plan-time estimated inventory I/O/1024, unknown share of five attempted observations, and goal cardinality/12. Ages are logical ticks. Hidden source movement/missingness, future availability, terminal metrics, IDs, paths, and content hashes do not enter these features. Movement likelihood correlates with plan age by construction; ship no learned coefficient without different environments and real acceptance.

## Common-gate correction and counterexamples

Physical branch eligibility originally meant explicit owner permission. A separate stricter gate, fixed before policy evaluation, additionally requires the last measurement attempt to be known, computed from the actual retained history (never guessed from an encoded feature or terminal label). It excludes 44 otherwise-permitted requests; the candidate falls back to the physical continue arm with its actual costs, not a fictional free result. This is postprocessing of the measured counterfactual outcomes; not a third execution. Unsuccessful/partial requests among still eligible samples keep their full measured costs. The original receipts are retained for independent reconstruction. `common_gate.py` works with only ID, predecision authority and history from the sidecar; a test removes every other sidecar field and permutes outcome content without changing the gate. Across 320 jobs, 216 are eligible under this common gate; eligible plus verified counts are 87/128 train, 44/64 calibration, 75/128 eval. Ineligible jobs must still be represented in evaluation coverage. A known latest sample does **not** by itself establish the full Study 30 chronology, owner freshness, independent authority or a live action permission.

A deterministic four-item example presents the *same* eight predecision features with two different physical states: healthy continuing finishes 4/4 with lower cost than refreshing; after two hidden renames it finishes 2/4 while refreshing finishes 4/4. The benefit cannot be inferred exactly from those observations. A duplicate source matching the same digest is a different negative test: refreshing avoids ambiguous selection and completes only 3/4 while the known healthy cached path completes 4/4. These examples test causal and safety boundaries, not prevalence or effectiveness in a game. No cross-domain transfer, Game X learning, deployment or installation is asserted by this adapter alone.
