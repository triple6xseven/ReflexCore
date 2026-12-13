// Two inert HWNDs on one UI thread. The foreground sample is supplied by the
// fixture. The sink only counts grants and never captures or sends input.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;
using ReflexCore.SharedControl;

public static class PracticeTargetFixture
{
    static void Require(bool ok, string detail)
    {
        if (!ok) throw new InvalidOperationException(detail);
    }

    static bool Same(Dictionary<string,object> row, string expected)
    {
        try { return PracticeTarget.Describe(row) == expected; }
        catch (Exception) { return false; }
    }

    public static bool Readable(string folder)
    {
        try { return PracticeTarget.Read(folder) != null; }
        catch (IOException) { return false; }
        catch (InvalidDataException) { return false; }
    }

    public static void Check(string folder)
    {
        var row = PracticeTarget.Read(folder);
        var actor = (Dictionary<string,object>)row["actor"];
        var player = (Dictionary<string,object>)row["selected_player"];
        var server = (Dictionary<string,object>)row["server"];
        int sent = 0, rejected = 0;
        using (var first = new Form())
        using (var second = new Form())
        using (var owner = Process.GetCurrentProcess())
        {
            using (var worker = PracticeTarget.Pin(player, "worker", owner.ProcessName))
                Require(worker.Id == owner.Id, "Unexpected worker.");
            object birth = player["worker_created"];
            player["worker_created"] = "1";
            try
            {
                using (PracticeTarget.Pin(player, "worker", owner.ProcessName)) { }
                throw new Exception("Stale process lifetime was accepted.");
            }
            catch (InvalidOperationException) { }
            player["worker_created"] = birth;
            IntPtr selected = first.Handle, other = second.Handle;
            uint pid, otherPid;
            uint tid = PracticeTarget.GetWindowThreadProcessId(selected, out pid);
            Require(selected != other && tid != 0 && pid == (uint)owner.Id &&
                PracticeTarget.GetWindowThreadProcessId(other, out otherPid) == tid && otherPid == pid,
                "The windows must share one real process and thread.");
            // The console process is headless. Supply the actual hidden fixture HWND here.
            player["client_window"] = selected.ToInt64().ToString();
            string expected = PracticeTarget.Describe(row);
            Require(expected.Length == 130 && player["client_pid"].ToString() == pid.ToString(),
                    "Expected the locally witnessed private selection.");
            Func<IntPtr> current = () => selected;
            Func<bool> session = () => Same(row, expected);
            Action<IntPtr,Func<IntPtr>,Func<bool>> dispatch = (observed, foreground, read) => {
                if (PracticeTarget.Check(selected, tid, pid, observed, foreground, read)) sent++;
                else rejected++;
            };
            dispatch(selected, current, session);
            Require(sent == 1, "The original selection was refused.");
            dispatch(other, current, session);
            dispatch(selected, () => other, session);
            IntPtr active = selected;
            dispatch(selected, () => active, () => { active = other; return session(); });
            Require(rejected == 3, "The inactive, replaced or switched window was accepted.");
            Require(!PracticeTarget.Matches(selected, tid + 1, pid, selected, selected) &&
                    !PracticeTarget.Matches(selected, tid, pid + 1, selected, selected),
                    "A different thread or process was accepted.");

            Action<Dictionary<string,object>,string,object> change = (part,key,replacement) => {
                object original = part[key];
                part[key] = replacement;
                int before = rejected;
                dispatch(selected, current, session);
                Require(rejected == before + 1, "Accepted changed " + key);
                part[key] = original;
            };
            change(row, "state", "unresponsive");
            change(row, "configured_endpoint", "192.0.2.1:27164");
            change(row, "session", Guid.NewGuid().ToString("N"));
            change(actor, "actor_session", Guid.NewGuid().ToString("N"));
            change(actor, "observed_utc", DateTime.UtcNow.AddSeconds(-10).ToString("o"));
            change(actor, "observed_utc", DateTime.UtcNow.AddMinutes(1).ToString("o"));
            change(actor, "pilot_link", "disconnected");
            change(actor, "pilot_mode", "active");
            change(actor, "pilot_mode", "pending");
            change(actor, "host_team", "spectator");
            change(actor, "host_team", "ct");
            change(actor, "host_life", "5");
            change(actor, "host_userid", "18");
            change(actor, "host_port", "0");
            change(server, "server_pid", 9);
            change(server, "server_created", 1L);
            change(server, "startup_stage", "starting");
            change(server, "endpoint", "127.0.0.1:27165");
            change(player, "id", Guid.NewGuid().ToString("N"));
            change(player, "mode", "disconnected");
            change(player, "written", DateTime.UtcNow.AddMinutes(1).ToString("o"));
            foreach (string key in new[] {"studio_created","worker_created","client_created","client_window","client_port"})
                change(player, key, "1");
            actor["observed_utc"] = DateTime.UtcNow.ToString("o");
            dispatch(selected, current, session);
            Require(sent == 2, "A fresh heartbeat invalidated a stable selection.");
            first.Dispose();
            dispatch(selected, current, session);
            Require(sent == 2, "Granted dispatch after window disposal.");
        }
        Console.WriteLine("PASS: {0} inert grants, {1} refusals, distinct thread and process mismatches rejected.",sent,rejected);
    }
}
