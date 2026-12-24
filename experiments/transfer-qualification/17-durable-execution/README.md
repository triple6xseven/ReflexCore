# 17 — Durable execution receipt across real process interruptions

A portable proof-of-concept for reusable execution evidence, not production authority or learning. Actual SQLite WAL + synchronous FULL journal, separate physical owned artifact files. The operation has a durable reservation before any effect; output is published exclusively with file and parent directory fsync, then exact byte/identity and dependency closure checked before the settled receipt. Explicit task, entire grant, graph, version, physical root identity, source proof and exact fixture source digest must match. A previous receipt never grants authority. A committed reservation without verified settlement is not replayed, even if expected output already exists. This deliberately sacrifices automatic progress when effect status is unknown.

## Outcomes

60 freshly reset physical roots (3 node positions ×5 phases ×4 task namespaces), with actual child exit code 73 in 48 of them, separately reopened by new child processes. Each resumed twice. All known published file identities/contents preserved, protected fixture unchanged, no duplicated attempt or output overwrite.

| Interruption boundary | Final Verified | Final Unknown |
|---|---:|---:|
| Normal | 12 | 0 |
| Before durable reservation | 12 | 0 |
| After reserve, before effect | 0 | 12 |
| After physical effect, before settlement | 0 | 12 |
| After durable settlement | 12 | 0 |

Original 60-root panel and two final panels matched byte for byte with sanitized result SHA256 dc831e22831674c51bfabd7e704118c1e14e18e58664ea11cf32fc87a0a282d4. Final script SHA256 aeb408be92a28f7b7c665134b39e1738b4c1fac83fca619535da7bc8afec1f25.

41 tests passed (independent subprocess, adversarial inspection and exact source version controls). Concurrent test launches two cooperating processes; separate deterministic barrier holds original process after reservation while other requests refuse. Actual same-byte source, predecessor, root and output replacements; missing/corrupt journal; wrong grant/task/version; changed implementation with unchanged version; new explicit root; corrupted proof; readback failure; missing reservation; wrong output; full prefix drift before dispatch were checked. No false successful result or silent repeated write in those controls.

## Scope

Linux generated disposable fixtures; no real user data, game, model training, power-cut simulation, Windows/NTFS, hostile concurrent path writer, or malicious same-root journal rollback resistance. A local file hash is not a trusted signature. This co-operative owner is not a security sandbox. Pending unknown requires explicit external investigation before a future recovery protocol; no auto-reconciliation, no production permission or promotion. Dependence on implementation hash is deliberately conservative; a nonsemantic comment change requires fresh qualification rather than inheriting authority.

Reproduce from this directory:

    python -m unittest -q test_crash test_independent test_adversarial test_version test_boundaries
    python experiment.py --out run-a.json
    python experiment.py --out run-b.json
    cmp run-a.json run-b.json
    cmp run-a.json result.json

The exact preregistration and clarifications are included; the original draft and qualification repairs remain visible.
