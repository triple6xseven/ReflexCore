# Studio native workspace rollout

This preview adapts the supplied emerald and cyan command center into an original native WPF shell. It uses a graphite and lime alternate palette derived from the same references. The command-center layouts informed the Overview and its verification and activity cards. The workflow and folder-check layouts informed Agent and the Queue inspector. Both Skill Flow concepts informed the native registry, typed sequence and inspector. The Companion customization reference guides the next workspace.

## Implemented preview

- WPF Overview, Agent and Queue & History. Each uses live data from the existing queue and dispatches through existing request handlers.
- Custom title bar, animated sidebar selection, palette search, and reusable WPF controls. The native host and operation authorization remain in place.
- One managed decorative timer with 42 ms and 83 ms intervals for Ultra and Balanced. Frozen WPF brushes and geometries back the three atmospheres and the emblem. Updates are transforms over bounded vectors. The timer stops when inactive, minimized, hidden, in high contrast, in reduced-motion mode, or when disabled. Runtime state reporting is separate.
- Separate receipt outcome, verification evidence and folder verdict. Verification is not a UI-controlled option. The UI neither supplies synthetic progress nor infers success from an absent receipt.

The profile retains the selected theme. Motion settings are stored locally with the Studio appearance preferences. The preview does not change the published Windows package.

## Status bar and local play

Appearance → Background and motion → Motion → Status bar controls the four footer readings individually. CPU covers the host processor group, GPU shows the busiest reported adapter engine, RAM shows used and total physical memory, and Workspace shows free space on the project drive. A dash means a reading is unavailable. The tray and Studio share the same Windows resource sampler.

The CS 1.6 & Control workspace groups team play, ReflexVision, operator controls and recordings. Show ReflexVision opens a source chooser. The built-in test scene runs without a game. Choosing a game retains the existing local-match checks. Closing the chooser starts no capture. The Windows XP and Windows 7 Aero themes load the corresponding .NET Framework Luna and Aero button templates.

On a 12-logical-processor desktop, a foreground Ultra Overview sample over approximately eight seconds measured 4.30% system-normalized process CPU and 115.5 MiB of private memory before the change. The revised renderer measured 2.37% and 105.2 MiB in a single sample using the same runtime directory. Window focus was checked throughout each interval. These measurements do not establish scroll frame times or GPU speedup.

## Windows observations

The first local comparison measured one launch per revision, directly through the Control Center on a 12-logical-processor Windows desktop. Elapsed startup ended at the first matching titled window with 50 ms readiness polling. CPU time is the process delta during each four-second interval and includes the PowerShell host. Private memory is an end-of-interval sample, not peak or machine-wide memory. The visible samples did not record foreground ownership. The prior build opened Agent, and the preview opened Overview.

| Revision | Window readiness | Visible CPU | Visible private | Minimized CPU | Minimized private |
| --- | ---: | ---: | ---: | ---: | ---: |
| 14484aa (baseline) | 3,958 ms | 0 ms | 127.4 MiB | 31.2 ms | 128.0 MiB |
| Native workspace candidate | 2,317 ms | 46.9 ms | 134.5 MiB | 46.9 ms | 134.5 MiB |

These are diagnostic samples from development builds. Different pages, process warmup, scheduling and process CPU clock resolution prevent attributing a speedup or an idle regression. Per-preset GPU cost, frame pacing, DPI variation and Companion interaction overhead remain unmeasured.

Build the WPF assembly and run the actual Studio smoke on Windows:

~~~powershell
dotnet build ui/ReflexCore.Studio.csproj -c Release --nologo
powershell.exe -NoProfile -STA -File tools/ReflexCore-ControlCenter.ps1 -UiSmoke
~~~

The smoke covers the existing queue submission, approval and cancellation path, native workspace navigation and filtering, hosted pages, themes, and decorative timer suspension with effects off or Performance enabled. Visual captures were taken from an actual Studio window using an isolated appearance profile and an empty local development queue.

![Windows Studio Overview with the animated emblem and actual empty queue](screenshots/studio-living-overview.png)

![Skill Flow Studio displaying the six-step Rust composition](screenshots/studio-living-skill-flow.png)

## Preset suspension observations

Each preset was launched once into the same Overview and appearance fixture. Windows kept every visible sample inactive. Minimized state was independently confirmed. CPU totals below include the in-process PowerShell bootstrap host, use 3.2-second intervals and are near one CPU accounting increment.

| Preset | Visible inactive CPU / private | Minimized CPU / private |
| --- | --- | --- |
| Ultra | 15.6 ms / 123.6 MiB | 15.6 ms / 123.5 MiB |
| Balanced | 15.6 ms / 122.9 MiB | below observed increment / 123.1 MiB |
| Performance | 15.6 ms / 123.4 MiB | below observed increment / 123.4 MiB |

These observations establish a bounded inactive comparison. They do not measure the CPU or GPU difference while Ultra and Balanced render in the foreground.

## Next checkpoint

Skill Flow now displays both typed composition sequences directly from the Rust registry. It links to the existing composition approval path and Queue & History for verified receipts. Its sequence is read-only. Replay statistics remain in the existing dialog.

Qualify the remaining workspaces, the dedicated live Companion renderer, and the overlay interaction fixes on Windows. The [separate Companion interaction branch](https://github.com/triple6xseven/ReflexCore/tree/fix/companion-drag-work-area) preserves a drag and monitor work-area candidate. It passed the Godot rendering and event-handler fixture. The isolated Windows button injection did not initiate a drag, so physical mouse routing and silhouette accuracy remain open. Confirm visual and motion performance on compact and mixed-DPI displays before packaging or updating the installed preview.