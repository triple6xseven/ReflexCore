global using System.Collections.Generic;
global using System.Linq;
global using System.Threading.Tasks;
global using System.Web.Script.Serialization;

using System;
using System.Diagnostics;
using System.IO;
using System.Threading;
using System.Windows.Forms;
using ReflexCore.Control;

internal static class StudioHost
{
    [STAThread]
    static int Main(string[] args)
    {
        if (args.Length != 0 && args[0] == "--companion-setting")
            return args.Length == 3 ? ReflexCore.Bridge.WidgetPreferences.RendererChange(args[1], args[2]) : 2;
        return RunStudio(args);
    }

    // The short-lived settings helper does not initialize WPF or WinForms.
    [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
    static int RunStudio(string[] args)
    {
        try
        {
            if (args.Length < 1 || args.Length > 2)
                throw new ArgumentException("An installation directory and optional Studio page are required.");
            string root = Path.GetFullPath(args[0]);
            string page = args.Length == 2 ? args[1] : "Overview";
            bool localMatchPreview = page == "LocalMatchPreview";
            if (!localMatchPreview && page != "MediaWidget" && page != "Shelf" && page != "Overview" && page != "Agent" && page != "Models" && page != "Diagnostics")
                throw new ArgumentException("Unknown Studio page.");
            if (!File.Exists(Path.Combine(root, "tasks", "verify-handoff.ps1")) ||
                !File.Exists(Path.Combine(root, "tools", "ReflexCore-Tray.ps1")))
                throw new DirectoryNotFoundException("The selected ReflexCore installation is incomplete.");

            if (File.Exists(Path.Combine(root, "portable.flag")))
                Environment.SetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY", Path.Combine(root, "data", "companion3d"));

            // The queue display can outlive Studio. It owns neither the Studio
            // supervisor endpoint nor a tray or download worker.
            if (page == "MediaWidget")
            {
                ReflexCore.Studio.StudioWindow.RunMediaWidget(root, ReflexThemeCatalog.Load().Name);
                return 0;
            }

            // A private game preview uses its own CS session. Starting the desktop
            // tray and Companion here also consumes memory needed by GoldSrc.
            if (!localMatchPreview)
            {
                ReflexCore.Studio.StudioTaskbar.RegisterProcess();
                EnsureTray(root);
            }
            Center.Run(root, page);
            return 0;
        }
        catch (Exception error)
        {
            MessageBox.Show(error.Message, "ReflexCore Studio", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }

    static void EnsureTray(string root)
    {
        try
        {
            // Exclusion only. The Studio verifies the task endpoint for its
            // own runtime root before reporting readiness or signaling it.
            using (Mutex.OpenExisting(@"Local\ReflexCoreAgentTray")) { }
        }
        catch (UnauthorizedAccessException) { }
        catch (WaitHandleCannotBeOpenedException)
        {
            var powershell = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe");
            var script = Path.Combine(root, "tools", "ReflexCore-Tray.ps1");
            try
            {
                using (Process.Start(new ProcessStartInfo(powershell,
                    "-NoLogo -NoProfile -NonInteractive -STA -File \"" + script + "\"")
                {
                    WorkingDirectory = root,
                    UseShellExecute = false,
                    CreateNoWindow = true
                })) { }
            }
            catch (System.ComponentModel.Win32Exception error)
            {
                Trace.TraceWarning("Tray could not start (Win32 error {0}).", error.NativeErrorCode);
            }
        }
    }
}
