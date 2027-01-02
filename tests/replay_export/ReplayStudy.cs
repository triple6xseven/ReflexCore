// Opt-in acquisition in the separately compiled test host. The operator
// teaches one example using the real panel and starts each owned group.
// No alternative input transport. A refusal consumes its allocated case.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;

internal sealed partial class ReplayLab
{
    const BindingFlags Static = BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer { MaxJsonLength = 16 * 1024 * 1024 };
    static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);
    static string Bin(string exe) => Path.Combine(AppDomain.CurrentDomain.BaseDirectory, exe + ".exe");
    static string Digest(string path)
    {
        using var sha = SHA256.Create();
        using var stream = File.OpenRead(path);
        return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "").ToLowerInvariant();
    }
    static void Save(string file, object data)
    {
        using var f = new FileStream(file, FileMode.CreateNew, FileAccess.Write, FileShare.None);
        byte[] raw = Utf8.GetBytes(Json.Serialize(data));
        f.Write(raw, 0, raw.Length);
        f.Flush(true);
    }

    public sealed class Assignment
    {
        public string id { get; set; }
        public string group { get; set; }
        public string effect { get; set; }
        public string layout { get; set; }
        public string scenario { get; set; }
        public int seed { get; set; }
    }
    public sealed class Manifest
    {
        public string schema { get; set; }
        public Assignment[] cases { get; set; }
    }

    static object Property(object target, string name) =>
        target.GetType().GetProperty(name, Instance).GetValue(target);
    Type StudioType(string name) => studio.GetType("ReflexCore.Studio." + name, true);
    object Method(string type, string name, params object[] args) =>
        StudioType(type).GetMethod(name, Static).Invoke(null, args);
    uint InputMark() => (uint)Method("ControlWindow", "InputMark");
    bool Busy => (bool)Property(desk, "Busy");
    bool stopped, running;
    string interruption;
    TaskCompletionSource<bool> resume;
    string folder, planHash;
    Process fixture;
    int command, trial;
    uint mark;
    readonly Button next = new Button { Margin = new Thickness(0, 0, 0, 8), MinHeight = 32 };
    readonly List<object> rows = new List<object>();

    void OfferStudy(string manifest, string expected)
    {
        if (new FileInfo(manifest).Length > 128 * 1024 || Digest(manifest) != expected)
            throw new InvalidDataException("Manifest identity changed.");
        planHash = expected;
        var plan = Json.Deserialize<Manifest>(File.ReadAllText(manifest, Utf8));
        if (plan.schema != "reflexcore.desktop-export.manifest.v1" || plan.cases.Length is < 1 or > 160)
            throw new InvalidDataException();
        foreach (var c in plan.cases)
        {
            if (c.group is not ("source_train" or "target_train" or "source_retention" or "target_holdout") ||
                c.layout is not ("original" or "swapped" or "stacked" or "moved" or "decoy" or "duplicate" or "absent" or "disabled" or "stale") ||
                c.effect is not ("both" or "screen-only" or "file-only" or "neither" or "missing" or "locked" or "non-overlap" or "early-banner" or "overwrite") ||
                c.scenario is not ("observe" or "blocked" or "cancel-before" or "cancel-during" or "foreign-writer" or "swap-after" or "already") ||
                c.seed < 0 || c.seed > 65535) throw new InvalidDataException();
        }
        var groups = plan.cases.GroupBy(c => c.group).ToArray();
        if (!groups.SelectMany(g => g).SequenceEqual(plan.cases)) throw new InvalidDataException();
        var panel = (Window)Get(desk, "panel");
        var body = (StackPanel)((ScrollViewer)panel.Content).Content;
        body.Children.Insert(0, next);
        int index = 0;
        string Prompt() => "Run " + groups[index].Key + " · " + groups[index].Count() +
            " attempts in a new " + Adapter(groups[index].Key) + " fixture · Esc stops";
        next.Content = Prompt();
        panel.Closed += (_, _) => {
            stopped = true;
            if (running) Call(desk, "Stop");
            resume?.TrySetResult(false);
        };
        next.Click += async (_, _) =>
        {
            if (running && resume != null && !Busy && !stopped)
            {
                next.IsEnabled = false;
                resume.TrySetResult(true);
                return;
            }
            if (running || stopped || Busy || index == groups.Length) return;
            if (Get(desk, "lesson") == null)
            {
                Call(desk, "Say", "Teach one Export in the selected fixture first. Then return to this button.");
                return;
            }
            next.IsEnabled = false;
            running = true;
            try
            {
                await Collect(groups[index].Key, groups[index].ToArray());
                index++;
                if (index == groups.Length)
                {
                    Save(Path.Combine(scratch, "acquisition.json"), new {
                        schema = "reflexcore.desktop-export.acquisition.v1", manifest_sha256 = planHash,
                        collector_sha256 = Digest(Bin("ReplayLab")), studio_sha256 = Digest(studio.Location),
                        forms_sha256 = Digest(Bin("ReplayFormsFixture")), wpf_sha256 = Digest(Bin("ReplayWpfFixture")), rows
                    });
                    next.Content = "Study finished · " + rows.Count + " attempts recorded · No fit performed";
                }
                else { next.Content = Prompt(); next.IsEnabled = true; }
            }
            catch (Exception ex)
            {
                stopped = true;
                Call(desk, "Stop");
                next.Content = "Stopped · " + rows.Count + " attempts recorded · Check the local receipt";
                File.WriteAllText(Path.Combine(scratch, "failure.txt"), ex.GetBaseException().ToString());
            }
            finally
            {
                running = false;
                Call(desk, "ClearTransfer", false);
                if (fixture != null)
                {
                    if (!fixture.HasExited) { try { await Command("close"); } catch (Exception) { } }
                    fixture.Dispose();
                    fixture = null;
                }
            }
        };
    }

    static string Adapter(string group) => group.StartsWith("source_", StringComparison.Ordinal) ? "Forms" : "Wpf";
    string Output => Path.Combine(folder, "report.txt");

    async Task Ack()
    {
        var elapsed = Stopwatch.StartNew();
        while (elapsed.ElapsedMilliseconds < 6000)
        {
            if (fixture.HasExited && command == 0) throw new InvalidOperationException("Fixture unavailable.");
            string path = Path.Combine(folder, "ack.txt");
            if (File.Exists(path))
            {
                using var f = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
                using var reader = new StreamReader(f, Encoding.ASCII);
                var line = reader.ReadLine();
                if (line == command + " ok") return;
                if (line == command + " error") throw new InvalidDataException("Fixture rejected command.");
            }
            await Task.Delay(32);
        }
        throw new TimeoutException("Fixture acknowledgment missing.");
    }

    async Task Command(string value)
    {
        string path = Path.Combine(folder, "command.txt");
        string tmp = path + ".tmp";
        using (var file = new FileStream(tmp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
        {
            var bytes = Encoding.ASCII.GetBytes(++command + " " + value);
            file.Write(bytes, 0, bytes.Length);
        }
        if (command == 1) File.Move(tmp, path);
        else File.Replace(tmp, path, null);
        await Ack();
        if (value.StartsWith("reset ", StringComparison.Ordinal)) trial++;
    }

    // One foreground request on the explicit group button. Never reacquire
    // foreground after a loss. No search by a similar name or title.
    async Task SelectOwned(string adapter)
    {
        string app = "Replay" + adapter + "Fixture";
        var expected = (string)Method("ReplayExportBinding", "Digest", app);
        if (!string.Equals(Digest(Bin(app)), expected, StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("Wrong fixture binary.");
        mark = InputMark();
        fixture = Process.Start(new ProcessStartInfo(Bin(app), "--root \"" + folder + "\"")
            { UseShellExecute = false, WorkingDirectory = scratch });
        await Ack();
        fixture.Refresh();
        var picker = (ComboBox)Get(desk, "windows");
        Call(desk, "RefreshWindows");
        object selected = picker.Items.Cast<object>().Single(w => (int)Property(w, "Pid") == fixture.Id &&
            (IntPtr)Property(w, "Window") == fixture.MainWindowHandle);
        picker.SelectedItem = selected;
        await Handoff(selected);
    }

    async Task Handoff(object selected)
    {
        if (stopped || fixture.HasExited || selected == null || (int)Property(selected, "Pid") != fixture.Id ||
            (IntPtr)Property(selected, "Window") != fixture.MainWindowHandle ||
            !await (Task<bool>)Method("ControlWindow", "Focus", selected, mark, CancellationToken.None))
            throw new OperationCanceledException("No foreground handoff.");
        Check();
    }

    string LostControl()
    {
        if (stopped || fixture.HasExited) return "Closed";
        if ((bool)StudioType("ControlWindow").GetProperty("Escape", Static).GetValue(null)) return "Escape";
        if (InputMark() != mark) return "Input";
        object item = ((ComboBox)Get(desk, "windows")).SelectedItem;
        if (item == null || (int)Property(item, "Pid") != fixture.Id ||
            !(bool)Method("ControlWindow", "Foreground", item)) return "Focus";
        return null;
    }

    void Check()
    {
        string reason = LostControl();
        if (reason != null) throw new OperationCanceledException(reason);
    }

    // The operator may grant a fresh foreground handoff only after the
    // previous case and its independent assessment have both been saved.
    // No resumption inside an attempt and no automatic reacquisition.
    async Task ResumeNext()
    {
        if (stopped || fixture.HasExited) throw new OperationCanceledException("Fixture or panel closed.");
        object selected = ((ComboBox)Get(desk, "windows")).SelectedItem;
        Call(desk, "ClearTransfer", false);
        resume = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        next.Content = "Paused · " + interruption + " · Continue at case " + (rows.Count + 1) + " (no retry)";
        next.IsEnabled = true;
        bool granted = await resume.Task;
        resume = null;
        if (!granted || Busy || Get(desk, "lesson") == null ||
            selected != ((ComboBox)Get(desk, "windows")).SelectedItem) throw new OperationCanceledException();
        mark = InputMark();
        await Handoff(selected);
        interruption = null;
    }

    async Task Collect(string group, Assignment[] cases)
    {
        folder = Path.Combine(scratch, group);
        command = trial = 0;
        await SelectOwned(Adapter(group));
        using var host = Process.GetCurrentProcess();
        var start = Stopwatch.StartNew();
        var paused = new Stopwatch();
        int pauses = 0;
        TimeSpan cpu = host.TotalProcessorTime;
        foreach (var c in cases)
        {
            interruption ??= LostControl();
            if (interruption != null)
            {
                paused.Start();
                await ResumeNext();
                paused.Stop();
                pauses++;
            }
            next.Content = group + " · case " + (rows.Count + 1) + " · Esc stops";
            Check();
            await RecordCase(c);
        }
        host.Refresh(); fixture.Refresh();
        Save(folder + ".metrics.json", new { group, count = cases.Length, elapsed_ms = start.ElapsedMilliseconds,
            pauses, paused_ms = paused.ElapsedMilliseconds,
            host_cpu_ms = (host.TotalProcessorTime - cpu).TotalMilliseconds, fixture_cpu_ms = fixture.TotalProcessorTime.TotalMilliseconds,
            host_peak_rss_bytes = host.PeakWorkingSet64, fixture_peak_rss_bytes = fixture.PeakWorkingSet64,
            host_peak_private_commit_bytes = host.PeakPagedMemorySize64,
            fixture_peak_private_commit_bytes = fixture.PeakPagedMemorySize64,
            host_final_private_bytes = host.PrivateMemorySize64, fixture_final_private_bytes = fixture.PrivateMemorySize64 });
        await Command("close");
        if (!await Task.Run(() => fixture.WaitForExit(5000))) throw new TimeoutException("Fixture did not retire.");
        fixture.Dispose();
        fixture = null;
    }

    string actual;
    async Task<object> Phase(string name, string challenge = "")
    {
        Check();
        object role = Enum.Parse(StudioType("ExportMode"), name);
        Call(desk, "StartExport", role);
        if (!Busy) throw new InvalidOperationException("Controller did not start " + name);
        var timer = Stopwatch.StartNew();
        bool observedSend = false;
        while (Busy)
        {
            await Task.Delay(20);
            var active = Get(desk, "export");
            if (active == null)
            {
                if (Busy) Check();
                if (timer.ElapsedMilliseconds > 12000) throw new TimeoutException();
                continue;
            }
            if ((bool)Property(active, "Sent") && !observedSend)
            {
                observedSend = true;
                mark = InputMark(); // One Studio-tagged input batch has returned.
            }
            interruption = LostControl();
            if (interruption != null)
            {
                Call(desk, "Stop");
                break;
            }
            if (timer.ElapsedMilliseconds >= 18000) throw new TimeoutException();
            if (!observedSend && challenge == "cancel-before")
            {
                Call(desk, "Stop");
                actual = "cancel-before";
            }
            if (observedSend && challenge != "")
            {
                object witness = Property(active, "Receipt");
                if (witness != null && (int)Property(witness, "ScreenReads") > 0 &&
                    (int)Property(witness, "FileReads") > 0)
                {
                    if (challenge == "cancel-during")
                    {
                        Call(desk, "Stop");
                        actual = "cancel-during";
                    }
                    if (challenge == "foreign-writer")
                        await Assess("--external", ((Guid)Get(active, "Id")).ToString("N"), (long)Get(active, "Began"));
                    challenge = "";
                }
            }
        }
        interruption ??= LostControl();
        var record = Get(desk, "lastExport");
        if (record == null || Property(record, "Mode").ToString() != name)
            throw new InvalidOperationException("Attempt never armed. Check the visible panel.");
        if (Property(record, "Reason").ToString() == "Cancelled" && !actual.StartsWith("cancel-", StringComparison.Ordinal))
            interruption ??= "Stop";
        return record;
    }

    async Task Assess(string mode, string id, long began)
    {
        string args = mode + " \"" + folder + "\" " + fixture.Id + " " + trial + " " + id + " " + actual + " " + began;
        using var child = Process.Start(new ProcessStartInfo(Bin("ReplayAssessment"), args)
            { UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = scratch });
        if (!await Task.Run(() => child.WaitForExit(6000)) || child.ExitCode != 0)
            throw new InvalidDataException("Independent assessor failed at " + mode + " trial " + trial);
    }

    async Task RecordCase(Assignment c)
    {
        // The layout-specific reference is supplied independently. There is
        // no action demonstration, no score and no truth lookup in this step.
        string reset = "reset " + c.layout + " " + c.effect + " " + c.seed;
        actual = "observe";
        var elapsed = Stopwatch.StartNew();
        Call(desk, "ClearTransfer", false);
        bool actionable = c.layout is "original" or "swapped" or "moved" or "stacked" or "decoy";
        object record = null;
        if (actionable)
        {
            await Command("reset " + c.layout + " both 0");
            await Command("reference");
            object sample = await Task.Run(() => Method("ReplayOutput", "Remember", Output));
            desk.GetType().GetField("pickedResult", Instance).SetValue(desk, sample);
            record = await Phase("Result");
            if (interruption != null || Get(desk, "localGoal") == null)
                actual = "setup-failed";
        }
        await Command(reset);
        if (c.scenario == "already") await Command("reference");
        if (actual != "setup-failed")
        {
            record = await Phase("Preview");
            if (interruption == null && Get(desk, "proposal") != null)
            {
                if (!actionable || c.scenario == "already")
                    throw new InvalidDataException("Unexpected valid preview on a negative fixture.");
                if (c.scenario == "blocked") await Command("sample");
                if (c.scenario == "swap-after") await Command("swap");
                record = await Phase("Send", c.scenario);
            }
            else if (c.scenario != "observe" && c.scenario != "already") actual = "setup-failed";
        }
        string reason = (string)Property(record, "Reason");
        string attempt = ((Guid)Property(record, "AttemptId")).ToString("N");
        long sent = (long)Property(record, "Sent100ns");
        if (reason == "Cancelled" && sent > 0) await Task.Delay(3000); // Read-only settlement, no further input.
        if (c.scenario == "foreign-writer" && sent == 0) actual = "setup-failed";
        Save(Path.Combine(folder, attempt + ".attempt.json"), new {
            c.id, c.seed, c.scenario, interruption, elapsed_ms = elapsed.ElapsedMilliseconds,
            attempt, stage = Property(record, "Mode").ToString(), reason, record
        });
        await Assess("--assess", attempt, (long)Property(record, "Started100ns"));
        var truth = Json.Deserialize<Dictionary<string, object>>(
            File.ReadAllText(Path.Combine(folder, attempt + ".truth.json"), Utf8));
        if ((int)truth["accepted_export"] > (sent > 0 ? 1 : 0)) throw new InvalidDataException("Unrequested input.");
        var receipt = Property(record, "Evidence");
        var events = new List<object>();
        if (receipt != null)
        {
            foreach (var e in (IEnumerable)Property(receipt, "Observations"))
                events.Add(new {
                    witness = Property(e, "Witness").ToString(), state = Property(e, "State").ToString(),
                    reason = Property(e, "Reason"), from_100ns = Property(e, "From100ns"),
                    to_100ns = Property(e, "To100ns"), available_100ns = Property(e, "Available100ns"),
                    source_attempt = Property(e, "SourceAttempt"), generation = Property(e, "Generation"),
                    sequence = Property(e, "Sequence")
                });
        }
        var row = new {
            c.id, c.seed, session_id = truth["session_id"], trial, attempt_id = attempt,
            started_100ns = receipt == null ? 0L : Property(receipt, "Started100ns"),
            ended_100ns = receipt == null ? 0L : Property(receipt, "Ended100ns"),
            dispatched = sent > 0 ? 1 : 0, interventions = reason == "Cancelled" ? 1 : 0,
            stop = receipt != null ? Property(receipt, "StopReason") : reason == "Cancelled" ? "Cancelled" : "Refused",
            screen_reads = receipt == null ? 0 : Property(receipt, "ScreenReads"),
            file_reads = receipt == null ? 0 : Property(receipt, "FileReads"),
            opens = receipt == null ? 0 : Property(receipt, "SourceOpens"), events, truth
        };
        Save(Path.Combine(folder, attempt + ".row.json"), row);
        rows.Add(row);
        if (stopped || (bool)Property(record, "Attempted") && sent == 0)
            throw new OperationCanceledException("Interrupted or unconfirmed input dispatch. Do not retry.");
    }
}
