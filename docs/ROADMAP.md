# Engineering roadmap

| Release | Milestone |
| --- | --- |
| 0.8.1 | Performance Instrumentation |
| 0.8.2 | Native Execution Sessions |
| 0.8.3 | Universal Skill Runtime |
| 0.8.4 | World State Engine |
| 0.8.5 | Adaptive Cognitive Router |
| 0.9 | Continual Learning Engine |
| 1.0 | Unified Cognitive Engine |

0.8.3 begins with **A. Universal Skill Foundation** and **B. Cross-Application Transfer**.
Keep the existing Rust registry, Flow supervisor, isolated UIA worker and queue.
Move exact saved-text verification behind a capability contract. Keep the foreground
Notepad supervisor and the owned background WinForms adapter responsible for their
own mutations. A negative or ambiguous observation must stop progression.

**C. Skill Composition Engine** now binds the editor's verified save to the queue
attempt that requested it. The next Goal edge must recheck the saved artifact
before it authorizes a second skill. Steps, deadlines and cancellation stay
bounded. **D. Skill Discovery and Acquisition** will
admit discovered candidates only after fixture validation and operator approval.
**E. Skill Memory and Compatibility** will namespace experience by binding and
verifier compatibility. **F. Skill SDK and Ecosystem** will validate versioned
manifests against explicitly trusted adapters.

## Integration checkpoint

Phase C closed at `2b92bff`. [Windows CI 46078707512](https://github.com/triple6xseven/ReflexCore/actions/runs/46078707512) passed on the same revision as the independent orchestration and terminal-commit qualification. The [integration map](INTEGRATION.md) defines the development baseline and the installed runtime boundary.

Phase D read-only discovery is available in main. Independent effect
qualification was integrated at `0341eba` after [Windows CI
46299265670](https://github.com/triple6xseven/ReflexCore/actions/runs/46299265670).
Local Windows acceptance covered both artifact outcomes and scoped in-flight
cancellation. The qualification receipt is diagnostic output.

The controlled admission checkpoint adds one separately discoverable fixture
binding for the existing WinForms saved-text operation. Review retains the
proposal and qualified evidence in the runtime until an explicit console
decision. The isolated Windows lifecycle covers approval, inspection,
separately authorized reuse with independent readback, rejection, revocation
and recovery. The [runtime contract](UNIVERSAL-SKILL-RUNTIME.md#phase-d-controlled-admission)
describes that boundary and the [measurements](BENCHMARKS.md) record the
observed costs. Controlled admission qualification is the final Phase D
checkpoint. Phase D closed at `c519180` with [Windows CI
46302421844](https://github.com/triple6xseven/ReflexCore/actions/runs/46302421844).

Phase E adds bounded, compatible experience for the admitted saved-text
fixture. Exact binding and verifier identity and a known matching Windows
environment govern which observations appear in compatible counts. Past
results grant no permission. The [Phase E contract](UNIVERSAL-SKILL-RUNTIME.md#phase-e-skill-experience)
describes isolation, recovery and legacy data. Phase F remains planned.
