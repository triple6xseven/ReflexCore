using System;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class FileWorkspace
    {
        const int ContentSection = 4;
        readonly TextBox contentKeywords = FileInput("Content keywords", 0, 192);
        readonly TextBlock contentStatus = Detail("");
        readonly StackPanel contentMatches = new();
        Button contentRun, contentCancel;
        CancellationTokenSource contentSearch;
        long contentQueryId;

        FrameworkElement BuildContentSearch()
        {
            var stack = new StackPanel { Margin = new Thickness(10) };
            Space(stack, Detail("Search whole words in up to 16 indexed TXT and Markdown files. Each file must be 64 KiB or smaller."), 4);
            contentKeywords.MaxWidth = 460;
            contentKeywords.HorizontalAlignment = HorizontalAlignment.Stretch;
            Space(stack, contentKeywords, 4);
            var buttons = new WrapPanel();
            contentRun = FileButton(buttons, "Search content", () => _ = FindContent(), true);
            contentCancel = FileButton(buttons, "Cancel content search", () => contentSearch?.Cancel());
            contentKeywords.KeyDown += (_, args) =>
            {
                if (args.Key != Key.Enter || !contentRun.IsEnabled) return;
                args.Handled = true;
                _ = FindContent();
            };
            contentKeywords.TextChanged += (_, _) => ResetContent();
            stack.Children.Add(buttons);
            AutomationProperties.SetLiveSetting(contentStatus, AutomationLiveSetting.Polite);
            AutomationProperties.SetName(contentStatus, "Content search status");
            AutomationProperties.SetName(contentMatches, "Content search matches");
            Space(stack, contentStatus, 5);
            stack.Children.Add(contentMatches);
            var body = new ScrollViewer { Content = stack, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
            return studio.LivingCard(body);
        }

        void ResetContent()
        {
            contentSearch?.Cancel();
            contentMatches.Children.Clear();
            contentStatus.Text = "";
            UpdateContentControls();
        }

        void UpdateContentControls()
        {
            if (contentRun == null) return;
            contentRun.IsEnabled = shown && section == ContentSection && selected != null &&
                contentSearch == null && !String.IsNullOrWhiteSpace(contentKeywords.Text);
            contentCancel.IsEnabled = contentSearch != null && !contentSearch.IsCancellationRequested;
        }

        async Task FindContent()
        {
            if (!shown || section != ContentSection || selected == null || contentSearch != null || closed) return;
            var terms = contentKeywords.Text.Split((char[])null, StringSplitOptions.RemoveEmptyEntries);
            if (terms.Length == 0) return;
            var scope = selected;
            long generation = scope.generation;
            long scanned = scope.scanned_utc_ms;
            long id = ++contentQueryId;
            using var cancel = new CancellationTokenSource();
            contentSearch = cancel;
            contentMatches.Children.Clear();
            contentStatus.Text = "Checking text files in the selected folder…";
            UpdateContentControls();
            try
            {
                var result = await Run<ContentResult>("content", new
                {
                    query_id = id, scope = scope.id, generation, root = scope.root, scanned_utc_ms = scanned, terms
                }, cancel.Token);
                if (!Current() || cancel.IsCancellationRequested) return;
                if (result.query_id != id || result.scope != scope.id || result.generation != generation ||
                    result.root != scope.root || result.scanned_utc_ms != scanned ||
                    result.coverage is not ("complete" or "partial") || result.sampled is < 0 or > 16 ||
                    result.verified < 0 || result.verified > result.sampled ||
                    result.matches == null || result.matches.Length > result.verified ||
                    result.matches.Any(match => match?.entry == null || String.IsNullOrWhiteSpace(match.entry.path) ||
                        match.evidence?.terms == null || match.evidence.terms.Length != terms.Length ||
                        match.evidence.terms.Any(word => word == null || String.IsNullOrWhiteSpace(word.term) || word.count < 1)))
                    throw new InvalidDataException("The content search returned an invalid observation.");
                string count = result.matches.Length == 1 ? "1 match" : $"{result.matches.Length:N0} matches";
                contentStatus.Text = $"{count} · {result.verified:N0} of {result.sampled:N0} text files checked.";
                if (result.sampled > result.verified) contentStatus.Text +=
                    $" {result.sampled - result.verified:N0} skipped because the file was unsupported, unavailable or changed.";
                if (result.truncated) contentStatus.Text += " More text files are outside this search limit.";
                if (result.coverage == "partial") contentStatus.Text += " The folder index has partial coverage.";
                foreach (var hit in result.matches)
                {
                    var path = FileInput("Verified content result path", 0, 0);
                    path.Text = hit.entry.path;
                    path.IsReadOnly = true;
                    Space(contentMatches, path, 4);
                    Space(contentMatches, Detail(String.Join(" · ", hit.evidence.terms.Select(word =>
                        word.term + " ×" + word.count.ToString("N0", CultureInfo.CurrentCulture))), 12), 6);
                }
            }
            catch (OperationCanceledException) when (cancel.IsCancellationRequested)
            {
                if (Current() && contentStatus.Text.Length > 0) contentStatus.Text = "Content search cancelled.";
            }
            catch (Exception error) when (IndexError(error))
            {
                if (Current()) contentStatus.Text = "Could not search folder contents. " + ReadableError(error);
            }
            finally
            {
                contentSearch = null;
                UpdateContentControls();
            }

            bool Current() => ReferenceEquals(contentSearch, cancel) && !closed && shown &&
                section == ContentSection && ReferenceEquals(selected, scope) &&
                scope.generation == generation && scope.scanned_utc_ms == scanned;
        }

        sealed class ContentResult
        {
            public long query_id { get; set; }
            public long scope { get; set; }
            public long generation { get; set; }
            public long scanned_utc_ms { get; set; }
            public string root { get; set; }
            public string coverage { get; set; }
            public int sampled { get; set; }
            public int verified { get; set; }
            public bool truncated { get; set; }
            public ContentMatch[] matches { get; set; }
        }

        sealed class ContentMatch
        {
            public Entry entry { get; set; }
            public ContentEvidence evidence { get; set; }
        }

        sealed class ContentEvidence
        {
            public ContentTerm[] terms { get; set; }
        }

        sealed class ContentTerm
        {
            public string term { get; set; }
            public int count { get; set; }
        }
    }
}
