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
using System.Windows.Automation;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const string SharingFile = "studio-activity.json";
    bool shareActivity, activityReady;
    CancellationTokenSource activityOwner;
    object lastDelta, lastMedia, lastBatch;
    long shareAfter;
    (int queued, int verified, int unresolved, bool active, bool paused)? mediaDigest;

    void LoadActivityBridge()
    {
        shareActivity = WidgetSettings.Bool(WidgetSettings.Read(Path.Combine(WidgetSettings.Folder, SharingFile)), "share");
        Loaded += (_, _) => { activityReady = true; ChangeActivitySharing(); };
        Closed += (_, _) => { activityReady = false; ChangeActivitySharing(); };
    }

    Sw BuildActivityToggle()
    {
        var toggle = new Sw(shareActivity) { Content = "Share activity with MCP",
            ToolTip = "Allow local diagnostics while Studio, logging and MCP are on. Shares recent event codes and counts only. No file names, URLs or content." };
        AutomationProperties.SetName(toggle, "Share activity with MCP");
        toggle.Changed += value =>
        {
            try
            {
                WidgetSettings.Save(new Dictionary<string, object> { ["share"] = value }, new[] { "share" }, SharingFile);
                shareActivity = value;
                ChangeActivitySharing();
                logFeedback.Text = value ? "Local activity sharing needs logging and MCP enabled. Only event codes and totals are shared."
                    : "Activity sharing stopped.";
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                toggle.Put(shareActivity);
                logFeedback.Text = "Could not save the activity preference.";
            }
        };
        return toggle;
    }

    void ClearDeltaReport() => lastDelta = null;

    // Share only the most recent accepted comparison, never the checkpoint,
    // paths, names, browser data or the contents of a worker message.
    void ReportDelta(long scope, long generation, long total, long added, long missing, long replaced,
        long metadata, long uncertain, long? net)
    {
        if (activityOwner != null)
            lastDelta = new { scope, generation, total, added, missing, replaced, metadata, uncertain, net_bytes = net,
                observed_utc_ms = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() };
    }

    void ReportBatch(bool convert, bool running, bool stopped, int total, int completed, int passed)
    {
        if (activityOwner != null)
            lastBatch = new { convert, running, stopped, total, completed, passed,
                observed_utc_ms = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() };
    }

    void ReportMedia(MediaQueueState state)
    {
        if (!logs.Enabled) return;
        int queued = state.Jobs.Count(job => job.Position > 0);
        int verified = state.Jobs.Count(job => job.Status == "verified");
        int unresolved = state.Jobs.Count(job => job.Status is "interrupted" or "unconfirmed" or "failed");
        var signature = new { queued, verified, unresolved, active = state.Active, paused = state.Paused };
        var current = (queued, verified, unresolved, state.Active, state.Paused);
        if (current != mediaDigest)
        {
            mediaDigest = current;
            logs.Record(OperationalEvent.MediaChanged);
        }
        if (activityOwner != null)
            lastMedia = new { counts = signature, observed_utc_ms = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() };
    }

    bool ActivityAllowed() => activityReady && shareActivity && logs.Enabled && !String.IsNullOrEmpty(projectRoot) &&
        File.Exists(Path.Combine(projectRoot, "data", "settings", "mcp.enabled"));

    void ChangeActivitySharing()
    {
        var previousOwner = activityOwner;
        activityOwner = null;
        previousOwner?.Cancel();
        lastDelta = lastMedia = lastBatch = null;
        // Never reveal events from before opt-in.
        shareAfter = logs.Version;
        if (!ActivityAllowed()) return;
        activityOwner = new CancellationTokenSource();
        _ = ServeActivity(activityOwner);
    }

    string ActivityGeneration()
    {
        var path = Path.Combine(projectRoot, "data", "bridge", "supervisor-Studio.txt");
        var file = new FileInfo(path);
        if (!file.Exists || file.Length is < 1 or > 256 || (file.Attributes & FileAttributes.ReparsePoint) != 0)
            throw new InvalidDataException();
        using var owner = Process.GetCurrentProcess();
        string[] fields = File.ReadAllText(path).Split(' ');
        if (fields.Length != 4 || fields[0] != "reflexcore.supervisor.v1" ||
            fields[1] != owner.Id.ToString(CultureInfo.InvariantCulture) ||
            fields[2] != owner.StartTime.ToUniversalTime().Ticks.ToString(CultureInfo.InvariantCulture) ||
            !Guid.TryParseExact(fields[3], "N", out _)) throw new InvalidDataException();
        return fields[3];
    }

    async Task ServeActivity(CancellationTokenSource owner)
    {
        // One passive, current-user-only connection. No polling, requests,
        // queue commands or filesystem observations are issued by this reader.
        try
        {
            string generation = ActivityGeneration();
            while (activityOwner == owner && ActivityAllowed())
            {
                using var pipe = OpenCurrentUserPipe("ReflexCore.Studio.Activity." + generation);
                using var close = owner.Token.Register(() => pipe.Dispose());
                await pipe.WaitForConnectionAsync(owner.Token);
                if (activityOwner != owner || !ActivityAllowed() || ActivityGeneration() != generation) break;
                var recent = logs.Snapshot().Where(e => e.Id > shareAfter)
                    .Reverse().Take(32).Reverse().Select(e => new {
                        id = e.Id, utc_ms = new DateTimeOffset(e.Utc).ToUnixTimeMilliseconds(),
                        component = e.Component, severity = e.Severity, code = e.Event.ToString()
                    }).ToArray();
                var bytes = Encoding.UTF8.GetBytes(new JavaScriptSerializer { MaxJsonLength = 16384 }.Serialize(new {
                    schema = "reflexcore.studio.activity.v1", generation, events = recent,
                    delta = lastDelta, media = lastMedia, batch = lastBatch, sampled_utc_ms = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()
                }));
                if (bytes.Length > 16384) throw new InvalidDataException();
                using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(2));
                using var closeSlow = timeout.Token.Register(() => pipe.Dispose());
                try { await pipe.WriteAsync(bytes, 0, bytes.Length, timeout.Token); }
                catch (Exception ex) when (ex is IOException or ObjectDisposedException or OperationCanceledException) { }
            }
        }
        catch (Exception ex) when (BrowserCheckError(ex))
        {
            if (activityOwner == owner) logFeedback.Text = "Activity sharing unavailable. Use the installed Studio and check the MCP switch.";
        }
        finally
        {
            if (activityOwner == owner) activityOwner = null;
            owner.Dispose();
        }
    }
}
