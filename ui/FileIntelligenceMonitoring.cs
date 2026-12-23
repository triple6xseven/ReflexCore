using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class FileWorkspace
    {
        readonly Dictionary<long, MonitorRun> monitorRuns = new();
        readonly Dictionary<long, MonitorActivity> monitorActivity = new();
        readonly HashSet<long> monitorChanges = new();
        readonly HashSet<long> monitorStopRequested = new();
        readonly TextBlock liveActivityText = Detail("");
        bool monitorPreferencesLoaded, stopBeforeRestore, closingMonitoring;
        CheckBox automaticUpdates;
        Button monitorPause;

        MonitorActivity Activity(long scope)
        {
            if (!monitorActivity.TryGetValue(scope, out var state))
                monitorActivity.Add(scope, state = new MonitorActivity());
            return state;
        }

        FrameworkElement BuildMonitoringControls()
        {
            var buttons = new WrapPanel();
            automaticUpdates = new CheckBox
            {
                Content = "Automatic updates",
                IsChecked = false,
                Margin = new Thickness(0, 0, 12, 5),
                VerticalAlignment = VerticalAlignment.Center,
                ToolTip = "Watch this indexed scope while Studio is open. Turn off to stop watching."
            };
            automaticUpdates.SetResourceReference(Control.ForegroundProperty, "Text");
            automaticUpdates.Click += (_, _) =>
            {
                if (selected != null)
                    _ = SetMonitoring(selected, automaticUpdates.IsChecked == true ? "enabled" : "disabled");
            };
            buttons.Children.Add(automaticUpdates);
            monitorPause = FileButton(buttons, "Pause monitoring", () =>
            {
                if (selected == null) return;
                _ = SetMonitoring(selected, monitorRuns.ContainsKey(selected.id) ? "paused" : "enabled");
            });
            monitorPause.ToolTip = "Pause until you resume. Resuming reconciles missed changes.";
            return buttons;
        }

        void UpdateMonitoringControls()
        {
            if (automaticUpdates == null || monitorPause == null) return;
            bool canChange = !closingMonitoring && selected != null && !listing && !removing && scan == null &&
                !monitorChanges.Contains(selected.id);
            bool enabled = selected?.monitoring is "enabled" or "paused";
            automaticUpdates.IsEnabled = canChange;
            automaticUpdates.IsChecked = enabled;
            bool running = selected != null && monitorRuns.TryGetValue(selected.id, out var run) &&
                !run.Stop.IsCancellationRequested;
            string label = running ? "Pause monitoring" :
                selected?.monitoring == "paused" ? "Resume monitoring" : "Retry monitoring";
            monitorPause.Content = label;
            AutomationProperties.SetName(monitorPause, label);
            monitorPause.IsEnabled = canChange;
            monitorPause.Visibility = enabled ? Visibility.Visible : Visibility.Collapsed;
        }

        void RestoreMonitoring(Scope[] snapshots)
        {
            if (monitorPreferencesLoaded) return;
            monitorPreferencesLoaded = true;
            foreach (var scope in snapshots.Where(scope => scope.monitoring == "enabled"))
            {
                if (stopBeforeRestore) _ = SetMonitoring(scope, "disabled");
                else StartMonitoring(scope);
            }
        }

        Scope FindScope(long id) => (scopes.ItemsSource as Scope[])?.FirstOrDefault(scope => scope.id == id);

        async Task PersistMonitoring(long id, string mode)
        {
            var response = await Run<MonitorPreference>("monitor", new { scope = id, mode }, CancellationToken.None);
            if (response.scope != id || response.monitoring != mode)
                throw new InvalidDataException("The file index did not confirm the monitoring preference.");
            if (FindScope(id) is Scope scope) scope.monitoring = mode;
        }

        async Task SetMonitoring(Scope scope, string mode)
        {
            long id = scope.id;
            if (closed || !monitorChanges.Add(id)) return;
            UpdateControls();
            try
            {
                status.Text = mode == "enabled" ? "Saving live monitoring preference…" :
                    "Saving the monitor preference and stopping its worker…";
                if (mode == "enabled")
                {
                    await PersistMonitoring(id, mode);
                    if (monitorStopRequested.Contains(id)) await PersistMonitoring(id, "disabled");
                    else if (!closed && FindScope(id) is Scope current) StartMonitoring(current);
                }
                else
                {
                    // End the exact watcher before writing preference changes so
                    // a pending reconciliation cannot block Stop or Pause.
                    await StopMonitorWorker(id);
                    string savedMode = monitorStopRequested.Contains(id) ? "disabled" : mode;
                    await PersistMonitoring(id, savedMode);
                    if (savedMode == "paused" && monitorStopRequested.Contains(id))
                        await PersistMonitoring(id, "disabled");
                    Remember(Activity(id), mode == "paused" && !monitorStopRequested.Contains(id)
                        ? "Monitoring paused" : "Monitoring stopped");
                }
                if (!closed) status.Text = "";
            }
            catch (Exception error) when (IndexError(error))
            {
                if (!closed) status.Text = "Could not save the monitoring preference. " + ReadableError(error);
            }
            finally
            {
                monitorChanges.Remove(id);
                monitorStopRequested.Remove(id);
                if (!closed) { PresentMonitoring(); UpdateControls(); FinishMonitoringClose(); }
            }
        }

        void StartMonitoring(Scope scope)
        {
            if (closed || closingMonitoring || scope.monitoring != "enabled" || monitorRuns.ContainsKey(scope.id)) return;
            var state = Activity(scope.id);
            state.Latest = null;
            state.Resources = null;
            state.Enumeration = null;
            state.LastReconcileMs = null;
            state.Failure = null;
            Remember(state, "Monitoring started · reconciling changes missed while offline");
            var run = new MonitorRun();
            monitorRuns.Add(scope.id, run);
            run.Completion = RunMonitor(scope.id, run);
            if (!closed) { PresentMonitoring(); UpdateControls(); }
        }

        async Task RunMonitor(long scopeId, MonitorRun run)
        {
            var progress = new Progress<string>(message => AcceptMonitorProgress(scopeId, run, message));
            try
            {
                var response = await Run<MonitorTerminal>("watch", new { scope = scopeId }, run.Stop.Token, progress);
                if (response.scope != scopeId || !response.stopped)
                    throw new InvalidDataException("The watcher did not confirm its terminal state.");
            }
            catch (OperationCanceledException) when (run.Stop.IsCancellationRequested) { }
            catch (Exception error) when (IndexError(error))
            {
                if (!closed)
                {
                    var state = Activity(scopeId);
                    state.Failure = ReadableError(error);
                    Remember(state, "Watcher stopped with an error · cached data retained");
                }
            }
            finally
            {
                monitorRuns.Remove(scopeId);
                run.Stop.Dispose();
                if (!closed) { PresentMonitoring(); UpdateControls(); FinishMonitoringClose(); }
            }
        }

        void AcceptMonitorProgress(long scopeId, MonitorRun expected, string message)
        {
            if (closed || !monitorRuns.TryGetValue(scopeId, out var run) ||
                run != expected || run.Stop.IsCancellationRequested) return;
            MonitorProgress value;
            try { value = Json().Deserialize<MonitorProgress>(message); }
            catch (Exception error) when (IndexError(error)) { return; }
            if (value == null) return;
            var state = Activity(scopeId);
            if (value.phase == "worker_metrics")
            {
                if (value.worker_cpu_ms is < 0 || value.worker_ram_bytes is < 0 ||
                    value.worker_cpu_percent.HasValue && (value.worker_cpu_percent.Value < 0 ||
                    Double.IsNaN(value.worker_cpu_percent.Value) || Double.IsInfinity(value.worker_cpu_percent.Value))) return;
                state.Resources = value;
                if (selected?.id == scopeId && shown && (section == 2 || section == 3)) RenderScopeStats();
                return;
            }
            if (value.phase == "enumerating")
            {
                if (value.files < 0 || value.dirs < 0 || value.skipped < 0 || value.elapsed_ms < 0) return;
                state.Enumeration = value;
                if (selected?.id == scopeId && shown)
                {
                    PresentIndexProgress();
                    if (section is 2 or 3) RenderScopeStats();
                }
                return;
            }
            if (value.scope != scopeId || value.generation < 1 || value.files < 0 || value.dirs < 0 ||
                value.skipped < 0 || value.elapsed_ms < 0 || value.events < 0 || value.batches < 0 ||
                value.gaps < 0 || value.dirty_dirs < 0 || value.created is < 0 || value.removed is < 0 ||
                value.rename_pairs is < 0 || value.modified is < 0 || value.coverage is not ("complete" or "partial") ||
                value.phase is not
                ("indexing" or "reconciling" or "monitoring" or "stale" or "partial" or "unavailable")) return;
            var previous = state.Latest;
            if (previous != null && (value.generation < previous.generation || value.events < previous.events ||
                value.gaps < previous.gaps || value.batches < previous.batches)) return;
            state.Latest = value;
            if (value.phase is not ("indexing" or "reconciling")) state.Enumeration = null;
            if (value.phase is "monitoring" or "partial") state.LastReconcileMs = value.elapsed_ms;
            if (previous?.phase != value.phase || previous?.generation != value.generation)
                Remember(state, MonitorPhase(value.phase) + $" · generation {value.generation:N0}");
            var scope = FindScope(scopeId);
            bool published = scope != null && value.generation > scope.generation;
            if (published)
            {
                // Generation is assigned by the native commit. Progress or
                // requested changes alone cannot make cached rows current.
                scope.generation = value.generation;
                scope.files = value.files;
                scope.dirs = value.dirs;
                scope.skipped = value.skipped;
                scope.coverage = value.coverage;
                if (value.scanned_utc_ms is > 0) scope.scanned_utc_ms = value.scanned_utc_ms.Value;
                else if (value.phase is "monitoring" or "partial" && value.last_reconciled_ms.HasValue)
                    scope.scanned_utc_ms = value.last_reconciled_ms.Value;
            }
            if (selected?.id != scopeId) return;
            if (published)
            {
                PresentOperationContext();
                offset = 0;
                verified.Text = "";
                DeltaScopeChanged();
                if (shown && section == 0) QueueSearch(false, true);
                else if (shown) ShowSection(section);
            }
            PresentMonitoring();
        }

        async Task StopMonitorWorker(long id)
        {
            if (!monitorRuns.TryGetValue(id, out var run)) return;
            run.Stop.Cancel();
            await run.Completion;
        }

        async Task RefreshScope()
        {
            var current = selected;
            if (current == null || scan != null || removing || listing || closed) return;
            if (current.monitoring != "enabled")
            {
                await ScanFolder(current.root);
                return;
            }
            if (!monitorChanges.Add(current.id)) return;
            UpdateControls();
            try
            {
                status.Text = "Reopening the watcher to reconcile this scope…";
                await StopMonitorWorker(current.id);
                if (monitorStopRequested.Contains(current.id)) await PersistMonitoring(current.id, "disabled");
                else if (!closed && FindScope(current.id) is Scope scope) StartMonitoring(scope);
                if (!closed) status.Text = "";
            }
            catch (Exception error) when (IndexError(error))
            {
                if (!closed) status.Text = "Could not refresh the monitored scope. " + ReadableError(error);
            }
            finally
            {
                monitorChanges.Remove(current.id);
                monitorStopRequested.Remove(current.id);
                if (!closed) { PresentMonitoring(); UpdateControls(); FinishMonitoringClose(); }
            }
        }

        internal void StopAllFileWork()
        {
            StopIndex();
            removal?.Cancel();
            operations.Stop(FileWorkspaceOperations.Kind.Content);
            StopDelta();
            stopBeforeRestore = true;
            var validScopes = scopes.ItemsSource as Scope[] ?? Array.Empty<Scope>();
            foreach (var scope in validScopes)
            {
                if (monitorChanges.Contains(scope.id)) monitorStopRequested.Add(scope.id);
                else if (scope.monitoring == "enabled") _ = SetMonitoring(scope, "disabled");
            }
        }

        bool MonitoringBusy() => operations.WritingCheckpoint || monitorRuns.Count != 0 || monitorChanges.Count != 0 ||
            stopBeforeRestore && !monitorPreferencesLoaded && listing;

        internal bool WaitForMonitoringClose()
        {
            if (!MonitoringBusy()) return false;
            closingMonitoring = true;
            operations.WaitForClose();
            removal?.Cancel();
            status.Text = operations.WritingCheckpoint ? "Finishing the checkpoint update…" : "Waiting for file monitoring to stop…";
            CloseMonitorWorkers();
            UpdateControls();
            return true;
        }

        void FinishMonitoringClose()
        {
            if (closingMonitoring && !MonitoringBusy())
                studio.Dispatcher.BeginInvoke(new Action(studio.Close));
        }

        void CloseMonitorWorkers()
        {
            foreach (var run in monitorRuns.Values.ToArray()) run.Stop.Cancel();
        }

        void PresentMonitoring()
        {
            if (closed) return;
            if (selected == null)
            {
                scopeState.Text = "Choose a folder or fixed drive to build an index.";
                liveActivityText.Text = "";
            }
            else
            {
                scopeState.Text = $"{ScopeMonitorLabel(selected)} · {Coverage(selected)}";
                if (page != null && shown && section == 0)
                    PresentSearchStatus();
            }
            string saved = selected == null ? "" : $"Last index update {Date(selected.scanned_utc_ms)} · ";
            indexInfo.Text = listLoaded ? saved + "Index size at last check " + Size(indexBytes) : "";
            PresentIndexProgress();
            if (shown && section is 2 or 3) RenderScopeStats();
        }

        internal bool HasLogRankingGap(long id, long generation, string root, long scannedUtcMs, string coverage)
        {
            var scope = FindScope(id);
            if (scope == null || scope.generation < generation) return false;
            if (scope.generation > generation || scope.root != root ||
                scope.scanned_utc_ms != scannedUtcMs || scope.coverage != coverage) return true;
            if (scope.monitoring != "enabled" || scope.coverage != "complete") return false;
            return !monitorRuns.TryGetValue(id, out var run) || run.Stop.IsCancellationRequested ||
                !monitorActivity.TryGetValue(id, out var state) || state.Latest?.phase != "monitoring";
        }

        string ScopeMonitorLabel(Scope scope)
        {
            monitorActivity.TryGetValue(scope.id, out var state);
            bool running = monitorRuns.TryGetValue(scope.id, out var run) && !run.Stop.IsCancellationRequested;
            if (running) return state?.Latest?.phase == null ? "Starting monitor · cached snapshot" :
                MonitorPhase(state.Latest.phase);
            if (scope.monitoring == "paused") return "Paused · cached snapshot";
            if (scope.monitoring == "enabled") return "Stale · watcher inactive";
            return "Cached snapshot";
        }

        static string MonitorPhase(string phase) => phase switch
        {
            "indexing" => "Indexing · cached snapshot",
            "reconciling" => "Reconciling · cached snapshot",
            "monitoring" => "Monitoring · last reconciliation verified",
            "partial" => "Monitoring · partial coverage",
            "stale" => "Stale · notification gap",
            "unavailable" => "Unavailable · cached snapshot",
            _ => "Cached snapshot"
        };

        string RenderMonitorStats(Scope scope)
        {
            var display = ScopeMonitorLabel(scope);
            if (!monitorActivity.TryGetValue(scope.id, out var state))
            {
                liveActivityText.Text = "";
                return display;
            }
            var count = state.Latest;
            var metric = state.Resources;
            string result = display;
            if (count != null)
            {
                string pending = count.phase is "stale" or "unavailable" ? "pending directories unknown" :
                    $"{(count.phase == "reconciling" ? count.dirty_dirs : 0):N0} pending directories";
                result += $"\nSession · {count.events:N0} events · {pending} · " +
                    $"{count.batches:N0} completed reconciliations · {count.gaps:N0} gaps";
                if (count.created.HasValue || count.removed.HasValue || count.rename_pairs.HasValue || count.modified.HasValue)
                    result += $"\nHints · {Count(count.created)} created · {Count(count.removed)} removed · " +
                        $"{Count(count.rename_pairs)} rename pairs · {Count(count.modified)} modified";
                result += $"\nLast observed change · {Date(count.last_change_ms)} · last reconciliation · {Date(count.last_reconciled_ms)}";
                if (state.LastReconcileMs.HasValue)
                    result += $"\nLast reconciliation duration · {state.LastReconcileMs.Value:N0} ms";
                if (!String.IsNullOrWhiteSpace(count.detail) && count.detail.Length <= 200 && !count.detail.Any(Char.IsControl))
                    result += "\n" + count.detail;
            }
            if (state.Enumeration is MonitorProgress progress)
            {
                string rate = progress.elapsed_ms > 0
                    ? $" · {1000d * (progress.files + progress.dirs) / progress.elapsed_ms:N0} entries/s" : "";
                result += $"\nEnumerated · {progress.files:N0} files · {progress.dirs:N0} folders{rate}";
            }
            if (metric != null)
            {
                string cpu = metric.worker_cpu_percent.HasValue ? $"{metric.worker_cpu_percent:N2}% of one core" : "Unavailable";
                result += $"\nLast worker sample · CPU {cpu} · RAM {Size(metric.worker_ram_bytes)}";
            }
            if (!String.IsNullOrEmpty(state.Failure)) result += "\n" + state.Failure;
            liveActivityText.Text = state.Recent.Count == 0 ? result :
                result + "\n\nRecent monitoring activity\n" + String.Join("\n", state.Recent.Reverse());
            return result;

            string Count(long? value) => value.HasValue ? value.Value.ToString("N0", CultureInfo.CurrentCulture) : "Unavailable";
        }

        static void Remember(MonitorActivity state, string description)
        {
            if (state.Recent.Count == 8) state.Recent.Dequeue();
            state.Recent.Enqueue($"{DateTime.Now:t} · {description}");
        }

        sealed class MonitorRun
        {
            public readonly CancellationTokenSource Stop = new();
            public Task Completion { get; set; }
        }

        sealed class MonitorActivity
        {
            public readonly Queue<string> Recent = new();
            public MonitorProgress Latest { get; set; }
            public MonitorProgress Resources { get; set; }
            public MonitorProgress Enumeration { get; set; }
            public long? LastReconcileMs { get; set; }
            public string Failure { get; set; }
        }

        sealed class MonitorProgress
        {
            public string phase { get; set; }
            public long scope { get; set; }
            public long generation { get; set; }
            public long files { get; set; }
            public long dirs { get; set; }
            public long skipped { get; set; }
            public string coverage { get; set; }
            public string detail { get; set; }
            public long elapsed_ms { get; set; }
            public long events { get; set; }
            public long batches { get; set; }
            public long gaps { get; set; }
            public long dirty_dirs { get; set; }
            public long? scanned_utc_ms { get; set; }
            public long? last_change_ms { get; set; }
            public long? last_reconciled_ms { get; set; }
            public long? created { get; set; }
            public long? removed { get; set; }
            public long? rename_pairs { get; set; }
            public long? modified { get; set; }
            public long? worker_cpu_ms { get; set; }
            public double? worker_cpu_percent { get; set; }
            public long? worker_ram_bytes { get; set; }
        }

        sealed class MonitorPreference
        {
            public long scope { get; set; }
            public string monitoring { get; set; }
        }

        sealed class MonitorTerminal
        {
            public long scope { get; set; }
            public bool stopped { get; set; }
        }
    }
}
