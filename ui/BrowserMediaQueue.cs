using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    partial void ShowMediaWidget();

    internal sealed class MediaCommandException : IOException
    {
        internal MediaCommandException(string message) : base(message) { }
    }

    internal sealed class MediaQueueJob
    {
        public string Id, Name, Status, Reason;
        public int Width, Height, Bytes;
    }

    internal sealed class MediaQueueState
    {
        public string Reason, Automatic;
        public bool Active, Paused;
        public MediaQueueJob[] Jobs;
    }

    internal static async Task<MediaQueueState> MediaCommand(string root, string operation, byte[] request = null)
    {
        if (operation is not ("media-status" or "recover-png" or "queue-png" or "auto-enable" or "auto-disable" or
            "pause-media" or "resume-media" or "stop-media") || (operation is "queue-png" or "auto-enable") != (request != null))
            throw new ArgumentException();
        const int limit = 128 * 1024;
        var reply = await MediaReply(root, operation, request, limit, operation == "recover-png" ? 60000 : 10000, default);
        var state = DecodeMediaState(reply);
        if (((operation is "auto-disable" or "stop-media") && state.Automatic != "Off") ||
            (operation == "auto-enable" && state.Automatic is ("Off" or "Unknown"))) throw new InvalidDataException();
        if (!state.Paused && operation is ("queue-png" or "resume-media"))
        {
            // The native queue owns the lock, stop state and lifetime. Closing a view
            // must never terminate a background download or launch an extra retry.
            try
            {
                using var process = System.Diagnostics.Process.Start(MediaStart(root, "run-media")) ?? throw new IOException();
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                throw new MediaCommandException("The queue was updated. Check its status and select Resume to start the worker.");
            }
        }
        return state;
    }

    internal static MediaQueueState DecodeMediaState(string reply)
    {
        var json = new JavaScriptSerializer { MaxJsonLength = 128 * 1024, RecursionLimit = 6 };
        if (json.DeserializeObject(reply) is not Dictionary<string, object> data || data.Count != 6 ||
            !data.TryGetValue("status", out var status) || status is not ("ok" or "failed") ||
            !data.TryGetValue("reason", out var message) || message is not string reason ||
            !data.TryGetValue("automatic", out var rule) || rule is not string automatic || String.IsNullOrWhiteSpace(automatic) ||
            !data.TryGetValue("active", out var worker) || worker is not bool active ||
            !data.TryGetValue("paused", out var hold) || hold is not bool paused ||
            !data.TryGetValue("jobs", out var rows) || rows is not object[] jobs || jobs.Length > 50)
            throw new InvalidDataException();
        if (Equals(status, "failed")) throw new MediaCommandException(reason);
        var ids = new HashSet<string>();
        var report = new MediaQueueState { Reason = reason, Automatic = automatic, Active = active,
            Paused = paused, Jobs = new MediaQueueJob[jobs.Length] };
        for (int i = 0; i < jobs.Length; i++)
        {
            if (jobs[i] is not Dictionary<string, object> row || row.Count != 7 ||
                !row.TryGetValue("id", out var identity) || identity is not string id ||
                !Regex.IsMatch(id, @"\A[a-f0-9]{56}\z") || !ids.Add(id) ||
                !row.TryGetValue("name", out var file) || file is not string name || String.IsNullOrWhiteSpace(name) ||
                !row.TryGetValue("status", out var stage) || stage is not string state ||
                state is not ("queued" or "downloading" or "verifying" or "verified" or "duplicate" or
                    "interrupted" or "unconfirmed" or "cancelled" or "failed") ||
                !row.TryGetValue("reason", out var detail) || detail is not string description ||
                !row.TryGetValue("bytes", out var size) || size is not int bytes || bytes is < 0 or > 8388608 ||
                (bytes == 0 && state is ("verified" or "duplicate")) ||
                !row.TryGetValue("width", out var x) || x is not int width || width is < 1 or > 8192 ||
                !row.TryGetValue("height", out var y) || y is not int height || height is < 1 or > 8192 ||
                width * height > 8000000)
                throw new InvalidDataException();
            report.Jobs[i] = new MediaQueueJob { Id = id, Name = name, Status = state, Reason = description,
                Bytes = bytes, Width = width, Height = height };
        }
        return report;
    }

    (Expander Section, Action Show, Action Refresh) CreateMediaQueue(Action openChrome)
    {
        var panel = new StackPanel();
        var section = new Expander { Header = "Media Hunter queue", Content = panel };
        var buttons = new WrapPanel();
        var status = Heading("", 14);
        status.TextWrapping = TextWrapping.Wrap;
        var hint = Detail("");
        var automatic = Detail("");
        AutomationProperties.SetName(automatic, "Automatic collection status");
        var rows = new StackPanel();
        var list = new ScrollViewer { MaxHeight = 250 };
        ConfigureScroll(list, rows);
        AutomationProperties.SetName(status, "Media queue status");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        AutomationProperties.SetName(list, "Recent image saves");
        var refresh = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
        bool busy = false, pending = false, justQueued = false;
        bool Visible() => panel.IsVisible && WindowState != WindowState.Minimized;
        var actions = new WrapPanel();
        foreach (var button in new[] {
            LivingButton("Open Chrome tools", openChrome),
            LivingButton("Show widget", () => ShowMediaWidget(), true) })
        {
            button.Margin = new Thickness(0, 3, 8, 3);
            actions.Children.Add(button);
        }
        foreach (var (title, command, help) in new[] {
            ("Refresh queue", "media-status", "Read the latest local results."),
            ("Check interrupted", "recover-png", "Verify interrupted saves without downloading again."),
            ("Pause", "pause-media", "Hold pending jobs after the current file finishes."),
            ("Resume", "resume-media", "Start approved pending jobs. Interrupted downloads need a fresh review."),
            ("Disable auto", "auto-disable", "Revoke the page rule and cancel its unfinished downloads."),
            ("Stop queue", "stop-media", "Disable automatic collection and cancel all background jobs. Save image runs separately.") })
        {
            var button = LivingButton(title, async () => await Update(command));
            button.ToolTip = help;
            button.Margin = new Thickness(0, 3, 8, 3);
            buttons.Children.Add(button);
        }
        Space(panel, status, 5);
        Space(panel, automatic, 3);
        Space(panel, hint, 3);
        Space(panel, actions, 4);
        Space(panel, buttons, 0);
        Space(panel, list, 5);

        void Display(MediaQueueState state, string command)
        {
            int queued = state.Jobs.Count(job => job.Status == "queued");
            string mode = state.Paused ? "Queue paused" : state.Active ? "Save active" : queued > 0 ? "Waiting for Resume" : "Idle";
            string count = state.Jobs.Length == 0 ? "No recent saves" :
                $"{queued} queued · {state.Jobs.Count(job => job.Status == "verified")} verified · {state.Jobs.Length} recent";
            status.Text = $"{mode} · {count}";
            automatic.Text = $"Automatic collection · {state.Automatic} · Checked at {DateTime.Now:T}";
            if (command != "media-status") hint.Text = state.Reason;
            else if (state.Jobs.Any(job => job.Status is "interrupted" or "unconfirmed"))
                hint.Text = state.Active ? "Let the current save finish, then choose Check interrupted."
                    : "Check interrupted verifies saved files without downloading. Inspect unconfirmed files before retrying.";
            else if (state.Paused) hint.Text = "Choose Resume to allow pending jobs. Cancelled jobs stay cancelled.";
            else if (state.Automatic.EndsWith("Waiting for Chrome", StringComparison.Ordinal))
                hint.Text = "Choose Watch this page in Chrome. Use Refresh queue or Show widget to see new saves.";
            else if (state.Jobs.Length == 0 && state.Automatic == "Off")
                hint.Text = "Open Chrome tools → Review Chrome image. Send a selection from the extension, then choose Queue image.";
            else hint.Text = "Pause waits for the current file. Stop queue cancels background jobs and turns off automatic collection.";
            rows.Children.Clear();
            foreach (var job in state.Jobs)
            {
                string size = job.Bytes > 0 ? $" · {job.Bytes:N0} bytes" : "";
                var name = Heading($"{job.Status}   ·   {job.Name}", 13);
                name.TextWrapping = TextWrapping.Wrap;
                name.ToolTip = "Job " + job.Id;
                Space(rows, name, 5);
                Space(rows, Detail($"{job.Width} × {job.Height}{size}   {job.Reason}".TrimEnd(), 12), 1);
            }
        }

        async Task Update(string command)
        {
            if (busy) { pending = true; return; }
            busy = true;
            bool followLaunch = justQueued || command == "resume-media";
            justQueued = false;
            refresh.Stop();
            buttons.IsEnabled = false;
            if (command != "media-status" || status.Text.Length == 0) status.Text = command == "recover-png"
                ? "Verifying interrupted saves…" : "Checking the queue…";
            try
            {
                var state = await MediaCommand(projectRoot, command);
                Display(state, command);
                if (Visible() && (state.Active || followLaunch)) refresh.Start();
            }
            catch (Exception error) when (BrowserCheckError(error))
            {
                rows.Children.Clear();
                hint.Text = "Use Refresh queue to check the latest result before starting another download.";
                automatic.Text = "Automatic collection · Unconfirmed";
                status.Text = error is MediaCommandException ? error.Message :
                    "Could not confirm the queue state. Refresh before retrying.";
            }
            finally
            {
                busy = false;
                buttons.IsEnabled = true;
                if (pending) { pending = false; Refresh(); }
            }
        }

        void Refresh()
        {
            if (Visible()) _ = Update("media-status");
            else refresh.Stop();
        }
        void Show()
        {
            justQueued = true;
            if (section.IsExpanded) Refresh();
            else section.IsExpanded = true;
            section.BringIntoView();
        }
        refresh.Tick += (_, _) => { refresh.Stop(); Refresh(); };
        panel.IsVisibleChanged += (_, _) => Refresh();
        StateChanged += (_, _) => Refresh();
        Closed += (_, _) => refresh.Stop();
        return (section, Show, Refresh);
    }
}
