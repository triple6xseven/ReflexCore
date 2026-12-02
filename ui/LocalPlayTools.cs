using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed class LocalPlayResult
    {
        internal readonly int ExitCode;
        internal readonly string Output;
        internal LocalPlayResult(int exitCode, string output) { ExitCode = exitCode; Output = output; }

        internal Dictionary<string, object> Object()
        {
            if (ExitCode != 0 || Output.Length > 16384) return new Dictionary<string, object>();
            try
            {
                return new JavaScriptSerializer { MaxJsonLength = 16384, RecursionLimit = 12 }
                    .Deserialize<Dictionary<string, object>>(Output) ?? new Dictionary<string, object>();
            }
            catch (ArgumentException) { return new Dictionary<string, object>(); }
            catch (InvalidOperationException) { return new Dictionary<string, object>(); }
        }
    }

    async void RunLocalPlayCommand(string file, string arguments, TimeSpan timeout, Action<LocalPlayResult> complete,
        CancellationToken cancel = default)
    {
        LocalPlayResult result;
        try
        {
            result = await Task.Run(() =>
            {
                cancel.ThrowIfCancellationRequested();
                using var process = Process.Start(new ProcessStartInfo(file, arguments)
                {
                    WorkingDirectory = projectRoot, UseShellExecute = false, CreateNoWindow = true,
                    RedirectStandardOutput = true, RedirectStandardError = true
                });
                if (process == null) return new LocalPlayResult(-1, "");
                var output = process.StandardOutput.ReadToEndAsync();
                var error = process.StandardError.ReadToEndAsync();
                using var stopProcess = cancel.Register(() =>
                {
                    try { if (!process.HasExited) process.Kill(); }
                    catch (InvalidOperationException) { }
                    catch (Win32Exception) { }
                });
                if (!process.WaitForExit((int)timeout.TotalMilliseconds))
                {
                    try { process.Kill(); } catch (InvalidOperationException) { }
                    return new LocalPlayResult(-1, "");
                }
                cancel.ThrowIfCancellationRequested();
                return output.Wait(300) && error.Wait(300)
                    ? new LocalPlayResult(process.ExitCode, output.Result)
                    : new LocalPlayResult(-1, "");
            });
        }
        catch (OperationCanceledException) { result = new LocalPlayResult(-2, ""); }
        catch (Exception ex) when (ex is IOException || ex is Win32Exception ||
            ex is InvalidOperationException || ex is UnauthorizedAccessException || ex is AggregateException)
        { result = new LocalPlayResult(-1, ""); }
        if (IsLoaded) complete(result);
    }

    void BuildPlayLearning(StackPanel pane)
    {
        var summary = Detail("Read local learning status to see the active mode and verified outcomes.");
        var progress = Detail("");
        var fitResult = Detail("");
        Space(pane, summary, 8);
        Space(pane, progress, 3);
        Space(pane, fitResult, 3);
        var row = new WrapPanel();
        Space(pane, row, 8);
        var actions = new List<Button>();
        var isBusy = false;
        var backendReady = false;
        var currentMode = "off";
        var eligible = 0L;
        var localFit = false;
        var cancelRequested = false;
        var fitStarted = DateTime.MinValue;
        Button fitButton = null;
        Button cancelButton = null;
        Button refreshButton = null;
        Button Add(string caption, Action handler)
        {
            var button = LivingButton(caption, handler);
            button.Margin = new Thickness(0, 0, 8, 6);
            row.Children.Add(button);
            return button;
        }
        void Enable()
        {
            foreach (var button in actions) button.IsEnabled = backendReady && !isBusy;
            fitButton.IsEnabled = backendReady && !isBusy && currentMode == "learn" && eligible >= 24;
            cancelButton.IsEnabled = localFit && !cancelRequested;
            refreshButton.IsEnabled = !isBusy;
        }

        bool TryLearningPaths(out string runner, out string learning)
        {
            var settings = WidgetSettings.Read(Path.Combine(projectRoot, "data", "settings", "cs16-practice.json"));
            var server = WidgetSettings.String(settings, "server_exe");
            runner = Path.Combine(projectRoot, "target", "release", "reflexcore-cs16-learning.exe");
            if (!File.Exists(runner)) runner = Path.Combine(projectRoot, "target", "release", "reflexcore.exe");
            if (!File.Exists(runner)) runner = WidgetSettings.String(settings, "runner_exe");
            learning = "";
            if (server.Length == 0 || !File.Exists(server) || !File.Exists(runner) ||
                !String.Equals(Path.GetFileName(server), "hlds.exe", StringComparison.OrdinalIgnoreCase)) return false;
            learning = Path.Combine(Path.GetDirectoryName(server), "cstrike", "addons", "reflex-lobby", "learning");
            return Directory.Exists(Path.GetDirectoryName(learning));
        }

        void ReadStatus()
        {
            if (isBusy || !TryLearningPaths(out var runner, out var learning))
            {
                if (!isBusy) summary.Text = "Configure an owned lobby server to inspect local learning.";
                return;
            }
            isBusy = true;
            Enable();
            RunLocalPlayCommand(runner, "cs16 learning status " + Cs16LobbySession.Quote(learning),
                TimeSpan.FromSeconds(4), result =>
            {
                isBusy = false;
                var values = result.Object();
                var schema = WidgetSettings.String(values, "schema");
                if (!schema.StartsWith("reflexcore.cs16.learning", StringComparison.Ordinal))
                {
                    backendReady = false;
                    summary.Text = "Learning status unavailable from this local runtime.";
                    progress.Text = "";
                    Enable();
                    return;
                }
                backendReady = WidgetSettings.Bool(values, "ready", true);
                var reportedMode = WidgetSettings.String(values, "mode");
                currentMode = reportedMode.Length == 0 ? "off" : reportedMode;
                eligible = (long)WidgetSettings.Number(values, "samples", 0);
                var validation = WidgetSettings.String(values, "qualification", "NOT_RUN");
                var serverMode = csLobby.Actor("learning_mode");
                var livePolicy = csLobby.Actor("learning_policy");
                summary.Text = "Requested " + Display(currentMode) + "  ·  Server " +
                    (serverMode.Length == 0 ? "unavailable" : Display(serverMode)) +
                    "  ·  Evaluation " + Display(validation);
                progress.Text = eligible.ToString(CultureInfo.InvariantCulture) + " samples  ·  " +
                    ((long)WidgetSettings.Number(values, "experience_entries", 0)).ToString(CultureInfo.InvariantCulture) + " experience entries";
                if (values.TryGetValue("fit_budget", out var budget) && budget is Dictionary<string, object> reservation)
                    progress.Text += "  ·  " + (long)WidgetSettings.Number(reservation, "attempts_remaining", 0) + " fit attempts available";
                if (livePolicy.Length == 64) progress.Text += "  ·  Live policy " + livePolicy.Substring(0, 12);
                var activeExperience = WidgetSettings.String(values, "active_experience");
                if (activeExperience.Length != 0) progress.Text += "  ·  Experience " + activeExperience;
                var candidate = WidgetSettings.String(values, "latest_candidate");
                if (candidate.Length != 0) progress.Text += "  ·  Candidate " + candidate;
                if (WidgetSettings.Bool(values, "busy")) progress.Text += "  ·  Training";
                else if (currentMode == "learn" && eligible < 24) progress.Text += "  ·  Fit requires 24 eligible samples";
                Enable();
            });
        }

        void SetMode(string mode)
        {
            if (isBusy || !TryLearningPaths(out var runner, out var learning)) return;
            isBusy = true;
            Enable();
            RunLocalPlayCommand(runner, "cs16 learning mode " + Cs16LobbySession.Quote(learning) + " " + mode,
                TimeSpan.FromSeconds(4), result =>
            {
                isBusy = false;
                if (result.ExitCode == 0) ReadStatus();
                else { summary.Text = "The runtime did not accept the requested learning mode."; Enable(); }
            });
        }

        void CancelFit()
        {
            if (!localFit || cancelRequested || !TryLearningPaths(out var runner, out var learning)) return;
            cancelRequested = true;
            Enable();
            RunLocalPlayCommand(runner, "cs16 learning cancel " + Cs16LobbySession.Quote(learning),
                TimeSpan.FromSeconds(4), result =>
            {
                if (!localFit) return;
                if (result.ExitCode == 0) fitResult.Text = "Cancellation requested. Waiting for the worker result.";
                else { cancelRequested = false; fitResult.Text = "Cancellation could not be confirmed."; }
                Enable();
            });
        }

        void Fit()
        {
            if (isBusy || eligible < 24 || currentMode != "learn" ||
                !TryLearningPaths(out var runner, out var learning)) return;
            isBusy = localFit = true;
            cancelRequested = false;
            fitStarted = DateTime.UtcNow;
            fitResult.Text = "Training a bounded candidate. The selected policy remains active during fitting.";
            Enable();
            RunLocalPlayCommand(runner, "cs16 learning fit " + Cs16LobbySession.Quote(learning),
                TimeSpan.FromSeconds(58), result =>
            {
                isBusy = localFit = false;
                var values = result.Object();
                var candidate = WidgetSettings.String(values, "candidate");
                if (WidgetSettings.String(values, "state") == "candidate_saved" && candidate.Length != 0)
                    fitResult.Text = "Candidate " + candidate + " saved with " +
                        ((long)WidgetSettings.Number(values, "updates", 0)) + " updates. Held-out qualification pending.";
                else fitResult.Text = "The fit ended without a saved candidate. Inspect the refreshed training status.";
                Enable();
                ReadStatus();
            });
        }

        actions.Add(Add("Learning Off", () => SetMode("off")));
        actions.Add(Add("Observe", () => SetMode("observe")));
        actions.Add(Add("Learn while playing", () => SetMode("learn")));
        fitButton = Add("Fit practice candidate", Fit);
        cancelButton = Add("Cancel fit", CancelFit);
        refreshButton = Add("Refresh status", ReadStatus);
        Enable();
        refreshCs16Learning = ReadStatus;
        pane.Loaded += (_, _) => ReadStatus();
        var cancellation = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromMilliseconds(500) };
        cancellation.Tick += (_, _) =>
        {
            if (!localFit || cancelRequested) return;
            try
            {
                if (File.GetLastWriteTimeUtc(Path.Combine(projectRoot, "data", "bridge", "global-stop.signal")) >= fitStarted)
                    CancelFit();
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        };
        cancellation.Start();
        Closed += (_, _) => { cancellation.Stop(); CancelFit(); };
    }

    void BuildPlayReplays(StackPanel pane)
    {
        var help = Detail("Completed recordings are validated before launch.");
        Space(pane, help, 8);
        var replays = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch, MinHeight = 32 };
        Space(pane, replays, 8);
        var row = new WrapPanel();
        Space(pane, row, 8);
        Button Add(string caption, Action handler)
        {
            var button = LivingButton(caption, handler);
            button.Margin = new Thickness(0, 0, 8, 6);
            row.Children.Add(button);
            return button;
        }
        var script = Path.Combine(projectRoot, "tools", "ReflexCore-CS16Practice.ps1");
        var invocation = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File " + Cs16LobbySession.Quote(script);
        Button refresh = null;
        Button watch = null;
        void Refresh()
        {
            refresh.IsEnabled = false;
            watch.IsEnabled = false;
            RunLocalPlayCommand(Cs16LobbySession.PowerShell, invocation + " -ListReplays", TimeSpan.FromSeconds(12), result =>
            {
                refresh.IsEnabled = true;
                var rows = result.Object();
                replays.Items.Clear();
                if (rows.TryGetValue("replays", out var items) && items is System.Collections.IEnumerable names)
                    foreach (var entry in names)
                        if (entry is string name) replays.Items.Add(name);
                if (replays.Items.Count != 0) replays.SelectedIndex = 0;
                help.Text = result.ExitCode != 0 ? "Replay inspection unavailable." :
                    replays.Items.Count == 0 ? "No completed local recordings." : replays.Items.Count + " completed recordings";
            });
        }
        refresh = Add("List completed replays", Refresh);
        watch = Add("Watch selected replay", () =>
        {
            if (replays.SelectedItem is not string replay) return;
            watch.IsEnabled = false;
            RunLocalPlayCommand(Cs16LobbySession.PowerShell, invocation + " -ReplayName " + Cs16LobbySession.Quote(replay),
                TimeSpan.FromSeconds(15), result =>
                {
                    watch.IsEnabled = replays.SelectedItem != null;
                    help.Text = result.ExitCode == 0 ? "Replay client launched." :
                        "Set up a replay client or choose a completed recording.";
                });
        });
        watch.IsEnabled = false;
        replays.SelectionChanged += (_, _) => watch.IsEnabled = replays.SelectedItem != null;
        Add("Open recordings folder", () => Dispatch(() => actions.GameTool("recordings")));
    }
}
