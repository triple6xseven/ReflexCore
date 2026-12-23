using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Threading;
using FileOperation = ReflexCore.Studio.FileWorkspaceOperations.Kind;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class FileWorkspace
    {
        const int DeltaSection = (int)FileWorkspaceOperations.Surface.Delta;
        const int DeltaFileLimit = 20000;
        readonly TextBlock deltaScope = Detail("Choose an indexed scope to compare file metadata.");
        readonly TextBlock deltaBefore = Detail("");
        readonly TextBlock deltaStatus = Detail("");
        readonly TextBox deltaName = FileInput("Checkpoint name", 185, 60);
        readonly CheckBox deltaAuto = new() { Content = "Compare on refresh", Margin = new Thickness(0, 3, 10, 4) };
        readonly StackPanel deltaResults = new();
        readonly DispatcherTimer deltaDelay = new() { Interval = TimeSpan.FromMilliseconds(600) };
        readonly Dictionary<(long, string), DeltaBaseline> deltaKnown = new();
        readonly HashSet<(long, string)> deltaMuted = new();
        Button deltaSave, deltaForget, deltaCompare, deltaReload, deltaBatch;
        (long id, string root) deltaKey;
        FileObservation deltaObservation;
        DeltaState deltaState;

        FrameworkElement BuildDelta()
        {
            var body = new StackPanel { Margin = new Thickness(12) };
            body.Children.Add(SectionTitle("Reflex Delta", "\uE9D9"));
            Space(body, deltaScope, 6);
            Space(body, deltaBefore, 2);
            var actions = new WrapPanel();
            deltaCompare = FileButton(actions, "Compare changes", () => _ = RunDelta("compare"), true);
            deltaBatch = FileButton(actions, "Match Batch outputs", () => _ = RunDelta("compare_batch"));
            deltaBatch.ToolTip = "Save a checkpoint of your output folder, keep verified Batch results on Shelf, then refresh this scope. Match the last saved run without reopening files.";
            deltaAuto.SetResourceReference(Control.ForegroundProperty, "Text");
            AutomationProperties.SetName(deltaAuto, "Compare on refresh");
            deltaAuto.ToolTip = "Compare new indexed observations of this scope during this Studio session. No scans are started.";
            deltaAuto.Click += (_, _) =>
            {
                if (deltaAuto.IsChecked == true)
                {
                    deltaMuted.Remove(deltaKey);
                    if (AutoCompareDue()) ScheduleDelta();
                }
                else
                {
                    deltaMuted.Add(deltaKey);
                    deltaDelay.Stop();
                }
            };
            actions.Children.Add(deltaAuto);
            // A worker can reject a stale generation. Refresh the scope list
            // first, then let ShowSection read the checkpoint against that ID.
            deltaReload = FileButton(actions, "Reload checkpoint", () => _ = ReloadScopes(selected?.id));
            var save = new WrapPanel();
            save.Children.Add(FileField("Checkpoint name", deltaName));
            var buttons = new WrapPanel { VerticalAlignment = VerticalAlignment.Bottom };
            deltaSave = FileButton(buttons, "Save checkpoint", () => _ = RunDelta("save"));
            deltaForget = FileButton(buttons, "Forget checkpoint…", () => _ = RunDelta("forget"));
            save.Children.Add(buttons);
            Space(body, save, 8);
            body.Children.Add(actions);
            deltaName.TextChanged += (_, _) => UpdateDeltaControls();
            AutomationProperties.SetName(deltaBefore, "Saved checkpoint");
            AutomationProperties.SetName(deltaScope, "Latest indexed observation");
            AutomationProperties.SetName(deltaStatus, "Delta status");
            AutomationProperties.SetLiveSetting(deltaStatus, AutomationLiveSetting.Polite);
            Space(body, deltaStatus, 3);
            Space(body, deltaResults, 4);
            Space(body, Detail("One checkpoint per scope · up to 20,000 files and 4 MiB of metadata per observation. No file contents or backups.", 12), 8);
            deltaDelay.Tick += (_, _) =>
            {
                deltaDelay.Stop();
                if (closed || closingMonitoring || selected == null) return;
                if (operations.IsBusy(FileOperation.Delta)) { ScheduleDelta(); return; }
                if (AutoCompareDue()) _ = RunDelta("compare", true);
                else if (shown && section == DeltaSection && deltaState == null) _ = RunDelta("status");
            };
            return studio.LivingCard(new ScrollViewer { Content = body, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
        }

        bool AutoCompareDue() => selected != null && !deltaMuted.Contains(deltaKey) &&
            deltaKnown.TryGetValue(deltaKey, out var saved) && saved.generation < selected.generation &&
            saved.attempted != selected.generation && selected.files <= DeltaFileLimit;

        void ScheduleDelta()
        {
            deltaDelay.Stop();
            deltaDelay.Start();
        }

        void StopDelta()
        {
            deltaDelay.Stop();
            operations.Stop(FileOperation.Delta);
            if (!closed && selected != null)
            {
                if (deltaKnown.ContainsKey(deltaKey)) deltaMuted.Add(deltaKey);
                if (deltaState == null && !operations.IsBusy(FileOperation.Delta))
                    deltaStatus.Text = "Stopped. Reload the checkpoint to continue.";
                UpdateDeltaControls();
            }
        }

        // Trigger only on an existing scope publication. A watcher hint never
        // supplies a before/after pair or authorizes another filesystem scan.
        void DeltaScopeChanged()
        {
            var snapshot = ObservationOf(selected);
            var key = (snapshot.Scope, snapshot.Root);
            if (deltaObservation.Equals(snapshot)) return;
            if (deltaKey != key) deltaName.Clear();
            deltaKey = key;
            deltaObservation = snapshot;
            deltaDelay.Stop();
            studio.ClearDeltaReport();
            deltaState = null;
            deltaResults.Children.Clear();
            deltaBefore.Text = "";
            deltaScope.Text = selected == null ? "Choose an indexed scope to compare file metadata." :
                $"{selected.root}\nLatest index · {Observation(selected.generation, selected.scanned_utc_ms, DeltaCoverage(selected))}";
            deltaStatus.Text = selected == null ? "" : "Checking the saved checkpoint…";
            if (selected != null && (AutoCompareDue() || shown && section == DeltaSection)) ScheduleDelta();
            UpdateDeltaControls();
        }

        static string DeltaCoverage(Scope current) => current.skipped == 0 ? current.coverage : "partial";

        static string Observation(long generation, long timestamp, string coverage)
        {
            string time = timestamp is > 0 and <= 253402300799999L ?
                DateTimeOffset.FromUnixTimeMilliseconds(timestamp).LocalDateTime.ToString("G") : "Time unavailable";
            return $"{time} · generation {generation:N0} · {coverage} coverage";
        }

        void UpdateDeltaControls()
        {
            if (closed || deltaSave == null) return;
            bool available = selected != null && !closingMonitoring && !operations.IsBusy(FileOperation.Delta) && !listing &&
                !removing && scan == null && !monitorChanges.Contains(selected.id);
            bool saved = deltaState?.baseline != null;
            bool eligible = selected != null && selected.files <= DeltaFileLimit;
            string label = saved ? "Replace checkpoint…" : "Save checkpoint";
            deltaSave.Content = label;
            AutomationProperties.SetName(deltaSave, label);
            deltaName.IsEnabled = available && eligible && deltaState != null;
            deltaSave.IsEnabled = deltaName.IsEnabled && !String.IsNullOrWhiteSpace(deltaName.Text);
            deltaForget.IsEnabled = deltaAuto.IsEnabled = available && saved;
            deltaCompare.IsEnabled = available && eligible && saved && deltaState.baseline.generation < selected.generation;
            deltaBatch.IsEnabled = deltaCompare.IsEnabled;
            deltaAuto.IsChecked = !deltaMuted.Contains(deltaKey);
            deltaForget.Visibility = deltaAuto.Visibility = deltaCompare.Visibility = deltaBatch.Visibility = saved ? Visibility.Visible : Visibility.Collapsed;
            deltaReload.Visibility = deltaState == null && available && !deltaDelay.IsEnabled ? Visibility.Visible : Visibility.Collapsed;
        }

        async Task RunDelta(string action, bool automatic = false)
        {
            var current = selected;
            if (current == null || operations.IsBusy(FileOperation.Delta) || closed || closingMonitoring) return;
            var key = deltaKey;
            var snapshot = ObservationOf(current);
            long generation = snapshot.Generation, scanned = snapshot.ScannedUtcMs;
            string coverage = DeltaCoverage(current);
            var before = automatic ? deltaKnown[key] : deltaState?.baseline;
            if (before == null && action is ("compare" or "compare_batch" or "forget")) return;
            string title = deltaName.Text.Trim();
            bool StillSelected() => !closed && !closingMonitoring && snapshot.Equals(ObservationOf(selected));
            bool writing = action is "save" or "forget";
            if (writing && before != null)
            {
                string prompt = action == "save" ? $"Replace “{before.name}” with “{title}”?" : $"Forget “{before.name}”?";
                if (MessageBox.Show(studio, $"{prompt}\n{current.root}\nOnly the saved metadata checkpoint will be removed.",
                    "Reflex Delta", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes ||
                    !StillSelected() || deltaState?.baseline != before || operations.IsBusy(FileOperation.Delta)) return;
            }
            deltaDelay.Stop();
            using var lease = operations.Begin(FileOperation.Delta, snapshot, writing);
            if (lease == null) return;
            if (action is "compare" or "compare_batch") before.attempted = generation;
            if (writing)
            {
                studio.ClearDeltaReport();
                deltaKnown.Remove(key);
            }
            deltaStatus.Text = action switch
            {
                "save" => "Saving indexed file metadata…", "forget" => "Forgetting the saved checkpoint…",
                "compare_batch" => "Matching the last saved Batch run to this observation…",
                "compare" => "Comparing indexed observations…", _ => "Checking the saved checkpoint…"
            };
            UpdateControls();
            try
            {
                var request = new Dictionary<string, object> { ["scope"] = lease.Snapshot.Scope, ["generation"] = generation,
                    ["action"] = action, ["baseline"] = action == "status" ? null : before?.id };
                if (action == "save") request.Add("name", title);
                BatchShelf list = null;
                if (action == "compare_batch")
                {
                    if (automatic) throw new InvalidOperationException();
                    list = await Task.Run(BatchShelf.Load, lease.Token);
                    lease.Token.ThrowIfCancellationRequested();
                    if (!lease.CanPublish) return;
                    if (list == null)
                    {
                        if (deltaState?.report is DeltaReport previous)
                        {
                            previous.batch = null;
                            deltaResults.Children.Clear();
                            if (shown && section == DeltaSection) RenderDelta(previous);
                        }
                        deltaStatus.Text = "No saved Batch run. In Reflex Batch, turn on “Keep verified results on Shelf for 24 hours” before converting.";
                        return;
                    }
                    request.Add("batch", new { run = list.Run, references = list.References });
                    if (Encoding.UTF8.GetByteCount(Json().Serialize(request)) >= 65536)
                        throw new InvalidDataException("This saved list exceeds 64 KiB. Try a smaller Batch run.");
                }
                var state = await Run<DeltaState>("delta", request, lease.Token);
                if (list != null && !list.Matches(await Task.Run(BatchShelf.Load, lease.Token)))
                    throw new InvalidDataException("The saved Batch run changed. Match it again.");
                lease.Token.ThrowIfCancellationRequested();
                if (!lease.CanPublish) return;
                if (state.scope != lease.Snapshot.Scope || state.generation != generation || state.root != lease.Snapshot.Root ||
                    state.scanned_utc_ms != scanned || state.coverage != coverage ||
                    !ValidDelta(state, action, before, title, list))
                    throw new InvalidDataException("The response did not match the requested observation.");
                if (state.baseline == null) deltaKnown.Remove(key);
                else
                {
                    if (deltaKnown.TryGetValue(key, out var known) && known.id == state.baseline.id)
                        state.baseline.attempted = known.attempted;
                    deltaKnown[key] = state.baseline;
                }
                if (writing || deltaState?.baseline?.id != state.baseline?.id) studio.ClearDeltaReport();
                deltaState = state;
                if (writing)
                {
                    deltaName.Clear();
                    studio.logs.Record(action == "save" ? OperationalEvent.DeltaSaved : OperationalEvent.DeltaForgotten);
                }
                deltaResults.Children.Clear();
                deltaBefore.Text = state.baseline == null ? "No checkpoint for this scope." :
                    $"{state.baseline.name} · {Observation(state.baseline.generation, state.baseline.scanned_utc_ms, state.baseline.coverage)}";
                if (state.report is DeltaReport report)
                {
                    // Hidden pages only need the bounded receipt. Defer the
                    // grid and chart until this workspace is actually shown.
                    if (shown && section == DeltaSection) RenderDelta(report);
                    studio.logs.Record(OperationalEvent.DeltaCompared);
                    studio.ReportDelta(lease.Snapshot.Scope, generation, report.total, report.added, report.missing,
                        report.replaced, report.metadata, report.uncertain, report.net_bytes);
                }
                else if (current.files > DeltaFileLimit) deltaStatus.Text = "Choose a smaller scope with up to 20,000 files.";
                else if (state.baseline == null) deltaStatus.Text = action == "forget" ? "Checkpoint forgotten. Source files are unchanged." :
                    "Name and save this indexed observation before making changes.";
                else if (state.baseline.generation == generation)
                    deltaStatus.Text = "Checkpoint saved. Choose Refresh scope after changes to compare observations.";
                else
                {
                    deltaStatus.Text = "Choose Compare changes to review this indexed observation.";
                    if (AutoCompareDue()) ScheduleDelta();
                }
            }
            catch (Exception error) when (error is OperationCanceledException || IndexError(error))
            {
                if (!lease.IsCurrent) return;
                if (action != "status" && !lease.Token.IsCancellationRequested) studio.logs.Record(OperationalEvent.DeltaFailed);
                studio.ClearDeltaReport();
                deltaResults.Children.Clear();
                deltaState = null;
                deltaBefore.Text = "";
                deltaStatus.Text = (lease.Token.IsCancellationRequested ? "Stopped." : ReadableError(error)) +
                    " Reload the checkpoint to confirm its state.";
            }
            finally
            {
                lease.Complete();
                if (!closed) { UpdateControls(); FinishMonitoringClose(); }
            }
        }

        static bool ValidDelta(DeltaState state, string action, DeltaBaseline before, string title, BatchShelf list)
        {
            var saved = state.baseline;
            if (saved != null && (!Regex.IsMatch(saved.id ?? "", @"\A[a-f0-9]{56}\z") || saved.id.All(c => c == '0') ||
                String.IsNullOrWhiteSpace(saved.name) || saved.name.Length > 120 || saved.name.Any(Char.IsControl) ||
                saved.generation < 1 || saved.generation > state.generation ||
                saved.scanned_utc_ms < 1 || saved.coverage is not ("complete" or "partial"))) return false;
            if (action == "status") return state.report == null;
            if (action == "forget") return saved == null && state.report == null;
            if (action == "save") return saved != null && state.report == null && saved.name == title &&
                saved.id != before?.id && saved.generation == state.generation &&
                saved.scanned_utc_ms == state.scanned_utc_ms && saved.coverage == state.coverage;
            var report = state.report;
            if (report == null || saved == null || saved.id != before?.id || saved.name != before.name ||
                saved.generation != before.generation || saved.generation >= state.generation ||
                saved.scanned_utc_ms != before.scanned_utc_ms || saved.coverage != before.coverage) return false;
            var counts = new Dictionary<string, int>
            {
                ["added"] = report.added, ["missing"] = report.missing, ["replaced"] = report.replaced,
                ["metadata"] = report.metadata, ["uncertain"] = report.uncertain
            };
            bool partial = saved.coverage != "complete" || state.coverage != "complete";
            if ((action == "compare_batch") != (list != null) || !ValidBatchMatch(report, list, partial)) return false;
            if (counts.Values.Any(v => v < 0 || v > DeltaFileLimit * 2) ||
                report.unchanged is < 0 or > DeltaFileLimit || report.total != counts.Values.Sum() ||
                report.total + report.unchanged > DeltaFileLimit * 2 ||
                report.rows == null || report.rows.Length > Math.Min(report.total, 200) ||
                report.growth == null || report.growth.Length > 20 || report.net_bytes == long.MinValue ||
                (!report.net_bytes.HasValue && report.growth.Length != 0) ||
                (partial && (report.net_bytes.HasValue || report.added != 0 || report.missing != 0))) return false;
            var paths = new HashSet<string>(StringComparer.Ordinal);
            return report.rows.All(row => row?.kind != null && counts.ContainsKey(row.kind) && --counts[row.kind] >= 0 &&
                !String.IsNullOrEmpty(row.path) && paths.Add(row.path) && row.before is not < 0 && row.after is not < 0 &&
                (row.kind != "added" || row.before == null) && (row.kind != "missing" || row.after == null)) &&
                report.growth.All(row => !String.IsNullOrEmpty(row?.directory) && row.bytes > 0);
        }

        static bool ValidBatchMatch(DeltaReport report, BatchShelf list, bool partial)
        {
            var result = report.batch;
            if (list == null) return result == null;
            if (result?.matched == null || result.saved != list.References.Length ||
                result.matched.Length > Math.Min(result.saved, report.added) ||
                result.unmatched != result.saved - result.matched.Length ||
                result.unattributed != report.total - result.matched.Length ||
                (partial && result.matched.Length != 0)) return false;
            using var sha = SHA256.Create();
            string binding = HexBytes(sha.ComputeHash(Encoding.ASCII.GetBytes(list.Run + "\n" + String.Join("\n", list.References))));
            var names = new HashSet<string>(StringComparer.Ordinal);
            return result.binding == binding && result.matched.All(name => !String.IsNullOrEmpty(name) &&
                name.Length <= 255 && name.EndsWith(".png", StringComparison.Ordinal) && names.Add(name) &&
                name.IndexOfAny(Path.GetInvalidFileNameChars()) < 0 && !name.Any(Char.IsControl) &&
                (report.rows?.Any(row => row?.path == name && row.kind == "added") == true ||
                    report.rows != null && report.rows.Length < report.total && report.rows.All(row => row?.path != name)));
        }

        void RenderDelta(DeltaReport report)
        {
            deltaStatus.Text = $"{report.added:N0} added · {report.missing:N0} missing · {report.replaced:N0} replaced · " +
                $"{report.metadata:N0} metadata changed · {report.uncertain:N0} uncertain · {report.unchanged:N0} unchanged";
            string net = report.net_bytes.HasValue ? "Logical change   " + SignedSize(report.net_bytes.Value) :
                "Growth unknown · incomplete coverage, identity or size information.";
            var headline = Heading(net, 15);
            headline.TextWrapping = TextWrapping.Wrap;
            Space(deltaResults, headline, 4);
            if (report.batch is BatchMatch batch)
            {
                var match = Heading($"Batch · {batch.matched.Length} of {batch.saved} matched · {batch.unmatched} unmatched · {batch.unattributed:N0} other differences", 15);
                match.TextWrapping = TextWrapping.Wrap;
                AutomationProperties.SetName(match, "Batch output matches");
                Space(deltaResults, match, 6);
                Space(deltaResults, Detail($"Saved list {batch.binding.Substring(0, 12)} · Verified when converted. Only new files with matching indexed identity, size and timestamps qualify. Contents were not checked again. Other changes remain unattributed.", 12), 3);
                if (batch.matched.Length > 0)
                    Space(deltaResults, new Expander { Header = "Matched PNG files", Content = Detail(String.Join("\n", batch.matched)) }, 4);
            }
            Space(deltaResults, Detail("These observations cannot prove deletion, moves or content edits. Logical sizes may differ from space used on disk.", 12), 3);
            if (report.growth.Length > 0)
            {
                var folders = new StackPanel();
                folders.Children.Add(Detail("Shared file identities count once in the total and are excluded from this ranking.", 12));
                foreach (var row in report.growth)
                {
                    string location = row.directory == "." ? "Scope root" : row.directory;
                    Space(folders, Detail($"{SignedSize(row.bytes)}   {location}"), 4);
                    var bar = new ProgressBar { Height = 4, Value = 100d * row.bytes / report.growth[0].bytes };
                    bar.SetResourceReference(Control.ForegroundProperty, "Accent");
                    Space(folders, bar, 2);
                }
                Space(deltaResults, new Expander { Header = $"Folder growth · {report.growth.Length} shown · direct files only", Content = folders }, 6);
            }
            if (report.total == 0) { Space(deltaResults, Detail("No file differences observed."), 4); return; }

            var filters = new WrapPanel();
            var contains = FileInput("Filter changed paths", 190, 256);
            var kindFilter = new ComboBox { ItemsSource = new[] { "All changes", "Added", "Missing", "Replaced", "Metadata", "Uncertain" },
                SelectedIndex = 0, MinWidth = 125 };
            AutomationProperties.SetName(kindFilter, "Change type");
            filters.Children.Add(FileField("Change type", kindFilter));
            filters.Children.Add(FileField("Path contains", contains));
            Space(deltaResults, filters, 6);
            var count = Detail("", 12);
            deltaResults.Children.Add(count);
            var rows = new DataGrid { MaxHeight = 270 };
            var style = ConfigureFileGrid(rows, "Observed file changes");
            var pathStyle = new Style(typeof(TextBlock), style)
                { Setters = { new Setter(ToolTipProperty, new Binding("path")) } };
            Column("Change", "Label", "kind", 98);
            Column("Relative path", "path", "path", 120);
            Column("Before", "BeforeSize", "before", 89);
            Column("After", "AfterSize", "after", 89);
            Column("Difference", "Difference", "Bytes", 102);
            deltaResults.Children.Add(rows);
            var details = Detail("", 12);
            rows.SelectionChanged += (_, _) => details.Text = rows.SelectedItem is DeltaRow entry ?
                $"{entry.path}\nBefore {Exact(entry.before)} · after {Exact(entry.after)}" : "";
            Space(deltaResults, details, 4);
            contains.TextChanged += (_, _) => Apply();
            kindFilter.SelectionChanged += (_, _) => Apply();
            Apply();

            static string Exact(long? bytes) => bytes.HasValue ? $"{bytes.Value:N0} bytes" : "—";

            void Apply()
            {
                string filter = (kindFilter.SelectedItem as string)?.ToLowerInvariant();
                var visible = report.rows.Where(row => (kindFilter.SelectedIndex == 0 || row.kind == filter) &&
                    row.path.IndexOf(contains.Text, StringComparison.OrdinalIgnoreCase) >= 0).ToArray();
                rows.ItemsSource = visible;
                rows.Visibility = visible.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
                count.Text = $"{visible.Length:N0} matching rows · filters cover {report.rows.Length:N0} of {report.total:N0} differences";
            }

            void Column(string title, string property, string sorting, int width) =>
                rows.Columns.Add(new DataGridTextColumn
                {
                    Header = title, Binding = new Binding(property), SortMemberPath = sorting,
                    ElementStyle = property == "path" ? pathStyle : style,
                    MinWidth = width, Width = property == "path" ? new DataGridLength(1, DataGridLengthUnitType.Star) : DataGridLength.Auto
                });
        }

        static string SignedSize(long value) => (value < 0 ? "−" : value > 0 ? "+" : "") + Size(Math.Abs(value));

        sealed class DeltaState
        {
            public long scope { get; set; }
            public long generation { get; set; }
            public string root { get; set; }
            public long scanned_utc_ms { get; set; }
            public string coverage { get; set; }
            public DeltaBaseline baseline { get; set; }
            public DeltaReport report { get; set; }
        }

        sealed class DeltaBaseline
        {
            public string id { get; set; }
            public string name { get; set; }
            public long generation { get; set; }
            public long scanned_utc_ms { get; set; }
            public string coverage { get; set; }
            internal long attempted;
        }

        sealed class DeltaReport
        {
            public int total { get; set; } = -1;
            public int added { get; set; } = -1;
            public int missing { get; set; } = -1;
            public int replaced { get; set; } = -1;
            public int metadata { get; set; } = -1;
            public int uncertain { get; set; } = -1;
            public int unchanged { get; set; } = -1;
            public long? net_bytes { get; set; }
            public DeltaRow[] rows { get; set; }
            public DirectoryGrowth[] growth { get; set; }
            public BatchMatch batch { get; set; }
        }

        sealed class BatchMatch
        {
            public string binding { get; set; }
            public int saved { get; set; } = -1;
            public int unmatched { get; set; } = -1;
            public int unattributed { get; set; } = -1;
            public string[] matched { get; set; }
        }

        sealed class DirectoryGrowth
        {
            public string directory { get; set; }
            public long bytes { get; set; }
        }

        sealed class DeltaRow
        {
            public string kind { get; set; }
            public string path { get; set; }
            public long? before { get; set; }
            public long? after { get; set; }
            public string Label => kind == "metadata" ? "Metadata" : Char.ToUpperInvariant(kind[0]) + kind.Substring(1);
            public string BeforeSize => before.HasValue ? Size(before) : "—";
            public string AfterSize => after.HasValue ? Size(after) : "—";
            public long? Bytes => kind switch { "added" => after, "missing" => -before, "uncertain" => null, _ => after - before };
            public string Difference => Bytes is long value ? SignedSize(value) : "—";
        }
    }
}
