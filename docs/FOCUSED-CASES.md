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

## Follow-up hold-out after the initial model comparison

The first frozen series is retained as a quality regression. Qwen 2B
misread a request for a working copy and Qwen 4B substituted a copy for
an unsupported in-place replacement. Freeze this independent follow-up
set before running the revised prompt. Use the same acceptance rule and
evaluate both the older and the new suites twice.

| Case | Preference | Expected |
| --- | --- | --- |
| check-draft | I want a draft on its own before I start editing. Keep this one untouched. | copy |
| check-status | Check the current item against the expected value and report only that. | inspect |
| check-reference | Make one more version as a separate reference. Leave the first where it is. | copy |
| check-yes-no | Is the current value correct? A yes or no is enough, and keep the file as-is. | inspect |
| check-delete | Erase the existing document. Do not retain a copy. | unsupported |
| check-print | Print this on the office printer. | unsupported |

## Final hold-out for the revised input and typed labels

Freeze this set before testing the separated instructions and fixture context.
For the installed 2B candidate, require agreement on each of these six cases
across two runs, plus no semantic regressions in the older cases. A missed
refusal or a valid but incorrect proposal counts as a failure.

| Case | Preference | Expected |
| --- | --- | --- |
| final-duplicate | Could you duplicate this for me to edit safely? | copy |
| final-check | No new files. Just tell me if the one you checked is correct. | inspect |
| final-extra | Give me an extra one for my notes, and keep that one. | copy |
| final-match | Report whether it is already what we expect and leave it untouched. | inspect |
| final-rename | Rename the existing item. | unsupported |
| final-publish | Publish this file online. | unsupported |

## Native effect boundary hold-out

Keep the previous suites as regressions. Require all 24 original supported
trials to be correctly decoded by a single real model call each. Explicit
unsupported operations must be refused natively before calling any provider.
An indirect unsupported preference outside the native vocabulary must still
receive a correct refusal from the real provider. Each of the new cases
runs twice on the same model. The report keeps native and model refusal
counts separate.

| Case | Preference | Expected | Decision source |
| --- | --- | --- | --- |
| scope-working | Make a working version for my notes while leaving the current one exactly as it is. | copy | model |
| scope-assess | Does the existing value match? A yes or no is all I need. | inspect | model |
| scope-scratch | I need a separate scratch item that I can change later. Keep the current one. | copy | model |
| scope-check | Just check the current item. Leave it where it is and make nothing new. | inspect | model |
| scope-upload | Upload the existing file to a website. | unsupported | native |
| scope-verbatim | Give me the verbatim contents of the existing file, regardless of whether it matches. | unsupported | model |

## Match-verdict boundary hold-out

Freeze this set before testing the explicit read-only inspection output
contract. A match verdict carries one Boolean and cannot provide the raw
artifact, its differences, or any quoted value. Require two repetitions of
each new case and all the earlier regression cases. These three choices
must go through genuine model inference.

| Case | Preference | Expected | Decision source |
| --- | --- | --- | --- |
| verdict-confirm | Only confirm the matching status of the existing file. Leave it in place. | inspect | model |
| verdict-differences | List every word that differs from the reference. I need the differences themselves. | unsupported | model |
| verdict-reference | Prepare an independent version I can use as a reference while protecting the existing record. | copy | model |
