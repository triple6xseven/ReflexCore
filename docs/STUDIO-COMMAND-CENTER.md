# Studio Command Center

A new profile opens in Nord with the Ultra preset. **Appearance** lets you change either setting. Existing choices carry over. At compact widths, the navigation reduces to icons and secondary workspaces can stack below the main content. At desktop widths, Overview and Agent have independent inspectors, Queue adds a workflow library, and Skill Flow exposes a canvas beside the registry and node inspector.

| Workspace | Live source |
| --- | --- |
| Runtime status and recent activity | Local queue snapshot and terminal receipts |
| Studio CPU and private memory | Current Studio process |
| Handoff setup | Existing folder and checklist, new report path, existing review queue |
| Skill Flow | Runtime definitions for editor.derive_copy and editor.derive_chain |
| Companion settings | Installed tray and Godot renderer status, desktop pose preview |

The execution strip highlights the state reported by the queue. Verification cannot be disabled from Studio. Graph nodes and links come from the Rust registry. The visual graph is read-only and configuration continues through the existing composition approval dialog.

The glass uses separate surface tint, inner depth, directional specular edges and localized bloom. Rounded clips follow card size on layout. Overview places the task composer under the orbital emblem, uses larger workflow cards and shows current-task and verification evidence in separate panels. Preview uses the existing request review path.

Appearance offers independent panel opacity and desktop backdrop transparency. On a supported Windows 11 compositor, native workspaces use Desktop Acrylic beneath their tinted surfaces. A zero backdrop setting, high contrast, Performance, system chrome and hosted WinForms pages use an opaque window. Foreground text retains full opacity. Orbital and ribbon geometry uses cached layers and one bounded decorative clock.

The native GUI host runs the existing control code and WPF window in one process. Launch from the desktop shortcut or packaged launcher. The tray and script-backed jobs retain their existing background tools.
## Launch and test

~~~powershell
dotnet build tools/ReflexCore.StudioHost.csproj -c Release
.\tools\Start-ReflexCore.ps1
powershell.exe -NoProfile -STA -File tools/ReflexCore-ControlCenter.ps1 -UiSmoke
.\tools\bin\Release\net48\ReflexCore.StudioHost.exe C:\path\to\ReflexCore Overview
~~~

Studio is the default interface. When an installation path is supplied, Studio uses that installation's queue, settings, and tray. Desktop and tray launches share the Control Center window identity.

Fine ribbons drift across the header while three broad light fields breathe beneath the translucent workspace surfaces. The lower sidebar wave is fixed to the background and stays in place when navigation is hovered or scrolled. Execution and activity reflect light inside their own panels. The emblem reserves room for its full orbital motion, including at compact widths. Primary and selected controls use a luminous rim with distinct hover, focus, and pressed states. The rounded caption control groups Minimize, Maximize or Restore, and Close; its middle glyph reflects the window state. One WPF clock drives the decorative surfaces. Performance mode, reduced motion, and Visual Effects Off hide the ambient surfaces. The clock stops while inactive or minimized. The emblem briefly brightens when the queue presents a new verified receipt. Native WPF switches share one theme template, expose the Windows Toggle automation pattern, and save the same setting whether invoked by mouse, keyboard, or accessibility tools.

Windows acceptance opened all five views at 1440 × 880, selected the six-step sequence from the active registry and checked that Agent prevents submission before selecting its inputs. The smoke test exercised queue controls, the inline handoff approval boundary, 47 palettes and compact navigation. The captures use an isolated profile and an empty recent-task view.

## Windows rendering observations

The screenshot baseline used installed revision 2d19af4 at 1440 × 880 physical pixels and 96 DPI. The visual reference was 1672 × 941. The comparison used normalized viewport coordinates. The main changes addressed the header and inspector alignment, emphasis of the preview action, and the depth and scale of the orbital ribbons.

On the 8 GB, 12-logical-processor machine, the cached rendering build was sampled once per preset for five seconds in the foreground with an empty queue. Studio used 103.2 MiB private memory and 47.3% of one logical core in Ultra, 103.6 MiB and 26.2% in Balanced, and 81.4 MiB and 9.3% in Performance. These observations do not include GPU usage. The smoke test also asserts that the decorative clock stops in Performance, with Visual Effects Off, and when minimized.

With effects off and opacity fixed, the same pixel over two controlled desktop backgrounds changed from #571F22 to #064548 with Acrylic at 44% and stayed #0B191E in opaque mode. The controlled test changed the window behind Studio and did not change the user's wallpaper. The current pass covers the shared native materials and Overview. Legacy hosted controls, multiple physical DPI configurations and a full visual comparison in every workspace still need separate qualification.
![Studio Command Center showing the composer, live runtime status, and execution stages](screenshots/studio-command-center.png)

![Studio Agent showing the inline folder verification form and task inspector](screenshots/studio-command-center-agent.png)

![Studio Skill Flow with the runtime's six-step composition and node inspector](screenshots/studio-command-center-skill-flow.png)

Companion controls and renderer status are available in the new workspace. The live model is still displayed on the desktop. An embedded live model, a native port of the remaining hosted runtime pages, and active-motion GPU qualification are outstanding.
