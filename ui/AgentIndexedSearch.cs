using System;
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

    static readonly (string Prefix, bool Exact)[] AgentFileCommands =
    {
        ("Find file ", true), ("Find the file ", true), ("Найди файл ", true),
        ("Find filenames containing ", false), ("Найди файлы по имени ", false)
    };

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
        CancellationTokenSource active = null;

        var cancel = LivingButton("Cancel search", () => active?.Cancel());
        cancel.Margin = new Thickness(8, 0, 0, 0);
        Button run = null;
        void Sync()
        {
            cancel.IsEnabled = active != null;
            scopeChoice.IsEnabled = active == null;
            run.IsEnabled = active == null && scopeChoice.SelectedItem is AgentScope;
        }
        async Task WithWorker(Func<CancellationToken, Task> work)
        {
            if (active != null) return;
            using var operation = new CancellationTokenSource();
            active = operation;
            Sync();
            try { await work(operation.Token); }
            catch (OperationCanceledException) when (operation.IsCancellationRequested)
            {
                status.Text = "Search cancelled.";
            }
            catch (Exception error) when (error is IOException or InvalidOperationException or ArgumentException or
                UnauthorizedAccessException or AggregateException or System.ComponentModel.Win32Exception)
            {
                status.Text = "Indexed search could not finish. Preview the request again or refresh the folder.";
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

        run = LivingButton("Search and verify", async () =>
        {
            if (!(scopeChoice.SelectedItem is AgentScope scope)) return;
            var request = new { scope = scope.id, scope.generation, scope.root, scope.scanned_utc_ms, name, exact };
            status.Text = "Searching the selected index and verifying its matches…";
            await WithWorker(async token =>
            {
                var result = await Read<AgentFileResult>("agent-search", request, token);
                token.ThrowIfCancellationRequested();
                if (result == null || result.scope != scope.id || result.generation != scope.generation ||
                    result.root != scope.root || result.scanned_utc_ms != scope.scanned_utc_ms ||
                    result.coverage != scope.coverage || result.total < 0 ||
                    result.verification_limit != 5 || result.unconfirmed < 0 || result.verified == null ||
                    result.verified.Any(item => item == null || item.id < 1 || String.IsNullOrEmpty(item.path)) ||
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
            });
        });
        scopeChoice.SelectionChanged += (_, _) => { status.Text = ""; Sync(); };
        stopAgentSearch = () => active?.Cancel();
        panel.IsVisibleChanged += (_, _) => { if (!panel.IsVisible) active?.Cancel(); };
        Closed += (_, _) => active?.Cancel();
        input.TextChanged += (_, _) =>
        {
            active?.Cancel();
            panel.Visibility = Visibility.Collapsed;
            scopeChoice.ItemsSource = null;
        };
        buttons.Children.Add(run);
        buttons.Children.Add(cancel);
        Space(panel, scopeChoice, 5);
        Space(panel, buttons, 4);
        Space(panel, status, 5);
        Space(content, panel, 4);
        Sync();
        return brief =>
        {
            var command = AgentFileCommands.FirstOrDefault(entry =>
                brief.StartsWith(entry.Prefix, StringComparison.OrdinalIgnoreCase));
            if (command.Prefix == null) return false;
            if (active != null) return true;
            name = brief.Substring(command.Prefix.Length).Trim();
            if (name.Length >= 2 && name[0] == '"' && name[name.Length - 1] == '"')
                name = name.Substring(1, name.Length - 2).Trim();
            exact = command.Exact;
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
        };
    }
}
