# Studio Command Center

Studio uses Emerald Current by default. Appearance can switch the window to Graphite Pulse or another supported theme. At compact widths, the navigation reduces to icons and secondary workspaces can stack below the main content. At desktop widths, Overview and Agent have independent inspectors, Queue adds a workflow library, and Skill Flow exposes a canvas beside the registry and node inspector.

| Workspace | Live source |
| --- | --- |
| Runtime status and recent activity | Local queue snapshot and terminal receipts |
| Studio CPU and private memory | Studio process, including its PowerShell host |
| Handoff setup | Existing folder and checklist, new report path, existing review queue |
| Skill Flow | Runtime definitions for editor.derive_copy and editor.derive_chain |
| Companion settings | Installed tray and Godot renderer status, desktop pose preview |

The execution strip highlights the state reported by the queue. Verification cannot be disabled from Studio. Graph nodes and links come from the Rust registry. The visual graph is read-only and configuration continues through the existing composition approval dialog.

## Launch and test

~~~powershell
dotnet build ui/ReflexCore.Studio.csproj -c Release
powershell.exe -NoProfile -STA -File tools/ReflexCore-ControlCenter.ps1 -UiSmoke
powershell.exe -NoProfile -STA -File tools/ReflexCore-ControlCenter.ps1 -RuntimeRoot C:\path\to\ReflexCore
~~~

Studio is the default interface. When an installation path is supplied, Studio uses that installation's queue, settings, and tray. Desktop and tray launches share the Control Center window identity.

Fine ribbons drift across the header while three broad light fields breathe beneath the translucent workspace surfaces. The lower sidebar wave is fixed to the background and stays in place when navigation is hovered or scrolled. Execution and activity reflect light inside their own panels. The emblem reserves room for its full orbital motion, including at compact widths. Primary and selected controls use a luminous rim with distinct hover, focus, and pressed states. The rounded caption control groups Minimize, Maximize or Restore, and Close; its middle glyph reflects the window state. One WPF clock drives the decorative surfaces. Performance mode, reduced motion, and Visual Effects Off hide the ambient surfaces. The clock stops while inactive or minimized. The emblem briefly brightens when the queue presents a new verified receipt. Native WPF switches share one theme template, expose the Windows Toggle automation pattern, and save the same setting whether invoked by mouse, keyboard, or accessibility tools.

Windows acceptance opened all five views at 1440 × 880, selected the six-step sequence from the active registry and checked that Agent prevents submission before selecting its inputs. The smoke test exercised queue controls, the inline handoff approval boundary, 47 palettes and compact navigation. The captures use an isolated profile and an empty recent-task view.

![Studio Command Center showing the composer, live runtime status, and execution stages](screenshots/studio-command-center.png)

![Studio Agent showing the inline folder verification form and task inspector](screenshots/studio-command-center-agent.png)

![Studio Skill Flow with the runtime's six-step composition and node inspector](screenshots/studio-command-center-skill-flow.png)

Companion controls and renderer status are available in the new workspace. The live model is still displayed on the desktop. An embedded live model, a native port of the remaining hosted runtime pages, and active-motion GPU qualification are outstanding.
