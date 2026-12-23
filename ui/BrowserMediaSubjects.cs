using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using static ReflexCore.Studio.MediaWorkerTransport;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const string SubjectModel = "clip-b32-6b7c523-multilingual-58edf8c-center-rgb-v1-f32";
    Action stopSubjectSearch;

    sealed class RankedImage
    {
        public MediaQueueJob Job;
        public int Score;
        public int? Against;
        public bool Keep;
    }

    sealed class SubjectReport
    {
        public List<RankedImage> Rows = new();
        public int Missing, Reused, Encoded, Milliseconds;
        public bool Remembered;
    }

    static SubjectReport ReadSubjects(string wire, MediaQueueJob[] jobs, int minimum, bool negative, bool remember)
    {
        var reader = new JavaScriptSerializer { MaxJsonLength = 128 * 1024, RecursionLimit = 6 };
        if (reader.DeserializeObject(wire) is not Dictionary<string, object> data ||
            !data.TryGetValue("status", out var state)) throw new InvalidDataException();
        if (Equals(state, "failed")) DecodeMediaState(wire);
        if (!Equals(state, "ok") || data.Count != 9 || !data.TryGetValue("version", out var model) || !Equals(model, SubjectModel) ||
            !data.TryGetValue("rows", out var r) || r is not object[] rows ||
            !data.TryGetValue("unavailable", out var u) || u is not object[] missing ||
            rows.Length + missing.Length != jobs.Length ||
            !data.TryGetValue("encoded", out var e) || e is not int encoded || encoded < 0 ||
            !data.TryGetValue("reused", out var h) || h is not int reused || reused < 0 || (long)reused + encoded != rows.Length ||
            !data.TryGetValue("remembered", out var saved) || saved is not bool stored || (stored && !remember) ||
            !data.TryGetValue("elapsed_ms", out var t) || t is not int elapsed || elapsed < 0 ||
            !data.TryGetValue("text_ms", out var q) || q is not int query || query < 0 || query > elapsed)
            throw new InvalidDataException();
        var report = new SubjectReport { Encoded = encoded, Reused = reused, Remembered = stored,
            Milliseconds = elapsed, Missing = missing.Length };
        var selected = jobs.ToDictionary(j => j.Id);
        foreach (var value in missing)
            if (value is not string key || !selected.Remove(key)) throw new InvalidDataException();
        int last = 1000000;
        foreach (var value in rows)
        {
            if (value is not Dictionary<string, object> row || row.Count != 4 ||
                !row.TryGetValue("id", out var identity) || identity is not string id ||
                !selected.TryGetValue(id, out var job) || !selected.Remove(id) ||
                !row.TryGetValue("score", out var similarity) || similarity is not int score ||
                score < -1000000 || score > last || !row.TryGetValue("against", out var against) ||
                (negative ? against is not int n || n is < -1000000 or > 1000000 : against != null) ||
                !row.TryGetValue("keep", out var result) || result is not bool keep ||
                keep != (score >= minimum * 1000 && (!negative || score > (int)against))) throw new InvalidDataException();
            report.Rows.Add(new RankedImage { Job = job, Score = score, Against = (int?)against, Keep = keep });
            last = score;
        }
        return report;
    }

    (Expander Section, Action Refresh) CreateSubjectSearch(Func<MediaQueueJob[]> candidates)
    {
        var body = new StackPanel();
        var area = new Expander { Header = "Match by subject", Content = body };
        var intro = Detail("Search the 16 newest verified images in this view on your PC. " +
            "Use the queue filters above to narrow the selection. Similarity can be wrong. No images are changed or sent.");
        Space(body, intro, 4);
        var fields = new WrapPanel();
        void Field(string name, FrameworkElement value)
        {
            AutomationProperties.SetName(value, name);
            var col = new StackPanel { Margin = new Thickness(0, 0, 8, 4) };
            col.Children.Add(Detail(name, 12));
            Space(col, value, 2);
            fields.Children.Add(col);
        }
        TextBox Input(string name)
        {
            var box = new TextBox { Width = 214, MaxLength = 96 };
            box.SetResourceReference(StyleProperty, "LivingInput");
            Field(name, box);
            return box;
        }
        var subject = Input("Find images of");
        var exclude = Input("Exclude (optional)");
        var minimum = new ComboBox { ItemsSource = new[] { "Broad · 0.24", "Balanced · 0.27", "Strict · 0.30" },
            SelectedIndex = 1, MinWidth = 142 };
        minimum.ToolTip = "Minimum cosine similarity. If you enter an exclusion, the image must also score higher for your subject.";
        Field("Minimum similarity", minimum);
        Space(body, fields, 4);
        var remember = new CheckBox { Content = "Remember image vectors on this PC", IsChecked = false,
            ToolTip = "Reuse up to 50 encrypted image vectors across searches. No query text or pictures are saved in the cache." };
        remember.SetResourceReference(Control.ForegroundProperty, "Text");
        AutomationProperties.SetName(remember, "Remember image vectors");
        var storage = new WrapPanel();
        remember.Margin = new Thickness(0, 0, 12, 0);
        remember.VerticalAlignment = VerticalAlignment.Center;
        storage.Children.Add(remember);
        Space(body, storage, 3);
        var status = Detail("Try a short description, like a sailboat or a tropical beach.");
        AutomationProperties.SetName(status, "Subject match status");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        var output = new StackPanel();
        var scroll = new ScrollViewer { MaxHeight = 236, Visibility = Visibility.Collapsed };
        ConfigureScroll(scroll, output);
        var buttons = new WrapPanel();
        CancellationTokenSource active = null;
        MediaQueueJob[] selection = null;
        SubjectReport belowMinimum = null;
        bool invalidated = false, clearing = false;
        Button run = null;
        Button forget = null;
        Button closest = null;
        Button stop = null;
        Button release = null;
        SubjectSession matcher = null;
        matcher = new SubjectSession(Sync);
        release = LivingButton("Unload model", async () => await Unload(true));
        release.ToolTip = "Release the model now. It closes automatically after 20 seconds of inactivity or when you leave this panel.";
        stop = LivingButton("Cancel matching", RequestStop);
        stop.Visibility = Visibility.Collapsed;
        void RequestStop()
        {
            if (active == null || active.IsCancellationRequested) return;
            status.Text = "Stopping image matching…";
            stop.IsEnabled = false;
            active.Cancel();
        }
        void Sync()
        {
            run.IsEnabled = !clearing && active == null && minimum.SelectedIndex >= 0 && !String.IsNullOrWhiteSpace(subject.Text);
            stop.Visibility = active == null ? Visibility.Collapsed : Visibility.Visible;
            stop.IsEnabled = active != null && !active.IsCancellationRequested;
            closest.Visibility = belowMinimum != null && active == null && !clearing ? Visibility.Visible : Visibility.Collapsed;
            release.Visibility = active == null && !clearing && matcher.Loaded ? Visibility.Visible : Visibility.Collapsed;
            fields.IsEnabled = remember.IsEnabled = forget.IsEnabled = !clearing && active == null;
        }
        async Task Unload(bool manual = false)
        {
            if (active != null || clearing) return;
            clearing = true;
            Sync();
            try
            {
                await matcher.Unload();
                if (manual) status.Text = "Model unloaded. Choose Match images to load it again.";
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                status.Text = "Could not confirm the image worker stopped. Check Logs before trying again.";
                logs.Record(OperationalEvent.MediaExitUnknown);
            }
            finally { clearing = false; Sync(); }
        }
        void Clear()
        {
            selection = null;
            belowMinimum = null;
            closest.Visibility = Visibility.Collapsed;
            output.Children.Clear();
            scroll.Visibility = Visibility.Collapsed;
        }
        bool SameSelection()
        {
            var fresh = candidates();
            return selection != null && fresh.Length == selection.Length &&
                selection.Take(16).Zip(fresh, (a, b) => a.Id == b.Id && a.Name == b.Name &&
                    a.Bytes == b.Bytes && a.Width == b.Width && a.Height == b.Height).All(same => same);
        }
        void Refresh()
        {
            if (selection == null || SameSelection()) return;
            invalidated = true;
            RequestStop();
            Clear();
            status.Text = "The selection changed. Match again to check the latest images.";
        }
        void Changed()
        {
            RequestStop();
            Clear();
            status.Text = "Choose Match images to compare the current selection.";
            Sync();
        }
        async Task Forget()
        {
            if (clearing || active != null) return;
            clearing = true;
            Sync();
            Clear();
            status.Text = "Checking the local image cache…";
            try
            {
                await matcher.Unload();
                string reply = await MediaReply(projectRoot, "media-forget-vectors", null, 4096, 10000, default);
                var reader = new JavaScriptSerializer { MaxJsonLength = 4096, RecursionLimit = 6 };
                if (reader.DeserializeObject(reply) is not Dictionary<string, object> data ||
                    !data.TryGetValue("status", out var state)) throw new InvalidDataException();
                if (Equals(state, "failed")) DecodeMediaState(reply);
                if (data.Count != 2 || !Equals(state, "cleared") ||
                    !data.TryGetValue("version", out var version) || !Equals(version, SubjectModel))
                    throw new InvalidDataException();
                remember.IsChecked = false;
                status.Text = "No saved vectors remain. Images and downloads are unchanged.";
                logs.Record(OperationalEvent.MediaVectorsCleared);
            }
            catch (Exception error) when (BrowserCheckError(error) || error is FormatException)
            {
                status.Text = error is MediaCommandException ? error.Message : "Could not confirm the cache was cleared.";
                logs.Record(OperationalEvent.MediaFailed);
            }
            finally { clearing = false; Sync(); }
        }
        async Task Run(bool review = false)
        {
            if (active != null || !run.IsEnabled) return;
            // A review is an explicit readback of this exact result. It can
            // never turn into a new model request after an edit or refresh.
            if (review && (belowMinimum == null || !SameSelection())) { Refresh(); return; }
            var result = review ? belowMinimum : null;
            Clear();
            var source = candidates();
            var jobs = source.Take(16).ToArray();
            if (jobs.Length == 0)
            {
                status.Text = "No verified saves in this view. Refresh the queue or clear the filename and state filters.";
                return;
            }
            int limit = new[] { 240, 270, 300 }[minimum.SelectedIndex];
            bool retain = remember.IsChecked == true;
            using var cancel = new CancellationTokenSource();
            active = cancel;
            stopSubjectSearch = RequestStop;
            selection = source;
            invalidated = false;
            var token = cancel.Token;
            Sync();
            var watch = Stopwatch.StartNew();
            bool accepted = false;
            try
            {
                if (!review)
                {
                    string positive = subject.Text.Trim().Normalize(), negative = exclude.Text.Trim().Normalize();
                    var request = new { ids = jobs.Select(j => j.Id).ToArray(), include = positive,
                        exclude = negative.Length > 0 ? negative : null, minimum = limit, remember = retain };
                    byte[] line = Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(request) + "\n");
                    status.Text = $"Checking {jobs.Length} selected files and comparing their pixels locally…";
                    string reply = await matcher.Match(projectRoot, line, token);
                    token.ThrowIfCancellationRequested();
                    result = ReadSubjects(reply, jobs, limit, negative.Length != 0, retain);
                }
                var hits = result.Rows.Where(row => row.Keep).ToArray();
                var alternatives = result.Rows.Where(row => row.Score < limit * 1000 &&
                    (!row.Against.HasValue || row.Score > row.Against.Value)).Take(3).ToArray();
                var matches = review ? alternatives : hits;
                string count = hits.Length == 1 ? "1 match" : $"{hits.Length} matches";
                string summary = $"{count} · {result.Rows.Count} scored · {result.Missing} unavailable" +
                    (source.Length > jobs.Length ? $" · newest {jobs.Length} of {source.Length}" : "") +
                    $" · {result.Encoded} encoded · {result.Reused} reused · {result.Milliseconds} ms local matching" +
                    (matcher.ReusedText ? " · Model and query reused" : matcher.Reused ? " · Model reused" : "") +
                    (!review && retain && !result.Remembered && result.Rows.Count > 0 ? " · Cache unavailable" : "");
                status.Text = "Checking image previews…";
                string cutoff = (limit / 1000.0).ToString("0.00", CultureInfo.InvariantCulture);
                foreach (var item in matches)
                {
                    var job = item.Job;
                    var row = new DockPanel { Margin = new Thickness(0, 4, 0, 4) };
                    var picture = new Image { Width = 96, Height = 64, Margin = new Thickness(0, 0, 10, 0) };
                    try { picture.Source = await ShelfInventory.DownloadPreview(projectRoot, job, token); }
                    catch (MediaExitUnconfirmed) { throw; }
                    catch (Exception ex) when (BrowserCheckError(ex) || ex is ShelfException or FormatException)
                    { throw new MediaCommandException("The selected files changed or a preview failed. Refresh the queue and match again."); }
                    token.ThrowIfCancellationRequested();
                    row.Children.Add(picture);
                    var add = LivingButton("Add to Shelf", () =>
                    {
                        ShowShelfWidget();
                        if (!shelfWidget.OfferDownload(job)) status.Text = "Finish or dismiss the current Shelf selection first.";
                    });
                    AutomationProperties.SetName(add, (review ? "Add suggestion to Shelf: " : "Add subject match to Shelf: ") + job.Name);
                    DockPanel.SetDock(add, Dock.Right);
                    row.Children.Add(add);
                    // Keep the worker's precision so a below-cutoff score
                    // cannot round up to the displayed minimum.
                    string Number(int n) => (n / 1000000.0).ToString("0.000###", CultureInfo.InvariantCulture);
                    string warning = review ? $" · Below {cutoff}" : "";
                    var label = Detail($"{job.Name}{warning}\nSimilarity {Number(item.Score)}" +
                        (item.Against.HasValue ? $" · Exclusion {Number(item.Against.Value)}" : ""));
                    AutomationProperties.SetName(label, (review ? "Subject suggestion: " : "Subject match: ") + job.Name);
                    row.Children.Add(label);
                    output.Children.Add(row);
                }
                token.ThrowIfCancellationRequested();
                if (!SameSelection())
                    throw new MediaCommandException("The queue selection changed. Match again to check the latest items.");
                if (matches.Length > 0) scroll.Visibility = Visibility.Visible;
                if (!review && hits.Length == 0 && alternatives.Length > 0) belowMinimum = result;
                status.Text = review
                    ? $"0 matches · Closest suggestions below {cutoff} · Previews checked in {watch.ElapsedMilliseconds} ms"
                    : summary + (result.Rows.Count == 0 ? " · Refresh the queue and check the saved files." :
                        belowMinimum != null ? $" · Review suggestions below {cutoff} with Show closest." :
                        hits.Length == 0 ? " · No image scored higher for your subject than for the exclusion." :
                        $" · {watch.ElapsedMilliseconds} ms with previews");
                accepted = true;
                if (!review) logs.Record(OperationalEvent.MediaSubjects);
            }
            catch (MediaExitUnconfirmed)
            {
                Clear();
                status.Text = "The image worker may still be running. No result was accepted. Check Logs before trying again.";
                logs.Record(OperationalEvent.MediaExitUnknown);
            }
            catch (Exception error) when (BrowserCheckError(error) || error is FormatException)
            {
                Clear();
                status.Text = invalidated ? "The selection changed. Match again to check the latest images." :
                    cancel.IsCancellationRequested ? "Matching cancelled." :
                    error is MediaCommandException ? error.Message : "Could not verify local matches. Check the image model and refresh the queue.";
                logs.Record(cancel.IsCancellationRequested ? OperationalEvent.MediaMatchCancelled : OperationalEvent.MediaFailed);
            }
            finally
            {
                if (stopSubjectSearch == RequestStop) stopSubjectSearch = null;
                active = null;
                if (!accepted) await Unload();
                Sync();
            }
        }
        forget = LivingButton("Clear saved vectors", async () => await Forget());
        forget.ToolTip = "Remove all saved image vectors for this user. Images and queue entries are kept.";
        storage.Children.Add(forget);
        run = LivingButton("Match images", async () => await Run(), true);
        void Submit(object sender, System.Windows.Input.KeyEventArgs e)
        {
            if (e.Key != System.Windows.Input.Key.Enter || !run.IsEnabled) return;
            e.Handled = true;
            _ = Run();
        }
        subject.KeyDown += Submit;
        exclude.KeyDown += Submit;
        run.Margin = new Thickness(0, 0, 8, 0);
        closest = LivingButton("Show closest", async () => await Run(true));
        closest.ToolTip = "Review up to three lower-scoring previews from this search. Your exclusion still applies.";
        AutomationProperties.SetName(closest, "Show closest");
        buttons.Children.Add(run);
        buttons.Children.Add(closest);
        buttons.Children.Add(stop);
        buttons.Children.Add(release);
        Space(body, buttons, 6);
        Space(body, status, 5);
        Space(body, scroll, 4);
        subject.TextChanged += (_, _) => Changed();
        exclude.TextChanged += (_, _) => Changed();
        minimum.SelectionChanged += (_, _) => Changed();
        body.IsVisibleChanged += async (_, _) =>
        {
            if (body.IsVisible) return;
            if (selection != null) Changed();
            await Unload();
        };
        Closed += async (_, _) => { RequestStop(); await Unload(); };
        Sync();
        return (area, Refresh);
    }
}
