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
using System.Windows.Automation;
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
        var modeResult = Detail("");
        var fitResult = Detail("");
        var collection = Detail("");
        var liveMode = Detail("Start the local teammate to enable Learning.");
        AutomationProperties.SetLiveSetting(liveMode, AutomationLiveSetting.Polite);
        Space(pane, liveMode, 8);
        Space(pane, Detail("Join T or CT to collect gameplay samples. You can also enable Learning with F9 in the private match."), 4);
        var row = new WrapPanel();
        Space(pane, row, 8);
        Space(pane, modeResult, 3);
        Space(pane, summary, 8);
        Space(pane, progress, 3);
        Space(pane, collection, 3);
        Space(pane, fitResult, 3);
        var actions = new List<Button>();
        var isBusy = false;
        var reading = false;
        var backendReady = false;
        var currentMode = "off";
        var eligible = 0L;
        var fitAllowed = false;
        var localFit = false;
        var cancelRequested = false;
        var fitStarted = DateTime.MinValue;
        var modeFeedbackUntil = DateTime.MinValue;
        Button fitButton = null;
        Button cancelButton = null;
        Button refreshButton = null;
        Button Add(string caption, Action handler, bool primary = false)
        {
            var button = LivingButton(caption, handler, primary);
            button.Margin = new Thickness(0, 0, 8, 6);
            row.Children.Add(button);
            return button;
        }
        void Enable()
        {
            foreach (var button in actions) button.IsEnabled = !isBusy && csLobby.Ready;
            fitButton.IsEnabled = backendReady && fitAllowed && !isBusy && csLobby.Ready && currentMode == "learn" && eligible >= 24 &&
                csLobby.Actor("learning_admitted").Length == 0;
            cancelButton.IsEnabled = localFit && !cancelRequested;
            refreshButton.IsEnabled = !isBusy && !reading;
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
            var serverMode = csLobby.Actor("learning_mode");
            liveMode.Text = !csLobby.Ready ? "Start the local teammate to enable Learning." : serverMode switch
            {
                "learn" => "Learning on. The game has enabled gameplay sample collection.",
                "observe" => "Observe only. The game has enabled observations.",
                "off" => "Learning off. Click Enable Learning to start collecting.",
                _ => "Waiting for the local game to report its learning mode."
            };
            if (csLobby.LearningRequest.Length > 0 || DateTime.UtcNow >= modeFeedbackUntil)
                modeResult.Text = csLobby.Ready ? csLobby.LearningRequest : "";
            if (isBusy || reading) return;
            if (!TryLearningPaths(out var runner, out var learning))
            {
                backendReady = false;
                summary.Text = "Learning tools or server are unavailable. Start the owned local teammate from Play or restore the complete installation.";
                Enable();
                return;
            }
            var identity = csLobby.Identity;
            string Count(string key) => csLobby.Actor("learning_" + key);
            collection.Text = Count("admitted").Length == 0 ? "" :
                $"This session (v2 evidence)  ·  {Count("admitted")} admitted  ·  {Count("finished")} retained  ·  " +
                $"{Count("reached")} reached  ·  {Count("contact")} combat horizons\n" +
                $"Interrupted: {Count("replanned")} replans, {Count("goal_changed")} goal changes, {Count("life_ended")} life ends. " +
                $"Rejected: {Count("invalid")} invalid, {Count("io_error")} write failures. " +
                $"{Count("no_route")} searches found no route.";
            if (Count("memory_rejected") == "1") collection.Text += "  ·  Legacy policy marker refused.";
            reading = true;
            Enable();
            RunLocalPlayCommand(runner, "cs16 learning status " + Cs16LobbySession.Quote(learning),
                TimeSpan.FromSeconds(4), result =>
            {
                reading = false;
                if (identity != csLobby.Identity)
                {
                    ReadStatus();
                    return;
                }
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
                backendReady = identity.Length == 32 && WidgetSettings.Bool(values, "ready") &&
                    WidgetSettings.String(values, "session") == identity;
                var reportedMode = WidgetSettings.String(values, "mode");
                currentMode = reportedMode.Length == 0 ? "off" : reportedMode;
                eligible = (long)WidgetSettings.Number(values, "samples", 0);
                var validation = WidgetSettings.String(values, "qualification", "NOT_RUN");
                var livePolicy = csLobby.Actor("learning_policy");
                summary.Text = !csLobby.Ready ? "Start the owned local teammate to change learning mode." :
                    !backendReady ? "Waiting for learning tools to confirm this lobby session." :
                    "V1 evaluation " + Display(validation);
                progress.Text = eligible.ToString(CultureInfo.InvariantCulture) + " eligible v1 samples  ·  " +
                    ((long)WidgetSettings.Number(values, "experience_entries", 0)).ToString(CultureInfo.InvariantCulture) + " experience entries";
                fitAllowed = false;
                if (values.TryGetValue("fit_budget", out var budget) && budget is Dictionary<string, object> reservation)
                {
                    var availability = WidgetSettings.String(reservation, "availability");
                    fitAllowed = availability == "available";
                    progress.Text += "  ·  " + (availability switch
                    {
                        "available" => (long)WidgetSettings.Number(reservation, "attempts_remaining", 0) + " fit slots within the campaign limit",
                        "window_expired" => "Fit window expired",
                        "clock_uncertain" => "Fit blocked: system time is inconsistent",
                        "attempts_exhausted" => "Fit attempts exhausted",
                        "updates_exhausted" => "Fit update budget exhausted",
                        _ => "Fit budget unavailable"
                    });
                }
                if (livePolicy.Length == 64) progress.Text += "  ·  Live policy " + livePolicy.Substring(0, 12);
                var activeExperience = WidgetSettings.String(values, "active_experience");
                if (activeExperience.Length != 0) progress.Text += "  ·  Experience " + activeExperience;
                var candidate = WidgetSettings.String(values, "latest_candidate");
                if (candidate.Length != 0) progress.Text += "  ·  v1 candidate " + candidate;
                if (values.TryGetValue("v2_status", out var v2) && v2 is Dictionary<string, object> trained)
                {
                    var v2Candidate = WidgetSettings.String(trained, "candidate");
                    var generation = WidgetSettings.String(trained, "final_weights");
                    var updates = (long)WidgetSettings.Number(trained, "updates", 0);
                    if (v2Candidate.Length == 64 && generation.Length == 64)
                        progress.Text += $"\nV2 candidate {v2Candidate.Substring(0, 12)}  ·  Weights {generation.Substring(0, 12)}  ·  {updates} updates";
                    if (trained.TryGetValue("assessment", out var assessment) && assessment is Dictionary<string, object> panel)
                    {
                        var empirical = WidgetSettings.String(panel, "experience_vs_baseline");
                        var neural = WidgetSettings.String(panel, "neural_vs_experience");
                        var empiricallyChanged = (long)WidgetSettings.Number(panel, "changed_empirical", 0);
                        var neurallyChanged = (long)WidgetSettings.Number(panel, "changed_neural", 0);
                        progress.Text += $"\nEvaluation  ·  Experience vs baseline {empirical} ({empiricallyChanged} changed)  ·  Neural vs experience {neural} ({neurallyChanged} changed)";
                        if (panel.TryGetValue("observed", out var observed) && observed is System.Collections.IList arms &&
                            arms.Count == 3 && arms[0] is int a && arms[1] is int b && arms[2] is int c)
                            progress.Text += $"\nVerified decision and outcome pairs (A/B/C)  ·  {a}/{b}/{c} of 12 per arm";
                    }
                    else progress.Text += "\nEvaluation pending";
                    progress.Text += "\nV2 candidate inactive";
                }
                if (WidgetSettings.Bool(values, "busy")) progress.Text += "  ·  Training";
                else if (currentMode == "learn" && eligible < 24)
                    progress.Text += Count("admitted").Length > 0
                        ? "  ·  Recording v2 evidence. Policy changes require independent evaluation."
                        : $"  ·  Collecting. {24 - eligible} more eligible samples needed for fitting.";
                Enable();
            });
        }

        void SetMode(string mode)
        {
            if (isBusy || !csLobby.Ready) return;
            try
            {
                csLobby.Request("learning", mode);
                modeResult.Text = "Requesting learning mode: " + Display(mode) + ".";
                modeFeedbackUntil = DateTime.UtcNow.AddSeconds(4);
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
            {
                modeResult.Text = "Could not send the learning request to this lobby.";
                modeFeedbackUntil = DateTime.UtcNow.AddSeconds(4);
            }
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
            if (isBusy || !backendReady || !fitAllowed || !csLobby.Ready || eligible < 24 || currentMode != "learn" ||
                csLobby.Actor("learning_admitted").Length > 0 ||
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

        actions.Add(Add("Enable Learning", () => SetMode("learn"), true));
        actions.Add(Add("Observe only", () => SetMode("observe")));
        actions.Add(Add("Turn Learning off", () => SetMode("off")));
        fitButton = Add("Fit v1 practice candidate", Fit);
        cancelButton = Add("Cancel fit", CancelFit);
        refreshButton = Add("Refresh status", ReadStatus);
        Enable();
        refreshCs16Learning = ReadStatus;
        pane.Loaded += (_, _) => ReadStatus();
        var statusRefresh = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
        statusRefresh.Tick += (_, _) => ReadStatus();
        pane.IsVisibleChanged += (_, _) => statusRefresh.IsEnabled = pane.IsVisible && WindowState != WindowState.Minimized;
        StateChanged += (_, _) => statusRefresh.IsEnabled = pane.IsVisible && WindowState != WindowState.Minimized;
        statusRefresh.IsEnabled = pane.IsVisible;
        Closed += (_, _) => statusRefresh.Stop();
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
