using System;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    Action stopAgentSearch;

    sealed class AgentScope
    {
        public long id { get; set; }
        public long generation { get; set; }
        public long scanned_utc_ms { get; set; }
        public string root { get; set; }
        public string coverage { get; set; }
    }

    sealed class AgentScopes
    {
        public AgentScope[] scopes { get; set; }
    }

    sealed class VerifiedAgentFile
    {
        public long id { get; set; }
        public string path { get; set; }
        public string file_id { get; set; }
        public string volume_id { get; set; }
        public long? size_bytes { get; set; }
        public long? modified_utc_ms { get; set; }
    }

    sealed class ExplorerResult
    {
        public long scope { get; set; }
        public long generation { get; set; }
        public long scanned_utc_ms { get; set; }
        public string root { get; set; }
        public long id { get; set; }
        public string path { get; set; }
        public string confirmation { get; set; }
    }

    sealed class AgentFileResult
    {
        public long scope { get; set; }
        public long generation { get; set; }
        public long scanned_utc_ms { get; set; }
        public string root { get; set; }
        public string coverage { get; set; }
        public long total { get; set; }
        public int verification_limit { get; set; }
        public int unconfirmed { get; set; }
        public VerifiedAgentFile[] verified { get; set; }
    }

    sealed class AgentLogResult
    {
        public long scope { get; set; }
        public long generation { get; set; }
        public long scanned_utc_ms { get; set; }
        public string root { get; set; }
        public string coverage { get; set; }
        public long day_start_utc_ms { get; set; }
        public long next_day_utc_ms { get; set; }
        public long? total { get; set; }
        public string state { get; set; }
        public VerifiedAgentFile file { get; set; }
    }

    const string FindLargestLog = "Find largest log today";
    static readonly string[] AgentLogCommands =
    {
        FindLargestLog, "Find the largest log today", "Find the largest log modified today",
        "Найди самый большой лог за сегодня", "Найди самый большой лог, изменённый сегодня"
    };

    static readonly (string Prefix, bool Exact)[] AgentFileCommands =
    {
        ("Find file ", true), ("Find the file ", true), ("Найди файл ", true),
        ("Find filenames containing ", false), ("Найди файлы по имени ", false)
    };

    static (long Start, long End) AgentLocalDay()
    {
        var local = TimeZoneInfo.Local;
        var today = DateTime.SpecifyKind(DateTime.Today, DateTimeKind.Unspecified);
        long Midnight(DateTime boundary)
        {
            if (local.IsInvalidTime(boundary))
                throw new InvalidOperationException("The selected local day has no valid midnight.");
            var offset = local.IsAmbiguousTime(boundary) ?
                local.GetAmbiguousTimeOffsets(boundary).Max() : local.GetUtcOffset(boundary);
            return new DateTimeOffset(boundary, offset).ToUnixTimeMilliseconds();
        }
        return (Midnight(today), Midnight(today.AddDays(1)));
    }

    static string AgentLocalTime(long value) =>
        DateTimeOffset.FromUnixTimeMilliseconds(value).LocalDateTime.ToString("g", CultureInfo.CurrentCulture);

    static bool IsVerifiedAgentFile(VerifiedAgentFile item) => item != null && item.id > 0 &&
        !String.IsNullOrEmpty(item.path) && !String.IsNullOrEmpty(item.file_id) && !String.IsNullOrEmpty(item.volume_id);

    Func<string, bool> AddAgentIndexedSearch(StackPanel content, TextBox input)
    {
        if (actions?.FileIndex == null) return null;
        var panel = new StackPanel { Visibility = Visibility.Collapsed };
        var scopeChoice = new ComboBox
        {
            DisplayMemberPath = "root",
            MinWidth = 210, MaxWidth = 540,
            HorizontalAlignment = HorizontalAlignment.Left
        };
        AutomationProperties.SetName(scopeChoice, "Indexed folder for Agent search");
        var status = Detail("");
        AutomationProperties.SetName(status, "Agent file search result");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        var buttons = new WrapPanel();
        string name = "";
        bool exact = false;
        bool largestLog = false;
        CancellationTokenSource active = null;
        VerifiedAgentFile pendingReveal = null;
        (long Start, long End)? revealDay = null;

        var cancel = LivingButton("Cancel current step", () => active?.Cancel());
        cancel.Margin = new Thickness(8, 0, 0, 0);
        Button run = null, reveal = null, latestLog = null;
        void Sync()
        {
            cancel.IsEnabled = active != null;
            scopeChoice.IsEnabled = active == null;
            run.IsEnabled = active == null && scopeChoice.SelectedItem is AgentScope;
            reveal.IsEnabled = active == null && pendingReveal != null;
            reveal.Visibility = pendingReveal == null ? Visibility.Collapsed : Visibility.Visible;
            if (latestLog != null) latestLog.IsEnabled = active == null;
        }
        async Task WithWorker(Func<CancellationToken, Task> work, bool exploring = false)
        {
            if (active != null) return;
            using var operation = new CancellationTokenSource();
            active = operation;
            Sync();
            try { await work(operation.Token); }
            catch (OperationCanceledException) when (operation.IsCancellationRequested)
            {
                status.Text = exploring ? "Explorer selection unconfirmed. Check Explorer." : "Search cancelled.";
            }
            catch (Exception error) when (error is IOException or InvalidDataException or InvalidOperationException or ArgumentException or
                UnauthorizedAccessException or AggregateException or System.ComponentModel.Win32Exception)
            {
                status.Text = exploring ? "Explorer selection unconfirmed. Check Explorer before trying again." :
                    "Indexed search could not finish. Preview the request again or refresh the folder.";
            }
            finally
            {
                active = null;
                Sync();
            }
        }
        Task<T> Read<T>(string command, object request, CancellationToken token) => Task.Run(() =>
        {
            var json = new JavaScriptSerializer { MaxJsonLength = 256 * 1024, RecursionLimit = 12 };
            string output = actions.FileIndex(command, json.Serialize(request), token, null);
            token.ThrowIfCancellationRequested();
            return json.Deserialize<T>(output);
        }, token);

        bool KnownLogRankingGap(AgentScope scope) =>
            fileWorkspace?.HasLogRankingGap(scope.id, scope.generation, scope.root, scope.scanned_utc_ms,
                scope.coverage) == true;

        async Task SearchLargestLog(AgentScope scope, CancellationToken token)
        {
            if (KnownLogRankingGap(scope))
            {
                status.Text = "Wait for the folder monitor to finish reconciling, or refresh the folder.";
                return;
            }
            var day = AgentLocalDay();
            var request = new { scope = scope.id, scope.generation, scope.root, scope.scanned_utc_ms,
                day_start_utc_ms = day.Start, next_day_utc_ms = day.End };
            var result = await Read<AgentLogResult>("agent-largest-log", request, token);
            token.ThrowIfCancellationRequested();
            if (KnownLogRankingGap(scope))
            {
                status.Text = "Wait for the folder monitor to finish reconciling, or refresh the folder.";
                return;
            }
            if (result == null || result.scope != scope.id || result.generation != scope.generation ||
                result.root != scope.root || result.scanned_utc_ms != scope.scanned_utc_ms ||
                result.coverage != scope.coverage || result.day_start_utc_ms != day.Start ||
                result.next_day_utc_ms != day.End || day != AgentLocalDay())
                throw new InvalidDataException("Agent log search returned a mismatched observation.");

            var file = result.file;
            switch (result.state)
            {
                case "verified" when scope.coverage == "complete" && result.total >= 1 && IsVerifiedAgentFile(file) &&
                    file.size_bytes >= 0 && file.modified_utc_ms >= day.Start && file.modified_utc_ms < day.End &&
                    scope.scanned_utc_ms >= day.Start && scope.scanned_utc_ms < day.End:
                    status.Text = $"Largest indexed log modified today{Environment.NewLine}{file.path}{Environment.NewLine}" +
                        $"{file.size_bytes.Value:N0} bytes · Modified {AgentLocalTime(file.modified_utc_ms.Value)}{Environment.NewLine}" +
                        $"{result.total:N0} matching log(s) · Snapshot {AgentLocalTime(scope.scanned_utc_ms)}";
                    pendingReveal = file;
                    revealDay = day;
                    break;
                case "none" when file == null && result.total == 0:
                    status.Text = "No .log files modified today in this snapshot.";
                    break;
                case "tie" when file == null && result.total >= 2:
                    status.Text = "More than one indexed log has the largest size. No single file can be selected.";
                    break;
                case "partial" when file == null && result.total == null && scope.coverage == "partial":
                    status.Text = "The selected folder has partial index coverage. Refresh it before ranking logs.";
                    break;
                case "stale" when file == null && result.total == null:
                    status.Text = "The selected snapshot is out of date for this check. Refresh the folder and preview again.";
                    break;
                case "unknown_dates" when file == null && result.total == null && scope.coverage == "complete":
                    status.Text = "At least one indexed log has no modification time. Today's matching count and largest log are unknown.";
                    break;
                case "unconfirmed" when file == null && result.total >= 1:
                    status.Text = "The largest indexed log could not be verified. Refresh the folder and try again.";
                    break;
                default:
                    throw new InvalidDataException("Agent log search returned an invalid result.");
            }
        }

        run = LivingButton("Search and verify", async () =>
        {
            if (!(scopeChoice.SelectedItem is AgentScope scope)) return;
            pendingReveal = null;
            revealDay = null;
            status.Text = "Searching the selected index and verifying its matches…";
            if (largestLog)
            {
                await WithWorker(token => SearchLargestLog(scope, token));
                return;
            }
            var request = new { scope = scope.id, scope.generation, scope.root, scope.scanned_utc_ms, name, exact };
            await WithWorker(async token =>
            {
                var result = await Read<AgentFileResult>("agent-search", request, token);
                token.ThrowIfCancellationRequested();
                if (result == null || result.scope != scope.id || result.generation != scope.generation ||
                    result.root != scope.root || result.scanned_utc_ms != scope.scanned_utc_ms ||
                    result.coverage != scope.coverage || result.total < 0 ||
                    result.verification_limit != 5 || result.unconfirmed < 0 || result.verified == null ||
                    result.verified.Any(item => !IsVerifiedAgentFile(item)) ||
                    result.verified.Select(item => item.id).Distinct().Count() != result.verified.Length ||
                    result.verified.Length + (long)result.unconfirmed !=
                        (result.total <= result.verification_limit ? result.total : 0))
                    throw new InvalidDataException("Agent search returned a mismatched observation.");
                if (result.total > result.verification_limit)
                    status.Text = $"{result.total} indexed matches. Use a more specific name to verify the results.";
                else if (result.total == 0)
                    status.Text = "No matching files in the selected snapshot.";
                else
                {
                    status.Text = result.verified.Length == 0 ? "No matches could be verified." :
                        $"{result.verified.Length} verified file(s):" + Environment.NewLine +
                        String.Join(Environment.NewLine, result.verified.Select(item => item.path));
                    if (result.unconfirmed > 0) status.Text += $"{Environment.NewLine}{result.unconfirmed} indexed match(es) could not be verified.";
                }
                if (scope.coverage == "partial") status.Text += $"{Environment.NewLine}This folder has partial index coverage.";
                if (result.total == 1 && result.verified.Length == 1) pendingReveal = result.verified[0];
            });
        });
        reveal = LivingButton("Show in Explorer", async () =>
        {
            if (active != null || pendingReveal == null || scopeChoice.SelectedItem is not AgentScope scope) return;
            var file = pendingReveal;
            var day = revealDay;
            pendingReveal = null;
            revealDay = null;
            status.Text = "Rechecking the file and waiting for Explorer…";
            var request = new { scope = scope.id, scope.generation, scope.root, scope.scanned_utc_ms,
                file.id, file.path, file.file_id, file.volume_id };
            await WithWorker(async token =>
            {
                if (day.HasValue && day.Value != AgentLocalDay())
                {
                    status.Text = "The local day changed. Search again before showing this file in Explorer.";
                    return;
                }
                if (day.HasValue && KnownLogRankingGap(scope))
                {
                    status.Text = "The folder monitor has a pending update. Search again before showing this file in Explorer.";
                    return;
                }
                var result = await Read<ExplorerResult>("agent-reveal", request, token);
                token.ThrowIfCancellationRequested();
                if (result == null || result.scope != scope.id || result.generation != scope.generation ||
                    result.root != scope.root || result.scanned_utc_ms != scope.scanned_utc_ms ||
                    result.id != file.id || result.path != file.path ||
                    (day.HasValue && (day.Value != AgentLocalDay() || KnownLogRankingGap(scope))))
                    throw new InvalidDataException("Explorer returned a mismatched observation.");
                status.Text = result.confirmation switch
                {
                    "selected" => $"Selected in Explorer.{Environment.NewLine}{file.path}",
                    "already_selected" => $"Already selected in Explorer.{Environment.NewLine}{file.path}",
                    "unconfirmed" => "Explorer selection unconfirmed. Check Explorer before trying again.",
                    _ => throw new InvalidDataException("Explorer returned an unknown result.")
                };
            }, exploring: true);
        });
        scopeChoice.SelectionChanged += (_, _) => { pendingReveal = null; status.Text = ""; Sync(); };
        stopAgentSearch = () =>
        {
            active?.Cancel();
            pendingReveal = null;
            Sync();
        };
        panel.IsVisibleChanged += (_, _) => { if (!panel.IsVisible) stopAgentSearch(); };
        Closed += (_, _) => active?.Cancel();
        input.TextChanged += (_, _) =>
        {
            active?.Cancel();
            pendingReveal = null;
            panel.Visibility = Visibility.Collapsed;
            scopeChoice.ItemsSource = null;
        };
        buttons.Children.Add(run);
        buttons.Children.Add(cancel);
        buttons.Children.Add(reveal);
        Space(panel, scopeChoice, 5);
        Space(panel, buttons, 4);
        Space(panel, status, 5);
        Sync();
        bool PreviewFileRequest(string brief)
        {
            bool logRequest = AgentLogCommands.Contains(brief.TrimEnd('.', '!', '?'), StringComparer.OrdinalIgnoreCase);
            var command = AgentFileCommands.FirstOrDefault(entry =>
                brief.StartsWith(entry.Prefix, StringComparison.OrdinalIgnoreCase));
            if (!logRequest && command.Prefix == null) return false;
            if (active != null) return true;
            largestLog = logRequest;
            name = logRequest ? "" : brief.Substring(command.Prefix.Length).Trim();
            if (name.Length >= 2 && name[0] == '"' && name[name.Length - 1] == '"')
                name = name.Substring(1, name.Length - 2).Trim();
            exact = command.Exact;
            pendingReveal = null;
            panel.Visibility = Visibility.Visible;
            scopeChoice.ItemsSource = null;
            status.Text = "Reading available indexed folders…";
            _ = WithWorker(async token =>
            {
                var available = await Read<AgentScopes>("agent-scopes", new { }, token);
                token.ThrowIfCancellationRequested();
                if (available?.scopes == null || available.scopes.Any(scope => scope == null || scope.id < 1 ||
                    scope.generation < 1 || String.IsNullOrEmpty(scope.root) || scope.coverage is not ("complete" or "partial")))
                    throw new InvalidDataException("Could not read the indexed folders.");
                scopeChoice.ItemsSource = available.scopes;
                scopeChoice.SelectedIndex = -1;
                status.Text = available.scopes.Length == 0 ? "Index a folder in File Intelligence first." :
                    "Choose the indexed folder to search.";
            });
            return true;
        }
        latestLog = LivingButton(FindLargestLog, () =>
        {
            if (active != null) return;
            input.Text = FindLargestLog;
            PreviewFileRequest(FindLargestLog);
        });
        latestLog.HorizontalAlignment = HorizontalAlignment.Left;
        Space(content, latestLog, 4);
        Space(content, panel, 4);
        return PreviewFileRequest;
    }
}
