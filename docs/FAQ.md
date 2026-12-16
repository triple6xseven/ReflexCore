# ReflexCore FAQ

**[Download ReflexCore for Windows](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.6/ReflexCore-Setup-win-x64.exe)** · [Add-ons](WINDOWS-DOWNLOADS.md#add-ons) · [Get Media Hunter](CHROME-LOCAL-PAGE.md)

This FAQ covers [Windows Preview 6](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.6), a supervised local-first Windows app. Use the [capability catalogue](FEATURES.md) for availability and evidence by feature. Intelligence Bridge 0.4.2 is a separate developer package.

## What can I do with ReflexCore today?

Start with **Agent → Try: Find largest files → Browse… → Check folder**. Select a local folder with 1–16 files. Studio reports all files tied for the largest size. For an indexed folder you can also find today's largest log, select a verified match in Explorer or compare metadata with a saved checkpoint. [Studio guide](STUDIO.md) · [First tasks](WINDOWS-DOWNLOADS.md#first-tasks-in-preview-6)

## Where do I download the Windows app?

Download [Preview 6 Setup](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.6/ReflexCore-Setup-win-x64.exe) and the [SHA-256 checksum](https://github.com/triple6xseven/ReflexCore/releases/download/v0.7.1-alpha.2-windows.6/SHA256SUMS.txt). The installer is unsigned and targets Windows 11 x64 with .NET Framework 4.8 or a compatible newer Framework. A managed Preview 5 installation can be updated in place. Close its jobs, widgets, Studio and tray and choose that installation folder. The portable ZIP is still Preview 4. [Install, verify and troubleshoot](WINDOWS-DOWNLOADS.md#download-and-open)

## Why does Chrome need a separate step?

Preview 6 includes Media Hunter inside the **ReflexCore Local Page** extension. You decide which Chrome profile to connect. Open **Agent → Chrome window summary → Extension setup and repair → Copy extension path**, then [load and pair it](CHROME-LOCAL-PAGE.md#check-a-chrome-window-from-studio). Reviewing an image, queueing a download and starting a page watch each require your approval.

## Can I collect and convert images without a model?

Yes. Use **Media Hunter queue** to review verified downloads. Choose **Add to Shelf** and confirm the collection. Use [Batch](STUDIO.md#convert-webp-images) to convert eligible static WebP files to new PNGs. For WebP with an ICC profile you can keep the original and see an uncorrected preview. Conversion is unavailable when it would lose the profile. [Matching saved images by subject](CHROME-LOCAL-PAGE.md#find-saved-images-by-subject) is optional and requires separate model files.

## Is ReflexCore open source?

The project's source code is available under the MIT license. Third-party assets, runtimes, models and game components have their own terms. The Counter-Strike add-on expects a compatible game installation supplied by the user. [MIT license](../LICENSE) · [Companion assets](COMPANION-ASSET-LICENSE.md) · [Game components](CS16-INTEGRATION-DEPENDENCIES.md)

## Can ReflexCore run locally without a cloud service or a large language model?

Yes. The shipped Agent demo and supported deterministic desktop workflows run locally without a cloud AI service or a model. Downloading the app and acquiring optional dependencies require a network connection. Release validation covers specific local workflows and Windows hardware. [Windows setup](WINDOWS-DOWNLOADS.md)

## Does ReflexCore work with Ollama?

Yes. With Ollama installed separately, the public preview can display the local inventory and manage supported model leases in Studio's **Models** page. Source-only model-assisted workflow experiments are listed in the [capability catalogue](FEATURES.md). Compatible model, memory, and context limits vary by workload. [Model controls](MODEL-CONSOLE-062.md) · [Managed execution](NEURAL-MANAGED-EXECUTION.md)

## What does verified execution mean?

A supported workflow checks a defined effect using an observation separate from the action request. A save request can be sent to Notepad, then the verifier reopens the file and checks the contents. A verified folder report describes the files found and can still record missing items. Verification covers the stated outcome and scope. [Runtime contracts](COGNITIVE-RUNTIME.md) · [Queue receipts](QUEUE.md) · [Folder check](HANDOFF-FOLDER.md)

## How does ReflexCore differ from traditional automation?

ReflexCore couples typed actions with declared prerequisites, expected effects, and verifiers. Supported workflows expose queue review, authority and cancellation boundaries. The native runtime owns execution, while experimental model paths can contribute bounded proposals. These are design choices. The benchmark history covers specified fixtures and baselines. [Architecture overview](TECHNICAL-OVERVIEW.md) · [Benchmark history](BENCHMARKS.md)

## What is World State?

World State records typed observations, including which target they describe and whether they remain applicable. The owned Windows fixture supports observe, track and reconcile operations. Its planner reports supported options. Dispatch is governed separately by skills, adapters, and their authorization checks. [World State](WORLD-STATE.md) · [Qualification](WORLD-STATE-QUALIFICATION.md)

## Does ReflexCore learn from its own actions?

The native runtime records eligible verified outcomes and can use existing route cost estimates in scoped workflows. Separate experiments train and evaluate candidate checkpoints under explicit lab conditions. The benchmark history includes controlled weight changes and negative results. Production continual learning, autonomous weight updates, and promotion of policies remain separate research work. [Local learning](LOCAL-SKILL-LEARNING.md) · [Evidence overview](EVIDENCE-OVERVIEW.md)

## Is ReflexCore autonomous enough for unattended production use?

The downloadable Windows Preview 6 remains an unsigned alpha. The current source and Studio development line are **0.7.1 Beta 1**. There is no Beta installer yet. The [private strategy research](PROJECT-ORACLE.md#from-one-scan-to-a-verified-result) requires separate lab access. Both channels are supervised. [Capabilities by build](FEATURES.md) · [Audit register](audit/FINDINGS.json)

## What is the difference between Studio, MCP and Intelligence Bridge?

**Studio** is the Windows operator interface for local workflows, approvals, results and diagnostics. **MCP** exposes scoped operations and receipt lookup to a configured client. **Intelligence Bridge** is a separate Codex developer package. Its Tip-Top workflow resumes an enrolled engineering task using reviewed context and a checked continuation. [Studio](STUDIO.md) · [MCP](MCP.md) · [Tip-Top](TIP-TOP.md)

## Can ReflexCore play Counter-Strike 1.6?

The published add-on provisions an owned Windows practice lobby with a deterministic Reflex teammate. Supply a compatible CS 1.6 installation. Studio offers **Start local teammate** and **Join Studio server**. Use the displayed direct-connect command if discovery fails. A server can accept a direct connection without appearing in Favorites or LAN. The separately configured Sandboxie spectator is optional for routine play. [CS 1.6 quick start](CS16-QUICK-START.md) · [Preview 4 release notes](https://github.com/triple6xseven/ReflexCore/releases/tag/v0.7.1-alpha.2-windows.4)

## Can ReflexCore transfer learned skills between games?

Cross-game learned skill transfer remains a research goal. The skill registry and adapters let compatible environments expose a common typed contract. Owned desktop fixtures have verified a shared saved-text outcome across compatible editors, and synthetic motion fixtures have tested narrower forms of transfer. Counter-Strike supplies a separate experimental environment with engine-specific observations and checks. [Universal Skill Runtime](UNIVERSAL-SKILL-RUNTIME.md) · [Benchmark record](BENCHMARKS.md)

## What hardware has been tested?

The benchmark history includes Windows 11 reference-laptop measurements on an AMD Ryzen 5 4600H with 8 GB of installed RAM. Some graphics and capture experiments additionally report a GeForce GTX 1650 Ti. Individual records identify the relevant hardware, artifact and workload. Use the Windows downloads guide for setup requirements. [Benchmark history](BENCHMARKS.md) · [Windows setup](WINDOWS-DOWNLOADS.md)

## How can I reproduce a result or contribute?

Choose a record in the evidence overview, match its revision and dependencies, and run the listed fixture on an owned test target. Read the acceptance boundary before generalizing the result. For a contribution or reproducible issue, include the build, workflow, expected effect and observed result. Keep personal paths, account details and private logs out of the report. [Evidence and reproduction](EVIDENCE-OVERVIEW.md) · [Contributing](../AGENTS.md) · [Open an issue](https://github.com/triple6xseven/ReflexCore/issues)
