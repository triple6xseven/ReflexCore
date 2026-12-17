# Game X laboratory adapter

[Studio](../../../ui/GameXView.cs) · [Request ownership](../../../ui/PracticeOwner.cs) · [Profile verification](../../../ui/GameXProfile.cs) · [Controller](controller.ps1.in) · [Rust field reader](contour.rs.in) · [Scout](../lib.rs)

Studio owns the selected window, cancellation, one-attempt permission and bounded local history. This directory makes the target-specific logic reviewable. The signed target profile stays on the operator's machine. No service, game client, credentials, private endpoint, image templates, account history or signing capability are included.

## What runs

- **Scan & Battle** uses an enrolled controller. It rechecks the emulator, application version, foreground activity, private peer, window, controls and observed field. A changed target, stale frame, manual input, Escape or Stop interrupts control. Only supported solo exercises are accepted.
- The Rust reader estimates the perimeter and inventory and compares one-, two- and three-group routes. Cost is a geometric heuristic. A combination is a candidate placement. A local planner can choose among bounded options. Rust-only mode skips inference.
- **Scout new village** uses the observation path. A plausible route does not establish a unit's identity, a legal move, a hit or a win. **Study attacks** compares earlier, matched attempts without assigning the actual score to alternatives.

## Recover a reviewed revision

Keep the signed enrollment, hashes of the enrolled controller and original Rust source, and private calibration and target bindings in operator-controlled storage. A checkout alone cannot recreate them. Never put private values, a selector, signing material or runtime data in the repository. Copying a signed controller does not authorize a new target or move the signing key to another PC.

From this directory use Windows PowerShell with a separately verified source manifest and the corresponding private `gx-source-v1` binding file. By default this verifies both reconstructions in memory. An optional `-Destination` writes source to a new local scratch directory outside this checkout and the installation.

```powershell
.\Restore-GameXSource.ps1 -Bindings $privateFile -ControllerSha256 $controllerHash -SensorSha256 $sensorSourceHash
```

The renderer accepts the exact case-sensitive names from the two templates. It restores both sources with LF line endings and no BOM. Studio requires an ASCII controller beginning with the GX1 header. A valid signature alone cannot establish that Studio can open that program. The sensor hash covers source. Both source hashes must match before output. Retry a failed export in a fresh directory. This tool cannot enroll, start or sign an adapter. Qualify compiled binaries against the intended environment separately.
