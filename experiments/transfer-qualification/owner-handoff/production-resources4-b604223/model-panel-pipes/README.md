# Bounded model-tool child pipe collection

Owner candidate for tools/ReflexCore-ModelPanel.cs at main
b604223f92fa3badcb3fac6b9eb2aa2946b49032. Patch SHA-256
eca4bfa03e5f38a8beeeb6a380f1fe6ad3773a34ef6d5062183c41ef49708b2a.
Before a87e2870d62ca5f534b1ebe8e78312842237dea5359f4ba387ef4e0f46c26061;
after 24d577ea7de19ac0887257b25b05cf29eb02a6888ea747bd098ef9768bca7772.

Existing valid stdout cap 65,536 UTF-16 chars remains. Stdout accumulated
only until exceeding cap, then still drained to EOF; stderr is drained without
retaining discarded text. Both readers remain async, existing process
timeout/kill/error ordering and admission unchanged. No producer logs retained.
132 exact boundary/UTF-16/interruption/error host controls pass. Exact
extracted helper methods compiled using PowerShell 7 Add-Type/.NET host.
Four physical concurrent subprocess controls confirm valid short output
with 32MiB stderr, 16MiB stdout oversize with 32MiB stderr, exact cap, and
timeout/kill (both readers completed). No native Windows WinForms/Studio
build or actual model manager run.

Generated in-memory StreamReader flood: 16MiB stdout + 32MiB stderr,
cumulative managed allocation ~201.84 MB to 3.70 MB, CPU median 65.3 to
7.47ms; valid 8KiB+4KiB diagnostics allocation 56.7 to 45.1KiB; small
2KiB stdout overhead +4.2KiB and ~1us. Not peak heap or normal UI speed.
Recommend for bounded resource behavior; owner must compile and exercise
native ModelPanel on Windows before promotion. Source-derived fixture
scripts and raw results included, no real model payload or private content.
