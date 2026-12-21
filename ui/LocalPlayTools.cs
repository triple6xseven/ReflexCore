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
        internal readonly string FailureDetail;
        internal LocalPlayResult(int exitCode, string output, string failureDetail = "")
        {
            ExitCode = exitCode;
            Output = output;
            FailureDetail = failureDetail;
        }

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

    static void StopLocalPlayProcess(Process process)
    {
        try { if (!process.HasExited) process.Kill(); }
        catch (InvalidOperationException) { }
        catch (Win32Exception) { }
    }

    static LocalPlayResult InvokeLocalPlayProcess(string directory, string file, string arguments, TimeSpan timeout,
        CancellationToken cancel)
    {
        var cancelled = new LocalPlayResult(-2, "", "The check was cancelled. Select Check integration to run it again.");
        try
        {
            cancel.ThrowIfCancellationRequested();
            using var process = Process.Start(new ProcessStartInfo(file, arguments)
            {
                WorkingDirectory = directory, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true
            });
            if (process == null)
                return new LocalPlayResult(-1, "", "The check process could not start. Reopen Studio and retry.");
            var output = process.StandardOutput.ReadToEndAsync();
            var error = process.StandardError.ReadToEndAsync();
            using var stopProcess = cancel.Register(() => StopLocalPlayProcess(process));
            if (!process.WaitForExit((int)timeout.TotalMilliseconds))
            {
                StopLocalPlayProcess(process);
                if (!process.WaitForExit(1000))
                    return new LocalPlayResult(-3, "", "The check reached its time limit and Windows could not confirm process exit. Wait for it to close before retrying.");
                if (cancel.IsCancellationRequested) return cancelled;
                return new LocalPlayResult(-3, "",
                    "The check reached its time limit. Finish any game or Setup update in progress, then retry.");
            }
            if (cancel.IsCancellationRequested) return cancelled;
            if (!Task.WaitAll(new Task[] { output, error }, 600))
                return new LocalPlayResult(-1, "", "The check ended before its output was ready. Reopen Studio and retry.");
            if (cancel.IsCancellationRequested) return cancelled;
            var code = process.ExitCode;
            if (code == 0) return new LocalPlayResult(0, output.Result);
            // PowerShell can put file paths in stderr. Keep its known error category instead of displaying private paths.
            var stderr = error.Result;
            var detail = stderr.IndexOf("PSSecurityException", StringComparison.OrdinalIgnoreCase) >= 0
                ? "Windows blocked the verification script. Check PowerShell script policy for this Studio installation."
                : stderr.IndexOf("UnauthorizedAccess", StringComparison.OrdinalIgnoreCase) >= 0
                    ? "The check was denied access. Check Studio's file permissions and retry."
                    : stderr.IndexOf("PathNotFound", StringComparison.OrdinalIgnoreCase) >= 0
                        ? "A check dependency is missing. Verify the current Studio installation and try again."
                        : $"The check process returned exit code {code}. Reopen Studio from its active installation and retry.";
            return new LocalPlayResult(code, output.Result, detail);
        }
        catch (OperationCanceledException) { return cancelled; }
        catch (Win32Exception ex) when (ex.NativeErrorCode == 2 || ex.NativeErrorCode == 3)
        { return new LocalPlayResult(-1, "", "The check program is missing. Verify Studio and Windows PowerShell, then retry."); }
        catch (Win32Exception ex) when (ex.NativeErrorCode == 5)
        { return new LocalPlayResult(-1, "", "Windows denied access to the check program. Check file permissions and retry."); }
        catch (Exception ex) when (ex is IOException || ex is Win32Exception ||
            ex is InvalidOperationException || ex is UnauthorizedAccessException || ex is AggregateException)
        { return new LocalPlayResult(-1, "", "Studio could not read the check result. Reopen Studio and retry."); }
    }

    async void RunLocalPlayCommand(string file, string arguments, TimeSpan timeout, Action<LocalPlayResult> complete,
        CancellationToken cancel = default)
    {
        var result = await Task.Run(() => InvokeLocalPlayProcess(projectRoot, file, arguments, timeout, cancel));
        if (IsLoaded) complete(result);
    }

    void BuildPlayLearning(StackPanel pane)
    {
        var summary = Heading("Waiting for the local match", 16);
        var progress = Detail("");
        var modeResult = Detail("");
        var fitResult = Detail("");
        var collection = Detail("");
        var recovery = Detail("");
        Space(pane, Detail("Observe and Learn collect eligible approaches in your match. Fitting is a separate action."), 4);
        Space(pane, summary, 8);
        var row = new WrapPanel();
        Space(pane, row, 8);
        Space(pane, modeResult, 3);
        Space(pane, collection, 3);
        Space(pane, recovery, 3);
        Space(pane, progress, 8);
        Space(pane, fitResult, 3);
        var modes = new Dictionary<string, Button>();
        var isBusy = false;
        var reading = false;
        var backendReady = false;
        var currentMode = "";
        var requestId = "";
        var requestSession = "";
        var requestedMode = "";
        var requestClock = new Stopwatch();
        var countsSession = "";
        var lastCounts = "";
        var historySession = "";
        var historyDue = DateTime.MinValue;
        var eligible = 0L;
        var trainingSession = "";
        var trainingMode = "";
        var fitAllowed = false;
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
            foreach (var button in modes.Values) button.IsEnabled = !isBusy && csLobby.Ready;
            fitButton.IsEnabled = backendReady && fitAllowed && !isBusy && csLobby.Ready &&
                trainingSession == csLobby.Identity && currentMode == "learn" && trainingMode == "learn" && eligible >= 24 &&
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

        string ModeLabel(string mode) => mode == "learn" ? "Learn" : mode == "observe" ? "Observe" : "Off";
        string Count(string key) => csLobby.Actor("learning_" + key);
        void ReadLive()
        {
            var identity = csLobby.Identity;
            var fresh = csLobby.FreshLearningPacket;
            var reported = fresh ? Count("mode") : "";
            currentMode = modes.ContainsKey(reported) ? reported : "";
            foreach (var item in modes)
            {
                bool selected = item.Key == currentMode;
                var button = item.Value;
                var caption = ModeLabel(item.Key) + (selected ? "  ✓" : "");
                if (!Equals(button.Content, caption))
                {
                    button.Content = caption;
                    button.SetResourceReference(StyleProperty, selected ? "LivingPrimary" : "LivingButton");
                }
            }
            summary.Text = currentMode != "" ? "Server-confirmed mode  ·  " + ModeLabel(currentMode) :
                csLobby.Ready ? "Waiting for a fresh Learning report from this server." :
                csLobby.State == "failed" ? "No live collection  ·  Check Studio local server above." : "No live collection  ·  Start the local teammate.";
            if (csLobby.Ready && !fresh && Count("mode").Length != 0 && Count("session").Length == 0)
                summary.Text = csLobby.FreshActorPacket ? "The player is connected. Learning setup is incomplete. Check the prepared lobby and restart it." :
                    "The loaded game module cannot identify this Learning session. Update the server module and restart the lobby.";

            if (fresh && csLobby.Actor("practice") == "armed")
                summary.Text += "  ·  Aim practice waiting for spawn";
            else if (fresh && csLobby.Actor("practice") == "active")
                summary.Text += "  ·  Collection suspended for aim practice";
            else if (fresh && csLobby.Actor("practice") == "finished")
                summary.Text += "  ·  Collection resumes next round after aim practice";

            var controller = fresh ? Count("policy") : "";
            if (controller.Length == 64) summary.Text += "  ·  Controller " + controller.Substring(0, 12);
            if (requestSession.Length != 0 && requestSession != identity)
            {
                modeResult.Text = requestId.Length == 0 ? "" : "The match ended before the request was confirmed.";
                requestSession = requestId = "";
            }
            if (requestId.Length != 0)
            {
                if (fresh && Count("request") == requestId && currentMode == requestedMode)
                {
                    modeResult.Text = "The game confirmed " + ModeLabel(requestedMode) + ".";
                    requestId = "";
                }
                else if (csLobby.LearningRequestId == requestId && csLobby.LearningRequest.Length > 0)
                {
                    modeResult.Text = csLobby.LearningRequest;
                    requestId = "";
                }
                else if (requestClock.Elapsed >= TimeSpan.FromSeconds(7))
                    modeResult.Text = "The game has not confirmed " + ModeLabel(requestedMode) +
                        ". Check the live server and retry the mode if needed.";
            }
            if (fresh && Count("admitted").Length > 0)
            {
                countsSession = identity;
                lastCounts = $"{Count("admitted")} admitted  ·  {Count("finished")} retained  ·  " +
                    $"{Count("reached")} reached  ·  {Count("contact")} combat horizons\n" +
                    $"Interrupted: {Count("replanned")} replans, {Count("goal_changed")} goal changes, {Count("life_ended")} life ends. " +
                    $"Rejected: {Count("invalid")} invalid, {Count("io_error")} write failures. {Count("no_route")} searches found no route.";
                if (Count("memory_rejected") == "1") lastCounts += "  ·  Legacy policy marker refused.";
            }
            collection.Text = lastCounts.Length == 0 ? "" :
                (countsSession == identity && fresh ? "This match  ·  " : "Last observed counters  ·  ") + lastCounts;
            Enable();
        }

        void ReadStatus()
        {
            ReadLive();
            if (isBusy || reading) return;
            var identity = csLobby.Identity;
            if (identity == historySession && DateTime.UtcNow < historyDue) return;
            historySession = identity;
            historyDue = DateTime.UtcNow.AddSeconds(12);
            if (!TryLearningPaths(out var runner, out var learning))
            {
                backendReady = false;
                progress.Text = "Stored training history unavailable. Check the local installation.";
                Enable();
                return;
            }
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
                    progress.Text = "Stored training history unavailable from this local runtime.";
                    Enable();
                    return;
                }
                backendReady = identity.Length == 32 && WidgetSettings.Bool(values, "ready") &&
                    WidgetSettings.String(values, "session") == identity;
                trainingSession = backendReady ? identity : "";
                trainingMode = WidgetSettings.String(values, "mode");
                eligible = (long)WidgetSettings.Number(values, "samples", 0);
                var validation = WidgetSettings.String(values, "qualification", "NOT_RUN");
                progress.Text = "Training history  ·  V1 evaluation " + Display(validation) + "  ·  " +
                    eligible.ToString(CultureInfo.InvariantCulture) + " eligible v1 samples  ·  " +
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
                else if (eligible < 24 && fitAllowed)
                    progress.Text += $"  ·  V1 fitting requires {24 - eligible} more eligible v1 samples.";
                Enable();
            });
        }

        void SetMode(string mode)
        {
            if (isBusy || !csLobby.Ready) return;
            try
            {
                requestId = csLobby.RequestLearning(mode);
                requestSession = csLobby.Identity;
                requestedMode = mode;
                requestClock.Restart();
                historyDue = DateTime.MinValue;
                modeResult.Text = requestId.Length > 0 ? "Waiting for the game to confirm " + ModeLabel(mode) + "…" :
                    "Sent " + ModeLabel(mode) + " to the legacy lobby service. Update the service and module for per-click confirmation.";
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException || ex is InvalidOperationException)
            {
                requestId = "";
                modeResult.Text = "Could not send the learning request to this lobby.";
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
            if (isBusy || !backendReady || !fitAllowed || !csLobby.Ready || eligible < 24 ||
                trainingSession != csLobby.Identity || trainingMode != "learn" ||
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
                historyDue = DateTime.MinValue;
                ReadStatus();
            });
        }

        Button inspectRecovery = null;
        void InspectRecovery()
        {
            var dialog = new Microsoft.Win32.OpenFileDialog
            {
                Title = "Open recovery probe evidence",
                Filter = "Recovery probe receipt (recovery-obstruction.json)|recovery-obstruction.json",
                CheckFileExists = true
            };
            if (dialog.ShowDialog(this) != true ||
                !string.Equals(Path.GetFileName(dialog.FileName), "recovery-obstruction.json", StringComparison.OrdinalIgnoreCase)) return;
            TryLearningPaths(out var runner, out _);
            if (!File.Exists(runner))
            {
                recovery.Text = "Recovery verification is unavailable in this runtime.";
                return;
            }
            inspectRecovery.IsEnabled = false;
            recovery.Text = "Reading recovery evidence…";
            RunLocalPlayCommand(runner, "cs16 learning inspect-obstruction " +
                Cs16LobbySession.Quote(Path.GetDirectoryName(dialog.FileName)), TimeSpan.FromSeconds(6), result =>
            {
                inspectRecovery.IsEnabled = true;
                var values = result.Object();
                if (WidgetSettings.String(values, "schema") != "reflexcore.cs16.obstruction-readback.v1" ||
                    !values.TryGetValue("trials", out var items) || items is not System.Collections.IList trials)
                {
                    recovery.Text = "Recovery evidence could not be verified.";
                    return;
                }
                var diagnostic = values.TryGetValue("diagnostic", out var detail)
                    ? detail as Dictionary<string, object> : null;
                var refusal = diagnostic == null ? "" : WidgetSettings.String(diagnostic, "refusal");
                if (trials.Count == 0 && refusal.Length > 0)
                {
                    recovery.Text = $"Obstruction diagnostic refused · {refusal.Replace('_', ' ')} · No comparative trials";
                    return;
                }
                if (trials.Count != 4)
                {
                    recovery.Text = "Recovery evidence could not be verified.";
                    return;
                }
                var verified = 0;
                var disproved = 0;
                var interrupted = 0;
                var unobserved = 0;
                foreach (var item in trials)
                {
                    if (item is not Dictionary<string, object> trial) continue;
                    switch (WidgetSettings.String(trial, "outcome"))
                    {
                        case "verified": verified++; break;
                        case "disproved": disproved++; break;
                        case "interrupted": interrupted++; break;
                        case "unobserved": unobserved++; break;
                    }
                }
                if (verified + disproved + interrupted + unobserved != 4)
                {
                    recovery.Text = "Recovery evidence contained an unknown outcome.";
                    return;
                }
                var gate = WidgetSettings.Bool(values, "qualified_probe") ? "passed" : "not qualified";
                var prefix = diagnostic != null && WidgetSettings.Bool(diagnostic, "admitted")
                    ? "Obstruction diagnostic passed · " : "";
                recovery.Text = $"{prefix}Recovery probe {gate} · {verified}/4 verified · {disproved} disproved · " +
                    $"{interrupted} interrupted · {unobserved} unobserved";
            });
        }
        inspectRecovery = Add("Inspect recovery probe", InspectRecovery);

        foreach (var mode in new[] { "off", "observe", "learn" })
            modes.Add(mode, Add(ModeLabel(mode), () => SetMode(mode)));
        fitButton = Add("Fit v1 practice candidate", Fit);
        cancelButton = Add("Cancel fit", CancelFit);
        refreshButton = Add("Refresh status", () => { historyDue = DateTime.MinValue; ReadStatus(); });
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
