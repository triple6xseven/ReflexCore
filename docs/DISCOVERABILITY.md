# ReflexCore discoverability and measurement

ReflexCore uses the repository, release notes and generated Wiki to explain its current Windows preview and its research direction. Each page should give a reader an entry point, a version and evidence appropriate to their question. Use the existing [capability catalogue](FEATURES.md) to check availability before changing public wording.

## Search intent and canonical pages

| Reader and search intent | Canonical answer and supporting evidence |
| --- | --- |
| Windows user looking for a local desktop automation tool with optional AI | [Windows downloads and requirements](WINDOWS-DOWNLOADS.md) and [first task](../README.md#your-first-task) give the official package, a model-free demo and how to inspect its outcome. |
| Developer seeking verified Windows actions or a native Rust agent runtime | [Cognitive runtime](COGNITIVE-RUNTIME.md) and [queue and approval](QUEUE.md) describe owner checks, execution and independent readback. |
| Developer looking for Ollama or MCP integration | [Component and dependency map](INTEGRATION.md) and [local models](MODEL-CONSOLE-062.md) identify which workflows need local inference. |
| Codex developer trying to recover work after an interruption | [Tip-Top](TIP-TOP.md) and [Bridge benchmarks](INTELLIGENCE-BRIDGE-BENCHMARKS.md) explain checkpoint recovery and its measured scope. |
| Researcher looking for typed skills, world state or adaptive reasoning | [Technical overview](TECHNICAL-OVERVIEW.md), [Skill Runtime](UNIVERSAL-SKILL-RUNTIME.md) and [World State](WORLD-STATE.md) describe the implemented contracts and open milestones. |
| Server owner looking for a Counter-Strike 1.6 teammate or GoldSrc research environment | [CS 1.6 quick start](CS16-QUICK-START.md) and [CS learning](CS16-LEARNING.md) distinguish the optional game add-on from experiments with decision policies. |
| Reader looking for Project Genesis, ReflexCore model training or the long-term autonomous PC agent | The [Project Genesis roadmap](ROADMAP.md#project-genesis) defines the autonomy prerequisite and future work on models, acceleration, low-spec PCs, community sharing and physical embodiment. The [capability catalogue](FEATURES.md) lists current functionality. |
| Engineer, grant reviewer or sponsor looking for reproducible progress | [Evidence overview](EVIDENCE-OVERVIEW.md) links to the detailed records and describes what each result establishes. The [roadmap](ROADMAP.md) identifies qualifications still needed. |

Phrase headings and link labels using these tasks. The README answers the product and download questions first, the FAQ answers common setup and maturity questions, and task guides retain the detail. Keep preview labels and limitations close to the capability statements that depend on them.

This follows Google's people-first and crawlable-link guidance and Bing's recommendations for clear headings, grounded claims and current content. GitHub topics identify relevant repository categories. When hosting is under project control, OpenAI documents OAI-SearchBot separately from its model-training crawler. [Google Search Essentials](https://developers.google.com/search/docs/essentials) · [Google SEO guide](https://developers.google.com/search/docs/fundamentals/seo-starter-guide) · [Google generative search guidance](https://developers.google.com/search/docs/fundamentals/ai-optimization-guide) · [Bing AI search guidance](https://blogs.bing.com/webmaster/2026/2/Introducing-AI-Performance-in-Bing-Webmaster-Tools-Public-Preview/) · [OpenAI search visibility](https://help.openai.com/en/articles/9237897-searching-the-web-with-chatgpt) · [GitHub topics](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/classifying-your-repository-with-topics)

## Measuring discovery

On December 9, 2026, the GitHub repository search API returned this repository for the branded name query and the owner-scoped Windows automation topic query, and omitted it from the first ten results for the tested Rust description query for “verified desktop”. A public web search surfaced a GitHub topic listing and an older README on a mirror. The mirror still described Preview 3. Use the official release page for downloads. [Official releases](https://github.com/triple6xseven/ReflexCore/releases)

Repeat a fixed branded and non-branded query panel after index refresh. Record the date, interface, query, result depth, language and linked destination. Run a separate documentation task with fixed factual questions about the repository and assess citations and release-status errors. A direct-document review measures comprehension. Search results measure visibility for that query and context. Neither provides an adoption measure.

- **GitHub.** Track rolling repository views and clone statistics, plus per-asset download deltas for the same release. Counts can include repeat activity and automation.
- **An authorized public site.** Measure indexed pages, search impressions and clicks on verified properties. Compare outbound clicks to the official release with aggregate asset download changes. The two signals cannot identify individual installations.
- **AI retrieval.** Record whether an answer cites the official page, and whether its factual answer matches that revision. Review the same set of prompts and preserve missing citations and incorrect answers. Cite-volume reports cover the provider and property that produced them.

## Optional official site

A small GitHub Pages site could help if repository navigation continues to obscure setup and research evidence. Start with a documentation landing page, Downloads, FAQ and Evidence. Render the owning Markdown from the same commit using GitHub Pages and a simple Jekyll theme. Let GitHub releases own the artifacts. Keep the existing Wiki as a navigation index. Choose one canonical URL for each hosted page and keep repository links explicit for readers at source.

Before an authorized launch, check mobile layout, keyboard access, semantic headings, descriptive titles and meta descriptions, social preview, release-link freshness, canonical URLs and a sitemap of the pages served on the site. Publish crawler directives at that site's root. Review indexing for Googlebot and Bingbot, and decide separately whether to allow OAI-SearchBot and GPTBot. Use structured data only when it matches visible page content and the actual release. GitHub controls crawling of its repository and Wiki hosts.
