using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Threading;
using FileOperation = ReflexCore.Studio.FileWorkspaceOperations.Kind;
using FileSurface = ReflexCore.Studio.FileWorkspaceOperations.Surface;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const int FileIntelligencePage = 12;
    readonly ContentControl fileIntelligenceWorkspace = new() { Visibility = Visibility.Collapsed };
    FileWorkspace fileWorkspace;

    void ShowFileIntelligence(bool show)
    {
        if (actions?.FileIndex != null && fileWorkspace == null)
        {
            fileWorkspace = new FileWorkspace(this);
            fileIntelligenceWorkspace.Content = fileWorkspace.View;
            Loaded += (_, _) => fileWorkspace.InitializeMonitoring();
            Closed += (_, _) => fileWorkspace.Close();
        }
        fileIntelligenceWorkspace.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
        fileWorkspace?.SetVisible(show);
    }

    sealed partial class FileWorkspace
    {
        const int PageSize = 50;
        const int JsonLimit = 8 * 1024 * 1024;
        readonly StudioWindow studio;
        readonly DispatcherTimer debounce = new() { Interval = TimeSpan.FromMilliseconds(240) };
        readonly SemaphoreSlim querySlot = new(1, 1);
        readonly FileWorkspaceOperations operations = new();
        readonly ComboBox scopes = new() { MinWidth = 210, MaxWidth = 400 };
        readonly TextBlock scopeState = Detail("");
        readonly TextBlock status = Detail("");
        readonly TextBlock indexing = Detail("");
        readonly TextBlock indexInfo = Detail("");
        readonly TextBlock monitorProgress = Detail("");
        readonly ProgressBar indexProgress = new() { Height = 4, Visibility = Visibility.Collapsed };
        readonly TextBlock queryStatus = Detail("");
        readonly TextBlock storageStatus = Detail("");
        readonly TextBlock scanSummary = Detail("");
        readonly TextBlock statistics = Detail("");
        readonly TextBlock verified = Detail("");
        readonly TextBox name = FileInput("Search by name", 0, 256);
        readonly TextBox extension = FileInput("Extension", 94, 64);
        readonly TextBox path = FileInput("Location contains", 190, 512);
        readonly TextBox minSize = FileInput("Minimum size in bytes", 110, 19);
        readonly TextBox maxSize = FileInput("Maximum size in bytes", 110, 19);
        readonly TextBox createdFrom = FileInput("Created from date", 110, 10);
        readonly TextBox createdTo = FileInput("Created through date", 110, 10);
        readonly TextBox modifiedFrom = FileInput("Modified from date", 110, 10);
        readonly TextBox modifiedTo = FileInput("Modified through date", 110, 10);
        readonly CheckBox exact = new() { Content = "Exact name", VerticalAlignment = VerticalAlignment.Center };
        readonly ComboBox kind = new() { ItemsSource = new[] { "Files and folders", "Files", "Folders" }, SelectedIndex = 0, MinWidth = 135 };
        readonly DataGrid results = new();
        readonly StackPanel storageContent = new();
        readonly ContentControl sectionView = new();
        readonly Queue<double> querySamples = new();
        readonly Button[] sections = new Button[DeltaSection + 1];
        readonly FrameworkElement[] views = new FrameworkElement[DeltaSection + 1];
        Button add, refresh, stopIndex, remove, previous, next, inspect, copyPath, openDirectory, toShelf;
        CancellationTokenSource scan, removal;
        Task<bool> scopeListing;
        bool shown, closed, listing, listLoaded, changingScopes, removing, scanInProgress;
        int section, offset;
        bool descending;
        string sort = "name";
        Scope selected;
        SearchResult page;
        long queryId, searchQueuedAt;
        string countError;
        double? firstPageLayoutMs, exactCountReadyMs, engineFirstPageMs, engineCountMs;
        long indexBytes;
        double? scopeLoadMs;
        string lastOperation = "Idle";

        internal FileWorkspace(StudioWindow studio)
        {
            this.studio = studio;
            View = Build();
            debounce.Tick += (_, _) => { debounce.Stop(); _ = FindPage(); };
        }

        internal FrameworkElement View { get; }

        internal void SetVisible(bool value)
        {
            if (value == shown || closed) return;
            shown = value;
            PresentOperationContext();
            if (!shown)
            {
                debounce.Stop();
                ResetContent();
                return;
            }
            if (!listLoaded) _ = ReloadScopes();
            else ShowSection(section);
        }

        internal void InitializeMonitoring()
        {
            if (!listLoaded && !closed) _ = ReloadScopes();
        }

        internal void Close()
        {
            closed = true;
            CloseMonitorWorkers();
            debounce.Stop();
            scan?.Cancel();
            removal?.Cancel();
            operations.Close();
            StopDelta();
        }

        static FileObservation ObservationOf(Scope scope) => scope == null ? default :
            new FileObservation(scope.id, scope.generation, scope.scanned_utc_ms, scope.skipped, scope.root, scope.coverage);

        void PresentOperationContext() => operations.Present(ObservationOf(selected), (FileSurface)section, shown);

        static JavaScriptSerializer Json() => new() { MaxJsonLength = JsonLimit, RecursionLimit = 16 };

        async Task<T> Run<T>(string command, object request, CancellationToken token, IProgress<string> progress = null) where T : class
        {
            return await Task.Run(() =>
            {
                var codec = Json();
                string output = studio.actions.FileIndex(command, codec.Serialize(request), token, progress);
                token.ThrowIfCancellationRequested();
                return codec.Deserialize<T>(output) ?? throw new InvalidDataException("The file index returned an invalid response.");
            }, token);
        }

        static bool IndexError(Exception error) => error is IOException || error is InvalidDataException || error is UnauthorizedAccessException ||
            error is InvalidOperationException || error is ArgumentException ||
            error is AggregateException || error is System.ComponentModel.Win32Exception;

        static string ReadableError(Exception error)
        {
            string message = error is AggregateException aggregate ? aggregate.GetBaseException().Message : error.Message;
            if (String.IsNullOrWhiteSpace(message) || message.Length > 240 || message.Any(Char.IsControl))
                return "The file index worker returned an error.";
            return message.StartsWith("Error: ", StringComparison.Ordinal) ?
                message.Substring(7).Trim('"') : message;
        }

        Task<bool> ReloadScopes(long? preferred = null) =>
            scopeListing is { IsCompleted: false } ? scopeListing : scopeListing = LoadScopes(preferred);

        async Task<bool> LoadScopes(long? preferred)
        {
            if (listing || closed) return false;
            listing = true;
            UpdateControls();
            var clock = Stopwatch.StartNew();
            try
            {
                var response = await Run<ScopeList>("scopes", new { }, CancellationToken.None);
                if (closed) return false;
                if (response.scopes == null || response.scopes.Length > 1024 || response.index_bytes < 0 ||
                    response.cache != "snapshot" || response.scopes.Any(scope => scope == null || scope.id < 1 ||
                        scope.generation < 1 || String.IsNullOrWhiteSpace(scope.root) ||
                        scope.coverage is not ("complete" or "partial") ||
                        scope.monitoring is not ("enabled" or "paused" or "disabled")) ||
                    response.scopes.Select(scope => scope.id).Distinct().Count() != response.scopes.Length)
                    throw new InvalidDataException("The file index returned an invalid scope list.");
                var previous = (scopes.ItemsSource as Scope[] ?? Array.Empty<Scope>()).ToDictionary(scope => scope.id);
                foreach (var scope in response.scopes)
                {
                    if (!previous.TryGetValue(scope.id, out var old)) continue;
                    if (old.generation > scope.generation)
                    {
                        scope.generation = old.generation;
                        scope.files = old.files;
                        scope.dirs = old.dirs;
                        scope.skipped = old.skipped;
                        scope.coverage = old.coverage;
                        scope.scanned_utc_ms = old.scanned_utc_ms;
                        scope.elapsed_ms = old.elapsed_ms;
                    }
                    if (monitorChanges.Contains(scope.id)) scope.monitoring = old.monitoring;
                }
                long? id = preferred ?? selected?.id;
                indexBytes = response.index_bytes;
                scopeLoadMs = clock.Elapsed.TotalMilliseconds;
                changingScopes = true;
                try
                {
                    scopes.ItemsSource = response.scopes;
                    scopes.SelectedItem = response.scopes.FirstOrDefault(scope => scope.id == id) ??
                        response.scopes.FirstOrDefault();
                }
                finally { changingScopes = false; }
                listLoaded = true;
                RestoreMonitoring(response.scopes);
                ChooseScope();
                return true;
            }
            catch (Exception error) when (IndexError(error))
            {
                if (!closed) status.Text = "Could not read the file index. " + ReadableError(error);
                return false;
            }
            finally
            {
                listing = false;
                UpdateControls();
                FinishMonitoringClose();
            }
        }

        void ChooseScope()
        {
            if (changingScopes) return;
            selected = scopes.SelectedItem as Scope;
            PresentOperationContext();
            offset = 0;
            verified.Text = "";
            PresentMonitoring();
            DeltaScopeChanged();
            if (shown) ShowSection(section);
            UpdateControls();
        }

        static string Coverage(Scope scope) => scope.coverage == "complete" ? "scan complete" :
            $"partial coverage ({scope.skipped:N0} skipped)";

        void ShowSection(int index)
        {
            bool resetContent = section == ContentSection || index == ContentSection;
            section = index;
            PresentOperationContext();
            sectionView.Content = views[index];
            if (resetContent) ResetContent();
            for (int i = 0; i < sections.Length; i++)
            {
                sections[i].SetResourceReference(StyleProperty, i == index ? "LivingPrimary" : "LivingButton");
                AutomationProperties.SetHelpText(sections[i], i == index ? "Current section" : "");
            }
            if (index == 0) QueueSearch(false);
            else debounce.Stop();
            if (index == 1) _ = LoadStorage();
            if (index == 2 || index == 3) RenderScopeStats();
            if (index == DeltaSection && deltaState == null && !operations.IsBusy(FileOperation.Delta) && !deltaDelay.IsEnabled)
                _ = RunDelta("status");
            else if (index == DeltaSection && deltaState?.report is DeltaReport report && deltaResults.Children.Count == 0)
                RenderDelta(report);
        }

        async Task ScanFolder(string root)
        {
            if (scan != null || removing || listing || closed) return;
            bool firstScope = selected == null;
            using var cancel = new CancellationTokenSource();
            scan = cancel;
            scanInProgress = true;
            lastOperation = "Starting index scan";
            indexing.Text = "Opening the selected folder for a metadata scan…";
            status.Text = "";
            UpdateControls();
            var progress = new Progress<string>(message =>
            {
                if (closed || !scanInProgress || scan != cancel || cancel.IsCancellationRequested) return;
                ScanProgress latest;
                try { latest = Json().Deserialize<ScanProgress>(message); }
                catch (Exception error) when (IndexError(error)) { return; }
                if (latest?.phase != "enumerating" || latest.files < 0 || latest.dirs < 0 ||
                    latest.skipped < 0 || latest.elapsed_ms < 0) return;
                lastOperation = "Enumerating file metadata";
                indexing.Text = "Scanning · " + IndexProgressText(latest.files, latest.dirs, latest.skipped, latest.elapsed_ms);
                if (shown && section is 2 or 3) RenderScopeStats();
            });
            try
            {
                var scope = await Run<Scope>("scan", new { root }, cancel.Token, progress);
                if (scope.id < 1 || scope.generation < 1 || scope.coverage != "complete" && scope.coverage != "partial")
                    throw new InvalidDataException("The file index returned an invalid scan receipt.");
                if (!closed)
                {
                    scanInProgress = false;
                    PresentIndexProgress();
                    lastOperation = "Snapshot saved";
                    indexing.Text = $"Scan finished · {scope.files:N0} files · {scope.dirs:N0} folders · {Coverage(scope)}";
                    if (await ReloadScopes(scope.id) && firstScope && shown && section == 0 && selected?.id == scope.id)
                    {
                        name.Focus();
                    }
                }
            }
            catch (OperationCanceledException) when (cancel.IsCancellationRequested)
            {
                if (!closed)
                {
                    scanInProgress = false;
                    PresentIndexProgress();
                    lastOperation = "Scan stopped";
                    indexing.Text = "Indexing stopped. Checking the last saved snapshot.";
                    await ReloadScopes();
                }
            }
            catch (Exception error) when (IndexError(error))
            {
                if (!closed)
                {
                    lastOperation = "Scan failed";
                    indexing.Text = "Could not build the index. " + ReadableError(error);
                }
            }
            finally
            {
                scanInProgress = false;
                scan = null;
                if (!closed) { UpdateControls(); RenderScopeStats(); }
            }
        }

        void StopIndex()
        {
            if (scan == null) return;
            scan.Cancel();
            indexing.Text = "Stopping the index scan…";
            stopIndex.IsEnabled = false;
        }

        async Task RemoveScope()
        {
            if (selected == null || scan != null || removing || listing || closed ||
                monitorChanges.Contains(selected.id)) return;
            var target = selected;
            using var cancel = new CancellationTokenSource();
            removal = cancel;
            removing = true;
            monitorChanges.Add(target.id);
            status.Text = "Removing scope metadata…";
            UpdateControls();
            string failure = null;
            try
            {
                await StopMonitorWorker(target.id);
                if (closed) return;
                cancel.Token.ThrowIfCancellationRequested();
                var result = await Run<RemoveResult>("remove",
                    new { scope = target.id, cancel_on_disconnect = true }, cancel.Token);
                if (!result.removed) failure = "The file index did not confirm removal.";
            }
            catch (OperationCanceledException) when (cancel.IsCancellationRequested)
            {
                failure = "Removal stopped.";
            }
            catch (Exception error) when (IndexError(error))
            {
                failure = "Could not remove the scope. " + ReadableError(error);
            }
            finally
            {
                try
                {
                    if (scopeListing is { IsCompleted: false } pending) await pending;
                    if (!closed && await ReloadScopes(target.id))
                    {
                        if (FindScope(target.id) == null)
                        {
                            monitorActivity.Remove(target.id);
                            deltaKnown.Remove((target.id, target.root));
                            deltaMuted.Remove((target.id, target.root));
                            status.Text = "Scope metadata is no longer in the index.";
                        }
                        else status.Text = failure ?? "The scope is still listed in the index.";
                        PresentMonitoring();
                    }
                    else if (!closed) status.Text = "Removal outcome could not be verified. " + status.Text;
                }
                finally
                {
                    removal = null;
                    removing = false;
                    monitorChanges.Remove(target.id);
                    bool stopMonitoring = monitorStopRequested.Remove(target.id);
                    UpdateControls();
                    if (!closed && stopMonitoring && FindScope(target.id) is Scope remaining &&
                        remaining.monitoring == "enabled")
                    {
                        string removalStatus = status.Text;
                        await SetMonitoring(remaining, "disabled");
                        if (!closed && status.Text.Length == 0) status.Text = removalStatus;
                    }
                    else if (!closed) FinishMonitoringClose();
                }
            }
        }

        void QueueSearch(bool reset = true, bool keepRows = false)
        {
            if (reset) offset = 0;
            operations.Invalidate(FileOperation.Search);
            operations.Invalidate(FileOperation.Inspect);
            debounce.Stop();
            page = null;
            countError = null;
            firstPageLayoutMs = exactCountReadyMs = engineFirstPageMs = engineCountMs = null;
            if (!keepRows) results.ItemsSource = null;
            verified.Text = "";
            UpdateControls();
            if (!shown || section != 0 || closed) return;
            if (selected == null)
            {
                queryStatus.Text = "Choose a folder to search its files.";
                return;
            }
            queryStatus.Text = keepRows && results.ItemsSource != null ?
                "Previous results · loading the latest saved index…" : "Searching the saved index…";
            searchQueuedAt = Stopwatch.GetTimestamp();
            debounce.Start();
        }

        Dictionary<string, object> SearchRequest(FileObservation snapshot)
        {
            var request = new Dictionary<string, object>
            {
                ["scope"] = snapshot.Scope, ["generation"] = snapshot.Generation,
                ["name"] = name.Text.Trim(), ["exact"] = exact.IsChecked == true,
                ["sort"] = sort, ["descending"] = descending,
                ["offset"] = offset, ["limit"] = PageSize
            };
            string ext = extension.Text.Trim().TrimStart('.');
            if (ext.Length != 0) request["extension"] = ext;
            if (kind.SelectedIndex > 0) request["kind"] = kind.SelectedIndex == 1 ? "file" : "directory";
            if (path.Text.Trim().Length != 0) request["path"] = path.Text.Trim();
            Range("min_bytes", "max_bytes", Bytes(minSize.Text), Bytes(maxSize.Text));
            Range("created_after_ms", "created_before_ms", Day(createdFrom.Text, false), Day(createdTo.Text, true));
            Range("modified_after_ms", "modified_before_ms", Day(modifiedFrom.Text, false), Day(modifiedTo.Text, true));
            return request;

            void Range(string from, string to, long? low, long? high)
            {
                if (low.HasValue && high.HasValue && low.Value > high.Value)
                    throw new ArgumentException("A filter range cannot end before it starts.");
                if (low.HasValue) request[from] = low.Value;
                if (high.HasValue) request[to] = high.Value;
            }
        }

        static long? Bytes(string source)
        {
            if (String.IsNullOrWhiteSpace(source)) return null;
            if (!long.TryParse(source.Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out long value))
                throw new ArgumentException("Size filters use whole bytes. Example: 1048576");
            return value;
        }

        static long? Day(string source, bool end)
        {
            if (String.IsNullOrWhiteSpace(source)) return null;
            if (!DateTime.TryParseExact(source.Trim(), "yyyy-MM-dd", CultureInfo.InvariantCulture,
                DateTimeStyles.None, out DateTime day) || day.Year < 1601 || day.Year > 9998)
                throw new ArgumentException("Date filters use YYYY-MM-DD.");
            DateTime boundary = end ? day.AddDays(1).AddMilliseconds(-1) : day;
            return new DateTimeOffset(boundary).ToUnixTimeMilliseconds();
        }

        async Task FindPage()
        {
            if (!shown || section != 0 || selected == null || closed) return;
            var snapshot = ObservationOf(selected);
            int requestedOffset = offset;
            long id = ++queryId;
            long queuedAt = searchQueuedAt;
            using var lease = operations.Begin(FileOperation.Search, snapshot);
            if (lease == null) return;
            CancellationToken token = lease.Token;
            var progress = new Progress<string>(async message =>
            {
                if (!IsCurrent() || page != null) return;
                SearchResult preview;
                try { preview = await Task.Run(() => Json().Deserialize<SearchResult>(message), token); }
                catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
                catch (Exception error) when (IndexError(error)) { return; }
                if (!IsCurrent() || page != null || preview?.phase != "first_page" ||
                    preview.total.HasValue || !MatchesRequest(preview)) return;
                engineFirstPageMs = preview.elapsed_ms;
                PublishSearchRows(preview, queuedAt);
                PresentSearchStatus();
                UpdateControls();
            });
            try
            {
                var request = new { query_id = id, query = SearchRequest(lease.Snapshot) };
                await querySlot.WaitAsync(token);
                SearchResult found;
                try { found = await Run<SearchResult>("search-preview", request, token, progress); }
                finally { querySlot.Release(); }
                if (!IsCurrent()) return;
                if (!MatchesRequest(found) || found.phase != null || found.total is not >= 0 ||
                    found.rows.Length != Math.Min(PageSize, Math.Max(0, found.total.Value - requestedOffset)) ||
                    !ValidTime(found.page_elapsed_ms) || !ValidTime(found.count_elapsed_ms))
                    throw new InvalidDataException("The search response does not match the selected snapshot.");
                if (page != null)
                {
                    if (page.rows.Length != found.rows.Length ||
                        !page.rows.Zip(found.rows, SameSearchEntry).All(same => same))
                        throw new InvalidDataException("The exact count does not match the displayed search page.");
                    // Keep the published row objects and current selection when
                    // the terminal response independently echoes their values.
                    page.total = found.total;
                    page.elapsed_ms = found.elapsed_ms;
                }
                else PublishSearchRows(found, queuedAt);
                if (querySamples.Count == 128) querySamples.Dequeue();
                querySamples.Enqueue(found.elapsed_ms.Value);
                engineFirstPageMs = found.page_elapsed_ms;
                engineCountMs = found.count_elapsed_ms;
                exactCountReadyMs = SearchElapsed(queuedAt);
                PresentSearchStatus();
            }
            catch (OperationCanceledException) when (token.IsCancellationRequested) { }
            catch (Exception error) when (IndexError(error))
            {
                if (IsCurrent())
                {
                    if (page == null)
                    {
                        results.ItemsSource = null;
                        queryStatus.Text = ReadableError(error);
                    }
                    else
                    {
                        countError = ReadableError(error);
                        PresentSearchStatus();
                    }
                }
            }
            finally
            {
                if (lease.Complete() && !closed) UpdateControls();
            }

            bool IsCurrent() => lease.CanPublish && offset == requestedOffset;

            bool MatchesRequest(SearchResult found) => found.query_id == id && found.scope == lease.Snapshot.Scope &&
                found.generation == lease.Snapshot.Generation && found.offset == requestedOffset && found.limit == PageSize &&
                found.freshness == "cached" && ValidTime(found.elapsed_ms) && found.rows != null &&
                found.rows.Length <= PageSize && found.rows.All(row => row != null && row.id > 0 &&
                    !String.IsNullOrEmpty(row.path) && !String.IsNullOrEmpty(row.name) &&
                    row.kind is "file" or "directory") &&
                found.rows.Select(row => row.id).Distinct().Count() == found.rows.Length;
        }

        static bool ValidTime(double? value) => value.HasValue && value.Value >= 0 &&
            !Double.IsNaN(value.Value) && !Double.IsInfinity(value.Value);

        static double SearchElapsed(long queuedAt) => 1000d * (Stopwatch.GetTimestamp() - queuedAt) / Stopwatch.Frequency;

        static bool SameSearchEntry(Entry left, Entry right) =>
            left.id == right.id && left.name == right.name && left.directory == right.directory &&
            left.path == right.path && left.kind == right.kind && left.extension == right.extension &&
            left.size_bytes == right.size_bytes && left.allocation_bytes == right.allocation_bytes &&
            left.created_utc_ms == right.created_utc_ms && left.modified_utc_ms == right.modified_utc_ms &&
            left.attributes == right.attributes && left.volume_id == right.volume_id && left.file_id == right.file_id;

        void PublishSearchRows(SearchResult found, long queuedAt)
        {
            var snapshot = ObservationOf(selected);
            page = found;
            results.ItemsSource = found.rows;
            firstPageLayoutMs = null;
            if (found.rows.Length == 0) return;
            studio.Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() =>
            {
                // Loaded priority follows layout. This is a grid-ready sample,
                // which does not establish a desktop presentation timestamp.
                if (!closed && shown && section == 0 && ReferenceEquals(page, found) &&
                    snapshot.Equals(ObservationOf(selected)) &&
                    results.IsVisible && results.ItemContainerGenerator.ContainerFromIndex(0) is DataGridRow)
                    firstPageLayoutMs = SearchElapsed(queuedAt);
            }));
        }

        void PresentSearchStatus()
        {
            if (selected == null || page == null || page.scope != selected.id || page.generation != selected.generation) return;
            string rows = page.rows.Length == 0 ? "" : $"{page.offset + 1:N0}–{page.offset + page.rows.Length:N0}";
            string range;
            if (page.total.HasValue)
                range = page.total == 0 ? "No matches. Try a different name or clear a filter." :
                    page.total == 1 ? "1 match" :
                    rows.Length == 0 ? $"{page.total:N0} matches" : $"{rows} of {page.total:N0} matches";
            else
            {
                string countStatus = countError == null ? "Counting matches…" : "Exact count unavailable · " + countError;
                range = rows.Length == 0 ? countStatus : $"Rows {rows} · {countStatus}";
            }
            string freshness = monitorRuns.ContainsKey(selected.id) || selected.monitoring != "disabled"
                ? $" · {ScopeMonitorLabel(selected)}" : "";
            queryStatus.Text = $"{range} · saved index{freshness}";
        }

        async Task LoadStorage()
        {
            operations.Invalidate(FileOperation.Storage);
            storageContent.Children.Clear();
            if (!shown || closed || selected == null)
            {
                storageStatus.Text = "Choose an indexed scope to view its storage totals.";
                return;
            }
            var current = selected;
            using var lease = operations.Begin(FileOperation.Storage, ObservationOf(current));
            if (lease == null) return;
            storageStatus.Text = "Reading indexed storage totals…";
            try
            {
                var summary = await Run<StorageResult>("storage", new { scope = lease.Snapshot.Scope }, lease.Token);
                if (!lease.CanPublish) return;
                if (summary.scope != lease.Snapshot.Scope || summary.generation != lease.Snapshot.Generation)
                    throw new InvalidDataException("Storage results do not match the selected snapshot.");
                storageStatus.Text = $"Cached inventory · {Coverage(current)}";
                RenderStorage(summary);
            }
            catch (OperationCanceledException) when (lease.Token.IsCancellationRequested) { }
            catch (Exception error) when (IndexError(error))
            {
                if (lease.CanPublish) storageStatus.Text = ReadableError(error);
            }
        }

        static bool CanOffer(Entry row) => row.kind == "file" && row.path?.Length <= 1024 &&
            row.size_bytes is >= 0 and <= 67108864 && row.volume_id?.Length == 16 && row.file_id?.Length == 32 &&
            row.created_utc_ms.HasValue && row.modified_utc_ms.HasValue;

        async Task InspectResult(bool open, bool offer = false)
        {
            if (selected == null || page == null || results.SelectedItem is not Entry row || closed) return;
            var current = selected;
            var currentPage = page;
            using var lease = operations.Begin(FileOperation.Inspect, ObservationOf(current));
            if (lease == null || currentPage.scope != lease.Snapshot.Scope || currentPage.generation != lease.Snapshot.Generation) return;
            verified.Text = "Checking current filesystem metadata…";
            try
            {
                var details = await Run<Inspection>("inspect",
                    new { scope = lease.Snapshot.Scope, generation = lease.Snapshot.Generation, id = row.id }, lease.Token);
                if (!lease.CanPublish || page != currentPage || !ReferenceEquals(row, results.SelectedItem)) return;
                if (details.entry == null || details.freshness != "fresh" || details.entry.id != row.id ||
                    !String.Equals(details.entry.path, row.path, StringComparison.Ordinal))
                    throw new InvalidDataException("The current entry does not match the selected result.");
                Entry entry = details.entry;
                if (offer)
                {
                    if (!details.matches_snapshot || !SameSearchEntry(row, entry) || !CanOffer(entry))
                    {
                        verified.Text = "The selected file changed or is unavailable. Refresh this scope and select it again.";
                        return;
                    }
                    var choice = new IndexedOffer
                    {
                        scope = lease.Snapshot.Scope, generation = lease.Snapshot.Generation, id = entry.id, path = entry.path,
                        volume_id = entry.volume_id, file_id = entry.file_id, size_bytes = entry.size_bytes.Value,
                        created_utc_ms = entry.created_utc_ms.Value, modified_utc_ms = entry.modified_utc_ms.Value,
                        attributes = entry.attributes
                    };
                    studio.ShowShelfWidget();
                    verified.Text = studio.shelfWidget?.OfferIndexed(choice) == true
                        ? "Choose a Shelf collection. Confirm to read and hash the selected file."
                        : "Finish or dismiss the current Shelf request first.";
                    return;
                }
                verified.Text = $"{(details.matches_snapshot ? "Fresh readback matches the snapshot" : "Fresh metadata differs from the snapshot")} · " +
                    $"{entry.path}\nLogical size {Size(entry.size_bytes)} · allocated size {Size(entry.allocation_bytes)} · " +
                    $"Created {Date(entry.created_utc_ms)} · Modified {Date(entry.modified_utc_ms)} · attributes 0x{entry.attributes:X}";
                if (open)
                {
                    if (!details.matches_snapshot)
                    {
                        verified.Text += "\nRefresh the scope before opening the containing folder.";
                        return;
                    }
                    string parent = Path.GetDirectoryName(entry.path);
                    if (String.IsNullOrEmpty(parent) || !Directory.Exists(parent))
                        throw new IOException("The containing folder is unavailable.");
                    string windows = Environment.GetFolderPath(Environment.SpecialFolder.Windows);
                    string argument = parent == Path.GetPathRoot(parent) ? parent : "\"" + parent + "\"";
                    using var explorer = Process.Start(new ProcessStartInfo(Path.Combine(windows, "explorer.exe"), argument) { UseShellExecute = false });
                }
            }
            catch (OperationCanceledException) when (lease.Token.IsCancellationRequested) { }
            catch (Exception error) when (IndexError(error))
            {
                if (lease.CanPublish) verified.Text = "Could not verify the selected entry. " + ReadableError(error);
            }
        }

        void CopyIndexedPath()
        {
            if (results.SelectedItem is not Entry row || page == null || String.IsNullOrEmpty(row.path)) return;
            try { Clipboard.SetText(row.path); verified.Text = "Copied the indexed path."; }
            catch (System.Runtime.InteropServices.ExternalException) { verified.Text = "Clipboard unavailable."; }
        }

        void UpdateControls()
        {
            if (closed || add == null) return;
            bool available = !closingMonitoring && scan == null && !removing && !listing && !operations.WritingCheckpoint && monitorChanges.Count == 0;
            scopes.IsEnabled = !operations.WritingCheckpoint;
            add.IsEnabled = available;
            refresh.IsEnabled = remove.IsEnabled = available && selected != null;
            UpdateMonitoringControls();
            UpdateContentControls();
            UpdateDeltaControls();
            PresentIndexProgress();
            stopIndex.IsEnabled = scan != null && !scan.IsCancellationRequested;
            previous.IsEnabled = page != null && offset > 0;
            next.IsEnabled = page?.total is long total && (long)offset + PageSize < total && offset <= Int32.MaxValue - PageSize;
            inspect.IsEnabled = copyPath.IsEnabled = openDirectory.IsEnabled =
                page != null && results.SelectedItem is Entry;
            toShelf.IsEnabled = page != null && selected?.generation == page.generation &&
                results.SelectedItem is Entry row && CanOffer(row);
        }

        static string Date(long? value)
        {
            if (value == null) return "Unavailable";
            try { return DateTimeOffset.FromUnixTimeMilliseconds(value.Value).LocalDateTime.ToString("g", CultureInfo.CurrentCulture); }
            catch (ArgumentOutOfRangeException) { return "Unavailable"; }
        }

        static string Size(long? value)
        {
            if (value == null || value < 0) return "Unavailable";
            if (value < 1024) return $"{value:N0} B";
            if (value < 1048576) return $"{value / 1024d:N1} KiB";
            if (value < 1073741824) return $"{value / 1048576d:N1} MiB";
            if (value < 1099511627776) return $"{value / 1073741824d:N2} GiB";
            return $"{value / 1099511627776d:N2} TiB";
        }

        sealed class Scope
        {
            public override string ToString() => root ?? String.Empty;
            public string monitoring { get; set; } = "disabled";
            public long id { get; set; }
            public string root { get; set; }
            public long generation { get; set; }
            public long files { get; set; }
            public long dirs { get; set; }
            public long skipped { get; set; }
            public string coverage { get; set; }
            public long scanned_utc_ms { get; set; }
            public double elapsed_ms { get; set; }
            public long logical_bytes { get; set; }
        }

        sealed class ScopeList
        {
            public Scope[] scopes { get; set; }
            public long index_bytes { get; set; }
            public string cache { get; set; }
        }

        sealed class ScanProgress
        {
            public string phase { get; set; }
            public long files { get; set; }
            public long dirs { get; set; }
            public long skipped { get; set; }
            public long elapsed_ms { get; set; }
        }

        sealed class SearchResult
        {
            public string phase { get; set; }
            public long query_id { get; set; }
            public long scope { get; set; }
            public long generation { get; set; }
            public int offset { get; set; }
            public int limit { get; set; }
            public Entry[] rows { get; set; }
            public long? total { get; set; }
            public double? elapsed_ms { get; set; }
            public double? page_elapsed_ms { get; set; }
            public double? count_elapsed_ms { get; set; }
            public string freshness { get; set; }
        }

        sealed class Entry
        {
            public long id { get; set; }
            public string name { get; set; }
            public string directory { get; set; }
            public string path { get; set; }
            public string kind { get; set; }
            public string extension { get; set; }
            public long? size_bytes { get; set; }
            public long? allocation_bytes { get; set; }
            public long? created_utc_ms { get; set; }
            public long? modified_utc_ms { get; set; }
            public long attributes { get; set; }
            public string volume_id { get; set; }
            public string file_id { get; set; }
            public string DisplaySize => kind == "directory" ? "—" : Size(size_bytes);
            public string DisplayDate => Date(modified_utc_ms);
            public string DisplayKind => kind == "directory" ? "Folder" : String.IsNullOrEmpty(extension) ? "File" : "." + extension;
        }

        sealed class Inspection
        {
            public Entry entry { get; set; }
            public string freshness { get; set; }
            public bool matches_snapshot { get; set; }
        }

        sealed class RemoveResult
        {
            public bool removed { get; set; }
        }

        sealed class StorageResult
        {
            public long scope { get; set; }
            public long generation { get; set; }
            public long? volume_total_bytes { get; set; }
            public long? volume_free_bytes { get; set; }
            public long indexed_logical_bytes { get; set; }
            public long? indexed_allocated_bytes { get; set; }
            public long? previous_logical_bytes { get; set; }
            public long? growth_bytes { get; set; }
            public Entry[] largest_files { get; set; }
            public StorageDirectory[] largest_directories { get; set; }
            public StorageType[] types { get; set; }
            public Entry[] recently_modified { get; set; }
            public Entry[] recently_created { get; set; }
        }

        sealed class StorageDirectory
        {
            public string path { get; set; }
            public long logical_bytes { get; set; }
            public long files { get; set; }
        }

        sealed class StorageType
        {
            public string extension { get; set; }
            public long files { get; set; }
            public long? logical_bytes { get; set; }
        }
    }
}
