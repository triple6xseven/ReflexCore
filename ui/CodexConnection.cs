using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed class CodexSetupResult
    {
        public bool success { get; set; }
        public string status { get; set; }
        public string workspace { get; set; }
    }

    static CodexSetupResult RunCodexSetup(string root, string action)
    {
        if (action != "Check" && action != "Connect" && action != "Developer" && action != "Open")
            throw new ArgumentException(nameof(action));
        var helper = Path.Combine(root, "tools", "Connect-ReflexCodex.ps1");
        if (!File.Exists(helper) || !File.Exists(Path.Combine(root, "SOURCE-REVISION.txt")))
            return new CodexSetupResult { status = "package" };
        var start = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"),
            "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"" + helper + "\" -Action " + action + " -Json")
        {
            WorkingDirectory = root, UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardOutput = true, RedirectStandardError = true, StandardOutputEncoding = Encoding.UTF8
        };
        using var child = Process.Start(start);
        child.BeginErrorReadLine();
        var output = child.StandardOutput.ReadToEnd();
        child.WaitForExit();
        var result = new JavaScriptSerializer { MaxJsonLength = 8192 }.Deserialize<CodexSetupResult>(output);
        if (result == null || result.success != (child.ExitCode == 0)) throw new InvalidDataException();
        return result;
    }

    static string CodexHelp(string status) => status switch
    {
        "conflict" => "An existing ReflexCore registration or customized skill needs review. Studio kept it.",
        "profile" => "Open Codex once and check that its profile is writable. Close any other setup and retry.",
        "cli" => "Install or update the Codex app for Windows. Open it once, then restart Studio.",
        "package" => "Use Studio from the current Windows Setup package.",
        "checkout" => "Check access to GitHub and the release folder under your user profile’s source directory. Existing work is kept.",
        "git" => "Install Git for Windows and restart Studio, or connect without the source code.",
        "observer" => "The development reader could not be verified. Repair Studio and retry.",
        "open" => "Open the project folder shown above in the Codex desktop app.",
        "validation" => "Setup could not verify the new settings. Check the Codex profile and retry.",
        "restore" => "The Codex settings changed during setup. Review config.toml and its backup before retrying.",
        "cleanup" => "Check the Codex profile for a leftover .reflexcore- setup folder.",
        _ => "Could not check the Codex installation. Restart Studio and retry."
    };

    void ShowCodexSetup(Window owner, Sw toggle)
    {
        var dialog = new Window
        {
            Title = "Connect Codex", Owner = owner, WindowStartupLocation = WindowStartupLocation.CenterOwner,
            Width = 530, MinWidth = 440, MinHeight = 330, SizeToContent = SizeToContent.Height,
            MaxHeight = Math.Max(330, SystemParameters.WorkArea.Height - 28), ShowInTaskbar = false,
            FontFamily = FontFamily, Background = Brush(current.Bg), Foreground = Brush(current.Text)
        };
        dialog.Resources.MergedDictionaries.Add(Resources);
        var body = new StackPanel { Margin = new Thickness(22) };
        body.Children.Add(Heading("ReflexCore for Codex", 20));
        var info = Detail("Install the bundled skills and connect this Studio to Codex through local MCP. Sharing a window still needs your approval.");
        info.Margin = new Thickness(0, 7, 0, 16);
        body.Children.Add(info);
        var source = new CheckBox { Content = "Set up a development workspace", Foreground = Brush(current.Text) };
        body.Children.Add(source);
        var hint = Detail("Requires Git for Windows. Downloads the exact release from GitHub into your source folder and starts a new branch.", 12);
        hint.Margin = new Thickness(19, 4, 0, 14);
        body.Children.Add(hint);
        var location = new TextBox { IsReadOnly = true, TextWrapping = TextWrapping.Wrap, Visibility = Visibility.Collapsed,
            Background = Brush(current.Card), Foreground = Brush(current.Text), BorderBrush = Brush(current.Track),
            Padding = new Thickness(8), Margin = new Thickness(0, 0, 0, 10) };
        System.Windows.Automation.AutomationProperties.SetName(location, "Development folder");
        body.Children.Add(location);
        var status = Detail("");
        status.Margin = new Thickness(0, 0, 0, 12);
        body.Children.Add(status);
        var commands = new WrapPanel();
        bool busy = false, ready = false, hasFolder = false;
        Button connect = null, open = null;
        connect = LivingButton("Connect", () => Run(source.IsChecked == true ? "Developer" : "Connect"), true);
        open = LivingButton("Open in Codex", () => Run("Open"), true);
        var close = LivingButton("Close", () => dialog.Close());
        foreach (var b in new[] { connect, open, close })
        {
            b.Margin = new Thickness(0, 4, 8, 0);
            b.Padding = new Thickness(13, 7, 13, 7);
            commands.Children.Add(b);
        }
        body.Children.Add(commands);
        void RefreshActions()
        {
            bool add = source.IsChecked == true && !hasFolder;
            connect.Content = !toggle.On ? (ready && !add ? "Enable MCP" : "Connect and enable MCP") :
                ready && add ? "Set up workspace" : "Connect";
            connect.Visibility = ready && toggle.On && !add ? Visibility.Collapsed : Visibility.Visible;
            open.Visibility = hasFolder && toggle.On && ready ? Visibility.Visible : Visibility.Collapsed;
            connect.IsEnabled = open.IsEnabled = !busy;
            source.IsEnabled = !busy && !hasFolder;
        }
        async void Run(string action)
        {
            if (busy) return;
            busy = true;
            RefreshActions();
            status.Text = action switch {
                "Check" => "Checking the local connection…", "Open" => "Opening Codex…",
                "Developer" => "Downloading the source and checking the local reader…", _ => "Connecting Codex…"
            };
            try
            {
                var response = await Task.Run(() => RunCodexSetup(projectRoot, action));
                if (!dialog.IsVisible) return;
                if (!response.success)
                {
                    status.Text = response.status == "missing" ? "Ready to connect. Your current Codex settings will be backed up." : CodexHelp(response.status);
                    return;
                }
                ready = true;
                hasFolder = !string.IsNullOrEmpty(response.workspace);
                source.IsChecked = hasFolder;
                location.Text = response.workspace ?? "";
                location.Visibility = hasFolder ? Visibility.Visible : Visibility.Collapsed;
                if ((action == "Connect" || action == "Developer") && !toggle.On) toggle.IsChecked = true;
                status.Text = toggle.On ? "Connected. Start a new Codex chat to load the skills." : "Registered in Codex. MCP is off in Studio.";
            }
            catch (Exception) { if (dialog.IsVisible) status.Text = CodexHelp("failed"); }
            finally { busy = false; if (dialog.IsVisible) RefreshActions(); }
        }
        source.Click += (_, _) => RefreshActions();
        SetThemedDialogContent(dialog, new ScrollViewer { Content = body, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
        dialog.Loaded += (_, _) => Run("Check");
        dialog.ShowDialog();
    }
}
