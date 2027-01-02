// Load the real Studio window and Replay panel with a disposable library.
// No tray, settings writes, model, install or MCP registration.
using System;
using System.IO;
using System.Reflection;
using System.Windows;
using System.Windows.Interop;
using Forms = System.Windows.Forms;

internal sealed partial class ReplayLab
{
    const BindingFlags Instance = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
    readonly string scratch;
    readonly Window shell;
    readonly object desk;
    readonly Assembly studio;

    internal static object Get(object owner, string name) =>
        owner.GetType().GetField(name, Instance).GetValue(owner);
    internal static object Call(object owner, string name, params object[] args) =>
        owner.GetType().GetMethod(name, Instance).Invoke(owner, args);

    ReplayLab(string assembly, string root, string scratch, bool overview, bool rememberChoices)
    {
        this.scratch = scratch;
        studio = Assembly.LoadFrom(assembly);
        var pages = new Forms.TabControl();
        for (int i = 0; i < 6; ++i) pages.TabPages.Add("Lab " + i);
        var window = studio.GetType("ReflexCore.Studio.StudioWindow", true);
        shell = (Window)Activator.CreateInstance(window, pages, "Nord", new Action<string>(_ => {}),
            new Action(() => {}), new Func<string>(() => "Lab"), root, null, overview, false);
        shell.Title = "ReflexCore Studio · Isolated Replay lab";
        shell.WindowStartupLocation = WindowStartupLocation.Manual;
        var work = SystemParameters.WorkArea;
        shell.Left = work.Left + Math.Max(0, work.Width - 885);
        shell.Top = work.Top + 25;
        shell.Width = 845;
        shell.Height = Math.Min(890, work.Height - 50);
        var hwnd = new WindowInteropHelper(shell).EnsureHandle();
        // Keep recordings disposable. Only the explicit choice lab shares its
        // opt-in, encrypted examples across sibling sessions.
        var type = window.GetNestedType("ReplayDesk", BindingFlags.NonPublic);
        var presets = Path.Combine(scratch, "presets");
        object[] args = rememberChoices
            ? new object[] { shell, hwnd, presets, Path.Combine(Directory.GetParent(scratch).FullName, "choices") }
            : new object[] { shell, hwnd, presets };
        desk = Activator.CreateInstance(type, Instance, null, args, null);
        window.GetField("replay", Instance).SetValue(shell, desk);
    }

    void Open()
    {
        shell.Show();
        var launcher = (System.Windows.Controls.Button)Get(shell, "replayLauncher");
        if (!launcher.IsVisible || !launcher.IsEnabled) throw new InvalidDataException("workspace_launcher");
        object page = Get(shell, "active");
        void OpenReplay() => launcher.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
        OpenReplay();
        var panel = (Window)Get(desk, "panel");
        OpenReplay();
        if (!panel.IsVisible || Get(desk, "panel") != panel || !Equals(page, Get(shell, "active")))
            throw new InvalidDataException("workspace_reopen");
        // Give assistive clients an addressable top-level test window. No
        // change to the panel's commands, recording hook or foreground rules.
        panel.Owner = null;
        panel.ShowInTaskbar = true;
        panel.Activate();
        panel.Closed += (_, _) => { if (shell.IsVisible) shell.Dispatcher.BeginInvoke(new Action(shell.Close)); };
    }

    [STAThread]
    static int Main(string[] args)
    {
        bool study = args.Length == 6 && args[0] == "--study";
        bool choices = args.Length == 4 && args[0] == "--interactive-choices";
        if (!study && !choices && (args.Length != 4 || args[0] != "--interactive")) return 2;
        if (!File.Exists(args[1]) || !Directory.Exists(args[2]) || Directory.Exists(args[3])) return 2;
        var dir = Directory.CreateDirectory(args[3]).FullName;
        try
        {
            var app = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
            // Only the interactive preview starts on the real task composer.
            // Keep the study host's original fixture surface and load profile.
            var host = new ReplayLab(Path.GetFullPath(args[1]), Path.GetFullPath(args[2]), dir, !study, choices);
            app.MainWindow = host.shell;
            host.Open();
            if (study) host.OfferStudy(args[4], args[5]);
            return app.Run();
        }
        catch (Exception ex)
        {
            File.WriteAllText(Path.Combine(dir, "failure.txt"), ex.GetBaseException().ToString());
            return 3;
        }
    }
}
