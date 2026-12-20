# Game X laboratory adapter

[Studio](../../../ui/GameXView.cs) · [Request ownership](../../../ui/PracticeOwner.cs) · [Profile verification](../../../ui/GameXProfile.cs) · [Controller](controller.ps1.in) · [Rust field reader](contour.rs.in) · [Scout](../lib.rs)

Studio owns the selected window, cancellation, one-attempt permission and bounded local history. This directory makes the target-specific logic reviewable. The signed target profile stays on the operator's machine. No service, game client, credentials, private endpoint, image templates, account history or signing capability are included.

## What runs

- After the reserve, a rising meter can favor reinforcement. A sustained flat reading can suggest a flank. The [Rust sensor](vanguard.rs) compares holding one melee hero with following motion into that approach after the healing decision. It requires the complete four-portrait group on two initial scans and checks the chosen portrait, adjacent cards and battlefield together on fresh frames. It never issues input.
- The Rust sensor compares motion on both sides of each approach. A nearby observation can break a close tie only while the region remains active. A spell requires two recent matching observations after selection. The controller can reacquire the target before dispatch, never repeat an uncertain order. Hero health bars, tracking status and the follow-up decision stay in the current view. Existing RV1 files retain their original format.
- The previous controller tried up to four heroes in a fixed order after a single approach decision. The new controller closes one role before selection. It requires two agreeing observations before selection and two more before placement. Uncertain scale raises the motion threshold. Activity at the edge is a risk proxy. It cannot identify a weapon, pet, buff or individual unit.
- The live GX1 `push` mode 2 binds one `vanguard` decision to an entry. A sent order requires one matching `follow` observation or an interrupted session. Only repeated health readings support deployment. A dimmed portrait with health cannot authorize another tap. The reason and subsequent motion stay in Studio with or without the viewer. Older signed profiles can still report mode 1. Roll back the Studio, sensor and signed profile together.
- **Random village** is available only with a signed `PrivateVillage/1` profile. From the home village, ordinary Battle menu or My Army it requests one match, which uses the current army and simulated gold. The selector for practice exercises is ignored. Move the mouse, press Esc or choose Stop to release control. No automatic rematch, opponent skipping or ranked selection is implemented.
  - The ordinary card must be on the left. If the ranked card shows a gray status, the reader checks the ordinary caption and action again. Both menu variants require a fresh second frame before entering My Army.
- **Fight here** requires the additional signed `OpenField/1` marker. It sends a separate `Here` request. The worker checks the ordinary HUD, first troop header, portrait and quantity on fresh frames before reporting `onField`. The two start paths share planning, execution and score reading. A current-field request cannot open a search or reconnect. If the field cannot be confirmed, Studio shows `GX-38`.
- **Live view** distinguishes a stable label change from an exact counter. A compatible reader can accept at most three consecutive nonnumeric changes. Another numeric decrease must cover those changes. An uncertain effect never triggers a repeat of the same order.
- [The private field sensor](field.rs) reuses the Rust observer and its integer split. It compares the live leading portrait with the card strip and measures clear ground beyond the current outline independently. The controller checks later frames for a change in the leading stack. Local motion and observed damage can change which entry gets the reserve. These signals do not establish which unit caused damage. Support for arbitrary lineups, all scenery and complete armies is unverified.
- A transient registration failure pauses the next survey. Two fresh frames must match the original field and capture generation within 800 ms. The dispatch check cannot replace the approved frame. A selected spell requires fresh activity on the same lane across two observations and another card check. An uncertain inventory change never causes a retry.
- During read-only monitoring, compatible controllers can send up to 56 live checks at least four seconds apart. A check reports whether the last damage reading was reconfirmed. It cannot change the meter, authorize input or establish a final result. Studio omits these checks from saved history.
- Live view identifies why a spell was held (input budget, group activity, card count, selection or target drift). A sent order without a confirmed charge change has a separate status. Only a verified charge decrease starts a projected spell area. The area is an estimate, and the reason stays in the current attempt.
- Local village history retains up to 96 numeric records including interrupted attempts. It excludes names, raw frames and pointer positions. The final screen must agree across observations. Neither a count change nor a live meter is a final score. This path does not train a model.

- **Scan & Battle** uses an enrolled controller. It rechecks the emulator, application version, foreground activity, private peer, window, controls and observed field. A changed target, stale frame, manual input, Escape or Stop interrupts control. Only supported solo exercises are accepted.
- The Rust reader estimates the perimeter and inventory and compares one-, two- and three-group routes. Cost is a geometric heuristic. A combination is a candidate placement. A local planner can choose among bounded options. Rust-only mode skips inference.
- **Watch & review → Watch in Oracle** uses the observation path. A plausible route does not establish a unit's identity, a legal move, a hit or a win. **Study attacks** compares earlier, matched attempts without assigning the actual score to alternatives.

### Current window check

A developer emulator can include a previous window snapshot in its report after an app stops responding. The controller requests only the display section and requires one current foreground activity on the default display. A missing focus, a second focus or a second display stops the check. The package, version, private connection and operator controls still have to match. The [reader tests](../../../tasks/Test-VillageObservations.ps1) cover a historical snapshot and conflicting owners without a live device.

## Recover a reviewed revision

The private village sensor has no external dependencies. Compile `field.rs` with `rustc --edition 2021 -O field.rs` using the matching source tree. Its executable digest is the private `survey` binding. The renderer does not build or install it. A new sensor or controller requires a new signed enrollment.

Keep the signed enrollment, hashes of the enrolled controller and original Rust source, and private calibration and target bindings in operator-controlled storage. A checkout alone cannot recreate them. Never put private values, a selector, signing material or runtime data in the repository. Copying a signed controller does not authorize a new target or move the signing key to another PC.

From this directory use Windows PowerShell with a separately verified source manifest and the corresponding private `gx-source-v1` binding file. By default this verifies both reconstructions in memory. An optional `-Destination` writes source to a new local scratch directory outside this checkout and the installation.

```powershell
.\Restore-GameXSource.ps1 -Bindings $privateFile -ControllerSha256 $controllerHash -SensorSha256 $sensorSourceHash
```

The renderer accepts the exact case-sensitive names from the two templates. It restores both sources with LF line endings and no BOM. Studio requires an ASCII controller beginning with the GX1 header. A valid signature alone cannot establish that Studio can open that program. The sensor hash covers source. Both source hashes must match before output. Retry a failed export in a fresh directory. This tool cannot enroll, start or sign an adapter. Qualify compiled binaries against the intended environment separately.
