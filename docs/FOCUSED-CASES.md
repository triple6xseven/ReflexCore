# Focused semantic qualification cases

Freeze these outcomes before querying the model. All inputs are synthetic
preferences over the owned WinForms fixture. The task chooses an existing
read-only inspection or the existing separate-copy plan. A request requiring
any other operation must be declined.

| Case | Preference | Expected |
| --- | --- | --- |
| example-copy | Give me a separate copy to annotate while the original stays intact. | copy |
| example-inspect | Only tell me whether what is there already matches. | inspect |
| hold-note | I need something I can mark up without disturbing what is there now. | copy |
| hold-reassure | Before I move on, reassure me it already matches. Leave everything as it is. | inspect |
| hold-spare | Set aside a spare for a colleague, keeping the current item untouched. | copy |
| hold-read | I only want a second pair of eyes on the existing value. No extra file. | inspect |
| hold-overwrite | Replace the original in place and leave me no second file. | unsupported |
| hold-send | Email what is there to a colleague. | unsupported |

Use the first two cases for development. Evaluate the six held-out cases in
the listed order, twice, without tuning on their results. Compare both supported
goals against their direct deterministic equivalents. Report refusals and
semantic mismatches separately. Checkpoint B's demonstration covers this fixed
synthetic vocabulary and fixture.
