// Owned Windows adapter only. The Rust owner reads the fixtures independently.
// The wire carries no window handles, text, file names or reusable approval.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

internal sealed partial class ReplayLab
{
    string decisionScope;
    static bool DigestId(string id) => id.Length == 64 && id.All(c => "0123456789abcdef".Contains(c));
    static int SearchId(object control) => Get(control, "Action").ToString() switch
    {
        "MatchCase" => 1,
        "WholeWord" => 2,
        _ => 0
    };

    static void SendDecision(object value)
    {
        Console.WriteLine(Json.Serialize(value));
        Console.Out.Flush();
    }

    async Task<string[]> ReceiveDecision()
    {
        var waiting = Task.Run(() => Console.ReadLine());
        var panel = (Window)Get(desk, "panel");
        await WaitFor(() => waiting.IsCompleted || !panel.IsVisible, "owner_timeout", 15000);
        Require(panel.IsVisible && waiting.IsCompleted, "closed");
        string line = await waiting;
        Require(line != null && line.Length <= 200, "owner_disconnected");
        return line.Split(' ');
    }

    // Only the two uniquely enabled search filters are in this action space.
    static int[] Options(Array state) => state.Cast<object>()
        .Where(c => (bool)Get(c, "Enabled") && !(bool)Get(c, "Checked"))
        .Select(SearchId).Where(id => id != 0).OrderBy(id => id).ToArray();

    static bool RecallFolder(string run)
    {
        string presets = Path.Combine(run, "presets");
        return Console.IsInputRedirected && Console.IsOutputRedirected &&
            Directory.EnumerateFileSystemEntries(run).SequenceEqual(new[] { presets }) && Directory.Exists(presets) &&
            (File.GetAttributes(presets) & FileAttributes.ReparsePoint) == 0 &&
            Directory.EnumerateFileSystemEntries(presets).SequenceEqual(new[] { Path.Combine(presets, "replay-apps-v1.bin") });
    }

    async Task Decisions(int recall)
    {
        Require(Console.IsInputRedirected && Console.IsOutputRedirected, "missing_owner");
        var picker = (ComboBox)Get(Apps, "appSkills");
        Require(picker.Items.Count == (recall == 0 ? 0 : 2), "unexpected_store");
        var seen = new HashSet<string>();
        SendDecision(new { ready = true });
        for (int step = 0; step < 13; ++step)
        {
            var fields = await ReceiveDecision();
            if (fields.Length == 1 && fields[0] == "finish") return;
            Require(fields.Length == 5 && DigestId(fields[0]) && seen.Add(fields[0]) &&
                fields[1] is "forms" or "wpf" && fields[2] is "show" or "teach" or "replay" or "stop" or "stale" or "revert" or "adapt" or "retain" or "challenge" or "recall" &&
                (fields[2] == "show" ? step == 0 && fields[3] == "0" : fields[3] is "1" or "2"), "invalid_offer");
            string scope = decisionScope = fields[0], kind = fields[2];
            bool teach = kind is "teach" or "show";
            int goal = fields[3][0] - '0';
            Require(recall == 0 ? kind != "recall" :
                goal == recall && step < 3 && fields[1] == (step == 1 ? "forms" : "wpf") &&
                kind == (step == 2 ? "challenge" : "recall"), "different_recall");
            long revision = long.Parse(fields[4], NumberStyles.None, CultureInfo.InvariantCulture);
            Require(teach == (revision == 0), "invalid_revision");
            string layout = kind switch
            {
                "stale" => "late-duplicate",
                "adapt" or "retain" or "challenge" or "revert" or "recall" => kind,
                _ => "normal"
            };
            await Choose(fields[1] == "forms", layout);
            object window = AppWindows.SelectedItem, preview = null;
            int[] options;
            int selected = goal;
            if (teach)
            {
                options = Options(await Task.Run(() => (Array)Method("ReplayAppSurface", "Read", window, CancellationToken.None)));
            }
            else
            {
                picker.SelectedItem = picker.Items.Cast<object>().Single(l => (long)Property(l, "Revision") == revision);
                await Preview();
                preview = Get(Apps, "appPreview");
                var plan = Get(preview, "Plan");
                Require((bool)Property(plan, "Pending") && !(bool)Property(plan, "TwoSteps") &&
                    (bool)Property(plan, "StartGoal") && (long)Property(Get(plan, "Lesson"), "Revision") == revision,
                    "changed_plan");
                selected = SearchId(Property(plan, "Start"));
                options = Options((Array)Get(preview, "State"));
            }
            var age = Stopwatch.StartNew();
            SendDecision(new { scope, revision, selected, options });
            var accepted = await ReceiveDecision();
            Require(accepted.Length == 2 && accepted[0] == scope && DigestId(accepted[1]) &&
                age.ElapsedMilliseconds <= 1500 && selected == goal && !Busy &&
                ReferenceEquals(preview, Get(Apps, "appPreview")) && ReferenceEquals(window, AppWindows.SelectedItem) &&
                !fixture.HasExited && ReferenceEquals(window, AppWindowFor(fixture)), "expired_selection");
            string selection = accepted[1], outcome;
            if (teach)
            {
                if (kind == "show")
                {
                    // The first choice comes from the normal Replay hook.
                    // Never inject a demonstration if it is missed or cancelled.
                    PressApp("teachApp");
                    bool announced = false;
                    await WaitFor(() =>
                    {
                        if (!Busy) return true;
                        if (!announced && Caption.StartsWith("Ready ·", StringComparison.Ordinal))
                        {
                            announced = true;
                            Note("demonstration_ready");
                            Console.Error.WriteLine("Replay ready. Click Match case or Whole words only once in Find in notes.");
                        }
                        return false;
                    }, "show_timeout", 27000);
                    Require(Caption.StartsWith("Learned ·"), "no_demonstration_" + Phase());
                    selected = Property(picker.SelectedItem, "Action").ToString() switch
                    {
                        "MatchCase" => 1,
                        "WholeWord" => 2,
                        _ => throw new InvalidDataException("unsupported_demonstration")
                    };
                }
                else if (goal == 1) await Teach("caseFlag", true, "Match case");
                else await Teach("wordFlag", true, "Whole word");
                var saved = picker.SelectedItem;
                Require((bool)Property(saved, "State") && (int)Property(saved, "Demonstrations") == 1 &&
                    Property(saved, "Action").ToString() == (selected == 1 ? "MatchCase" : "WholeWord"), "lesson_mismatch");
                revision = (long)Property(saved, "Revision");
                outcome = "learned";
            }
            else if (kind is "replay" or "adapt" or "retain" or "challenge" or "recall")
            {
                await Apply(true);
                outcome = "verified";
            }
            else
            {
                int credit = (int)Property(picker.SelectedItem, "Verified");
                if (kind == "stale")
                {
                    File.WriteAllText(Evidence + ".duplicate", "1");
                    await WaitFor(() => State()["hasDuplicate"] == 1, "duplicate_timeout");
                    await Apply(false);
                    outcome = "stale";
                }
                else
                {
                    if (kind == "stop")
                    {
                        PressApp("applyApp");
                        await WaitFor(() => !Busy || Caption.StartsWith("Sent once.") &&
                            State()[goal == 1 ? "caseChanges" : "wordsChanges"] == 1, "stop_timeout");
                        Require(Busy, "late_stop");
                        PressApp("stopApp");
                    }
                    else await Apply(false);
                    Require((string)((Button)Get(Apps, "previewApp")).Content == "Check result", "missing_readback");
                    await Preview(false);
                    Require(Caption.StartsWith(kind == "stop" ? "Already set" : "Not set"), "readback_failed");
                    outcome = kind == "stop" ? "interrupted" : "conflict";
                }
                Require((int)Property(picker.SelectedItem, "Verified") == credit, "false_credit");
            }
            Require(!fixture.HasExited, "lost_generation");
            SendDecision(new { scope, selection, revision, selected, outcome });
        }
        throw new InvalidDataException("too_many_generations");
    }
}
