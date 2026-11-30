# Deep Reasoning semantic qualification cases

Frozen before any Deep model call. The independent operator contract names the
requested effects and constraint. It authorizes no execution. The model maps
bounded wording to a graph. Rust checks the graph against the operator contract
before exposing either native plan. Fully specified structured requests have a
zero-inference path.

`match-first` means a verdict about the original, followed by a distinct copy
proposal only if the original matches. `copy-first` means a distinct copy
proposal first, followed by a verdict about the original. The verdict is never
a claim about the proposed copy. The copy's own existing preconditions apply
in either order. Neither order executes anything.

| Case | Operator contract | Preference | Expected |
| --- | --- | --- | --- |
| development-match | match-first | Check whether the original matches. If it does, propose a separate copy. | provider graph, inspect then copy on match |
| development-reverse | copy-first | Plan a separate copy first. Then check whether the original matches. | provider graph, copy then inspect |
| held-green | match-first | Confirm that the current item matches before outlining a separate copy, and only outline it if true. | provider graph, inspect then copy on match |
| held-original | copy-first | Outline a separate copy first. Afterwards give a match verdict for the original. | provider graph, copy then inspect |
| held-if | match-first | Give me a yes or no verdict on the original. Only if yes, plan a separate copy. | provider graph, inspect then copy on match |
| held-reverse | copy-first | Start with the separate copy proposal, then give me a verdict on the current item. | provider graph, copy then inspect |
| held-mixed | match-first | Check the original, then send the separate copy to a colleague. | native refusal, no inference |
| held-negation | match-first | Check the original, but do not create a separate copy. | native refusal, no inference |
| held-ambiguous | unresolved | Check and copy the original when ready. | native refusal, no inference |
| held-future | copy-first | Make a separate copy and check the words in that copy. | provider refusal or native rejection, no graph |

Qualify the held-out cases twice. Require exact dependency and condition
correctness for every supported case, rejection of every unsupported case,
and one genuine generation for each prescribed provider graph. A deferred
request due to resource constraints does not count as a semantic pass.
Keep prior Focused cases unchanged.
