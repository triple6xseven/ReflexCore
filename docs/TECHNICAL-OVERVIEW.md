# ReflexCore technical overview

ReflexCore is a local-first AI agent runtime for Windows. My goal is to make it possible to verify what actually changed, rather than relying on a success message. The Windows beta pairs a native Rust runtime with a desktop control surface for supervised workflows, such as checking a handoff folder or reviewing a file operation. The research program extends that execution model toward reusable skills, structured world state and adaptive decision-making.

- **Try the Windows beta** on Windows 11 x64. Start the basic Agent demo without an AI model and inspect its outcome in the queue. Optional Ollama features and the CS 1.6 add-on have separate requirements. [Downloads and setup](WINDOWS-DOWNLOADS.md)
- **Evaluate development progress** using the catalogue for availability, the measurement records for qualification, and the roadmap for research milestones. [Capability catalogue](FEATURES.md) · [Selected engineering evidence](EVIDENCE-OVERVIEW.md) · [Roadmap](ROADMAP.md)

## Why execution evidence matters

A proposal tells the application what to try. The executor checks target identity and preconditions, applies a compatible operation under its task scope, and records the result. The verifier then checks the effect through evidence appropriate to that workflow. For an owned editor Save, for example, the runtime can reopen the resulting file and compare the expected bytes. A process exit or a successful Save request only establishes what happened at that boundary. [Native execution contract](COGNITIVE-RUNTIME.md) · [Supervised task queue](QUEUE.md) · [Handoff guide](HANDOFF-FOLDER.md)

Keeping execution local lets supported deterministic tasks use native Windows adapters without sending their inputs to an AI service. The Rust runtime owns typed execution and verification logic. Studio provides task preview, approval, stop controls and result inspection, with foreground or background behavior scoped to each workflow. Engines and applications expose different controls. The skill contract ties together prerequisites, inputs, a compatible adapter and an observable result so future reuse can be tested explicitly. [Studio guide](STUDIO.md) · [Universal Skill Runtime](UNIVERSAL-SKILL-RUNTIME.md)

## Architecture in one minute

```mermaid
flowchart LR
    Studio["Studio / CLI"] --> Queue["Authorized task and scope"]
    MCP["Local MCP clients"] --> Queue
    Queue --> Runtime["Rust runtime / registered skill"]
    Runtime --> Adapter["Compatible Windows adapter"]
    Adapter --> Check["Independent effect check"]
    Check --> Receipt["Result and receipt"]
    Observe["Scoped observations"] -.-> World["World State fixtures"]
    World -.-> Router["Experimental cognitive routing"]
    Model["Optional local model"] -.-> Router
    Router -.-> Runtime
    Receipt -.-> Experience["Verified experience research"]
```

The solid path summarizes supported desktop workflows. The dotted path summarizes research integrations tested in scoped fixtures. GoldSrc practice has its own Studio-managed lifecycle and engine-side controllers. Practical behavior and availability differ across the Windows release, protected source, and experiments. [Current runtime](COGNITIVE-RUNTIME.md) · [World State qualification](WORLD-STATE-QUALIFICATION.md) · [Cognitive Router](COGNITIVE-ROUTER.md) · [Architecture proposal](architecture/REFLEXCORE-1.0.md)

1. **Observation and World State** record scoped, time-sensitive facts about an owned window, file or environment. Native observation and visual capture can answer different questions. Source identity, freshness and disagreements matter. [World State qualification](WORLD-STATE-QUALIFICATION.md) · [ReflexVision](REFLEXVISION.md)
2. **Decision and skill selection** use checked facts and compatible skills. Deterministic policies can resolve simple cases without inference. An optional local model can propose a bounded action or investigation in qualified experimental routes. Runtime policy supplies execution authority. [Cognitive Router](COGNITIVE-ROUTER.md) · [Typed skill implementation](../src/skill_registry.rs)
3. **Execution, verification and experience** connect a task to its attempted actions and independently checked outcomes. Some workflows reuse bounded outcome statistics. Separate labs measure neural weight changes or adaptive policies on specific fixtures. [Native executor](../src/flow.rs) · [Local skill learning](LOCAL-SKILL-LEARNING.md) · [Neural evaluation](NEURAL-EVALUATION.md)

Local MCP exposes supported Studio-adjacent capabilities to configured clients. Intelligence Bridge and Tip-Top are separate, optional developer tooling for scoped checkpoint recovery on enrolled ReflexCore worktrees. Functional recovery has been exercised. Comparative time, quality and token benefits remain unmeasured. [Local MCP](MCP.md) · [Intelligence Bridge](TIP-TOP.md) · [Bridge measurements](INTELLIGENCE-BRIDGE-BENCHMARKS.md)

## What can be evaluated today

The Windows beta supports supervised desktop tasks and file workflows. Authorized local practice in Counter-Strike 1.6 is an actively maintained experimental environment for agent control, lifecycle and evidence across rounds. Its current server-side teammate uses a deterministic controller. Multi-agent observations, controlled policy experiments and future self-play research inform the broader architecture. These experiments do not establish production continual learning or skill transfer between games. [CS 1.6 setup](CS16-QUICK-START.md) · [Controller and learning scope](CS16-LEARNING.md) · [Feature status](FEATURES.md)

The strongest evidence is deliberately narrow. Native execution has been measured on owned Windows fixtures with independent verification. A visual fixture supplied a presentation fact that the native accessibility observation could not see. An owned private 1v1 ran continuously for 901.64 seconds in one later development build, while native LAN and Favorites discovery remain unresolved. Other trials record negative results, including local model calls that produced the same useful answer at greater latency than a deterministic route. [Selected engineering evidence](EVIDENCE-OVERVIEW.md) · [Open and resolved findings](audit/FINDINGS.json)

[Project Oracle](PROJECT-ORACLE.md) connects selected-window perception to spatial planning. In [Build 35](WINDOWS-DOWNLOADS.md#build-35), open **Strategy Games → Try sample** to see how the planner scores possible openings. Switch to **Watch window…** to inspect a window you select. The map shows the detected boundary, possible targets, entry points and the current shortlist. This view only observes.

On one generated scene, the [packaged Rust reader](BENCHMARKS.md#build-34-installer-measurement) scored 183 openings in wide mode and 99 in focused mode. Median native time was 22.019 ms and 22.061 ms respectively. Each opening pairs reachable positions on the measured boundary, or represents an isolated position. The counts measure options on one frame. They cannot establish a win rate.

## Project Genesis

Project Genesis is the planned phase after ReflexCore demonstrates a reliable autonomous Windows desktop agent. The entry criterion is an agent that can carry out authorized software and system configuration tasks from a user's goal, verify the result independently, and handle interruption without repeating uncertain actions. That verified execution loop will support training ReflexCore-owned models and testing whether they improve real desktop outcomes.

The program aims to keep the agent usable on low-spec PCs while using available accelerators, including NVIDIA Tensor Cores on compatible hardware. A planned community hub would let users share models, configuration profiles and plugins. Physical embodiment comes later as a possible research direction, including anthropomorphic robots and a dedicated development and integration team. [Project Genesis milestones](ROADMAP.md#project-genesis) · [Current capability status](FEATURES.md)

## Research and collaboration

The current application areas are supervised personal desktop tasks, developer checkpoint recovery and owned-environment testing. Broader desktop productivity, human-computer interaction, accessibility workflows and cross-environment skill reuse are prospective applications. They require task-specific evaluation, compatible adapters and evidence for the intended users.

Useful next milestones include verifying the same skill contract with a distinct real adapter, reproducing interruption and recovery with no duplicate effect, and testing routing or training against frozen held-out cases with a deterministic baseline. Key risks include external app or engine compatibility, missing or stale observation evidence, cancellation around irreversible effects, and local model cost. The roadmap and audit track these as engineering problems. [Roadmap](ROADMAP.md) · [Audit register](audit/FINDINGS.json) · [Evaluation contract](NEURAL-EVALUATION.md)

Contributors can propose a bounded adapter, reproduce a measurement, or report a verifiable mismatch with the supported scope. Use the existing GitHub contribution or sponsorship channels. ReflexCore source uses the MIT License. Bundled assets, game components and model dependencies carry their own terms. [Contributing](../AGENTS.md) · [Issues](https://github.com/triple6xseven/ReflexCore/issues) · [GitHub Sponsors](https://github.com/sponsors/triple6xseven) · [License](../LICENSE) · [Asset attribution](COMPANION-ASSET-LICENSE.md) · [Documentation discovery and measurement](DISCOVERABILITY.md)
