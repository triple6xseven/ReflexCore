# Skill SDK v1

The ReflexCore CLI loads local declarative packages for the trusted **owned WinForms saved-text fixture**. Skill Flow shows retained package admission decisions and both qualification outcomes. The [manifest schema](skill-sdk.schema.json) describes the file shape, and the runtime validates the graph, resource profile, compatibility and trusted native binding.

## Manifest

A UTF-8 bundle has schema ID `reflexcore.skill-package-bundle.v1` and contains one to eight packages. Its total size is limited to 32 KiB. Each package declares one skill, a package ID and version, the runtime contract, provenance and up to four dependencies. Skill and package versions are positive unsigned 32-bit integers. Keep package and skill IDs stable across revisions. IDs use lowercase ASCII dot-separated labels with letters, digits and optional internal hyphens. Built-in skill IDs and the internal `sdk.` namespace are reserved for skill IDs.

Dependencies are sorted by ID and reference an exact package version in the same bundle. Resolution rejects duplicates, missing versions and cycles. The resolved contract fingerprints each dependency's resolved contract, which includes its own dependency pins. A dependency is a compatibility requirement. It has no implicit approval, installation or execution step.

The skill declares typed input and output ports, a trusted operation and version, WinForms adapter and contract versions, disk capabilities, verifier identity and version, preconditions, an expected effect profile and fixed resource limits. `owned_saved_file` is an owned artifact reference generated in the runtime. `expected_text` is the fixture's compiled expected text. The `match` and optional `negative_control` output ports contain `reflexcore.skill.evidence.v1` values. The runtime only reads a bounded regular local file and does not interpret its contents as code. The declared publisher and source revision are provenance labels, without signature or trust semantics.

The two [example packages](../examples/skill-sdk.json) share the same trusted native operation:

- `examples.document-preview` checks one real save and disk readback.
- `examples.document-regression` pins the preview contract and checks a real save plus an independent deliberately mismatching save in a single run. The mismatch control must be rejected by the verifier. A successful pair contributes one compatible verified attempt.

Both profiles run in a non-activating, runtime-owned fixture using generated inputs. The limit is 4,096 bytes per artifact. A reuse invokes at most one or two trials according to the profile. Qualification always runs both kinds of trial. The existing fixture startup, UI Automation deadlines, job containment and cancellation apply.

## Create and validate a package

From the source root on Windows, build the locked Rust release. Make this authoring copy in a directory you control. PowerShell writes UTF-8 without a byte-order mark here.

```powershell
cargo build --locked --release
$exe = (Resolve-Path .\target\release\reflexcore.exe).Path
$bundle = Get-Content .\examples\skill-sdk.json -Raw | ConvertFrom-Json
$bundle.packages = @($bundle.packages[0])
$bundle.packages[0].id = 'local.my-preview'
$bundle.packages[0].skill.id = 'local.my-saved-text'
$bundle.packages[0].provenance.publisher = 'local.author'
$bundle.packages[0].provenance.source_revision = (git rev-parse HEAD).Trim()
$manifest = Join-Path $env:TEMP ('reflex-sdk-' + [Guid]::NewGuid() + '.json')
[IO.File]::WriteAllText($manifest, ($bundle | ConvertTo-Json -Depth 12))
& $exe learning sdk validate $manifest
& $exe learning sdk inspect $manifest
```

Validation returns package identities and resolved fingerprints. Inspection adds the stored decision, qualification, and Phase E experience by compatible contract. All packages in one inspection share one validated read of the admission records (at most 16), and separately one read of the retained experience rows (at most 256). These are not a single cross-store transaction. The next inspection reads both again. A report is not permission to execute a package. Neither command opens the owned fixture or modifies its registry. To use the paired profile, include the preview dependency, assign distinct IDs and update the dependency reference. The declared schema and native compatibility checks both apply.

A bundle inspection reads the bounded admission table once for all packages, including rows not requested, so a malformed sibling still makes the registry unavailable. The host environment (Windows build and local NTFS volume classification) is observed once per bundle, not once per package. Resolved dependency fingerprints are reused only inside that parse. A later invocation resolves the manifest, observes the host and reads the admission table again. A report that could not read experience marks it unavailable rather than showing zero attempts.

Only keys derived from compiled code and its exact native contract are cached across commands in a process. Manifest data, environment, approvals and SQLite rows are not. A revoked package stays revoked even when its implementation is stale. Review, reuse and revocation reread the registry under the write lock; a catalog report cannot authorize execution.

## Review, execute and revoke

Use a local interactive operator console rooted in an isolated runtime for experiments. The runtime root must contain the matching `tools/ReflexCore-Fixture.ps1` and a local NTFS data directory or parent. The Windows acceptance script shows how to stage a disposable root.

```powershell
& $exe learning sdk review $manifest local.my-preview
& $exe learning sdk reuse $manifest local.my-preview
& $exe learning sdk inspect $manifest
& $exe learning sdk revoke local.my-saved-text
```

The runtime qualifies the native fixture through matching and deliberately mismatching readbacks, then displays an immutable proposal containing the resolved package, compatibility key, fresh qualification run and both trials. Review accepts the exact approval or rejection for that proposal from the console. Reuse checks that the supplied bundle still resolves to that exact contract and asks for authorization for a fresh run. Keep the bundle available for each reuse. A changed dependency, package or native implementation requires fresh qualification and approval after revocation of the previous binding. You can revoke by skill ID with the bundle offline. A valid replacement bundle or retained experience cannot restore a revoked binding.

## Persistence and rollback

SDK slots use one optional bounded table in the existing admission SQLite database. The Phase D slot and Phase E database stay in place. The first SDK terminal decision adds the table and record in the same SQLite transaction. A subsequent write recovers an interrupted journal. Runtime effect memory uses the existing Phase E pending-to-terminal protocol and shared write lock. The namespace includes the SDK skill, resolved package and dependencies, SDK effect implementation, native binding and verifier, and the known Windows environment. Missing, unknown and incompatible effects stay outside verified match counts.

New runtime fingerprints ignore unrelated native catalog changes. SDK
reuse still checks the exact resolved bundle, dependencies, native
contract and effect implementation. Older approvals keep their original
fingerprint comparison; they are not converted. A stale record requires
revocation and fresh review.

Keep a closed, consistent DB backup before intentionally downgrading. Older binaries refuse the extended admission schema. Use an isolated root or archive the backed-up admission DB and explicitly remove only `sdk_admission_v1` in a SQLite transaction before reopening that root with an older build. Keep the Phase D table and database pragmas intact. The rollback discards live SDK decisions from the downgraded registry and leaves the Phase E observations as historical data. When upgrading again, start new SDK approvals rather than restoring an older snapshot over later revocations. Local administrators or processes with equivalent file and binary access are outside this trust boundary.

MCP and queue submission have no SDK acquisition or execution action. The SDK has no downloaded dependency resolver or external binary loading. Manifests cannot request shell commands or scripts. Native operations and profiles must be qualified individually before the SDK can reference them.

### Upgrading from a build with the previous Flow report writer

The change to atomic Flow report publication changes the native compatibility
key for the saved-text fixture. Both the built-in admission and SDK bindings
include the Flow implementation in this key. An older approval can appear as
`Stale` after the upgrade. Inspect the prior decision, revoke the stale
binding and repeat qualification and review before reuse. Earlier verified
runs remain in history and do not count as matches for the new implementation.

## Qualification

On an unlocked Windows desktop, use `tasks/Test-SkillSdk.py --studio --alternate-temp <local-NTFS-directory>` with `pywinpty` and `psutil` installed in a test environment. The suspend and recovery tests use synthetic operator decisions in disposable roots and real native fixture readback. Rust tests cover malformed packages, closed-graph validation, immutable decisions and process loss during SQLite table creation. See [measured runs](BENCHMARKS.md#phase-f-skill-sdk) and the [runtime contract](UNIVERSAL-SKILL-RUNTIME.md#phase-f-declarative-skill-sdk).
