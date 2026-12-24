// A disposable console owner for the real Studio pipe and practice transaction.
// No profile, Desktop interaction, capture, game or real user-data directory.
using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Threading;

static class PracticeBridgeFixture
{
    const BindingFlags Methods = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;
    const string Profile = "1234567890ABCDEF12345678";
    static Assembly studio;
    static object owner, run, contract;
    static string id;
    static object probe;
    static int probeEffects;
    static Action ensureProbeListener;
    static CancellationTokenSource probeLifetime;
    static Task probeListener;
    static bool dropProbeReply;
    static string observationClient, observationTicket;
    static int observationCount;

    // Inert transport peer. The exact grant/codec pair is exercised separately
    // using synthetic frame timestamps. No capture is started by this fixture.
    static string Observe(string line)
    {
        if (observationTicket == null || line != "OW1 " + observationClient + " read " + observationTicket)
            return "unavailable";
        ++observationCount;
        var reply = "fresh_displayed " + observationClient + " " + observationTicket + " " +
            Guid.NewGuid().ToString("N") + " 2 17 960 540 8 end";
        observationTicket = null;
        return reply;
    }
    static int dispatched;
    static int clicks;
    static object session;
    static Guid command;

    static void Press(string button, Guid ticket)
    {
        clicks++;
        command = ticket;
        if (button == "scan_only") return;
        var ui = Dispatcher.CurrentDispatcher;
        var current = session;
        Task.Delay(150).ContinueWith(t => ui.Invoke(new Action(() => Call(current, "Finish", ticket,
            button == "b1" ? "invoked" : "done", button == "b1" ? "effect_unknown" : "home_restored"))));
    }

    static object NewControl(bool desktop)
    {
        return Resolve("StudioControl").GetConstructors(Methods)[0].Invoke(new object[] {
            desktop ? "desktop" : "game", desktop ? new[]{"b1=VGVzdCBhZ2Fpbg=="} : new[]{"reload_game", "scan_only"},
            new Action<string, Guid>(Press), new Action(() => Call(session, "Finish", command, "stopped", "check_target")) });
    }
    static bool ready = true;
    static Type Resolve(string name) { return studio.GetType("ReflexCore.Studio." + name, true); }
    static object Call(object target, string method, params object[] args)
    {
        return target.GetType().GetMethod(method, Methods).Invoke(target, args);
    }

    static void ReceiveEvent(string fields)
    {
        var update = Call(contract, "Read", "GX1 " + id + " " + fields);
        if (update == null) return;
        update.GetType().GetField("Profile", Methods).SetValue(update, Profile);
        Call(run, fields == "done" ? "FinishReading" : "Observe", update);
    }

    static void Begin(object attempt)
    {
        if (run != null) throw new InvalidOperationException("Duplicate execution");
        run = attempt;
        dispatched++;
        id = ((Guid)run.GetType().GetField("Id", Methods).GetValue(run)).ToString("N");
        contract = Resolve("GameXContract").GetConstructors(Methods)[0].Invoke(
            new object[] { Enum.Parse(Resolve("GameXAction"), "Play"), id, 0 });
        ReceiveEvent("field 2");
    }

    static void Board(int pick)
    {
        ReceiveEvent("board 2 9 23 146000 0");
        for (int i = 0; i < 16; i++)
            ReceiveEvent("row " + i + " 128 16 7 " + (i == 6 ? pick : 0));
    }

    static string Handle(string line)
    {
        try
        {
            return (string)Call(owner, "Receive", line, new Func<bool>(() => ready), new Action<object>(Begin));
        }
        catch (TargetInvocationException ex)
        {
            if (ex.GetBaseException() is InvalidDataException) return "unresolved";
            throw;
        }
    }

    // This local-only grant is armed from the fixture's stdin, not through MCP.
    // The effect is an owned receipt file; no window, provider, input or game exists.
    static void ArmProbe(bool failAfterEffect, bool dropReply)
    {
        if (probe != null || (probeListener != null && !probeListener.IsCompleted))
            throw new InvalidOperationException("Revoke and drain previous grant first");
        if (probeLifetime != null) probeLifetime.Dispose();
        dropProbeReply = dropReply;
        Action effect = () =>
        {
            probeEffects++;
            File.AppendAllText("probe-effects", "probe\n");
            if (failAfterEffect) throw new InvalidOperationException("Synthetic failure after the effect");
        };
        probe = Resolve("StudioProbe").GetConstructors(Methods)[0].Invoke(
            new object[] { effect, null });
        ensureProbeListener();
    }

    static void RevokeProbe()
    {
        if (probe != null) Call(probe, "Close");
        probe = null;
        if (probeLifetime != null) probeLifetime.Cancel();
    }

    static string Control(string name)
    {
        if (name.StartsWith("frame-arm ", StringComparison.Ordinal))
        {
            observationClient = Guid.ParseExact(name.Substring(10), "N").ToString("N");
            return observationTicket = Guid.NewGuid().ToString("N");
        }
        if (name == "frame-count") return observationCount.ToString();
        if (name == "clicks") return clicks.ToString();
        if (name == "desktop") { Call(session, "Close"); session = NewControl(true); return "ok"; }
        if (name == "revoke") { Call(session, "Close"); return "ok"; }
        if (name == "probe-arm" || name == "probe-arm-failure" || name == "probe-arm-drop")
        {
            ArmProbe(name == "probe-arm-failure", name == "probe-arm-drop");
            return "armed";
        }
        if (name == "probe-count") return probeEffects.ToString();
        if (name == "probe-idle") return probeListener == null || probeListener.IsCompleted ? "yes" : "no";
        if (name == "probe-revoke") { RevokeProbe(); return "revoked"; }
        if (name == "arm") return ((Guid)Call(owner, "Arm", 0, Profile, 1u)).ToString("N");
        if (name == "starts") return dispatched.ToString();
        if (name == "invalidate") { ready = false; return "invalidated"; }
        if (name == "restore") { ready = true; return "restored"; }
        if (name == "stop") { Call(owner, "Cancel"); return "ok"; }
        if (name == "deactivate") { Call(owner, "RequireReview"); return "review"; }
        if (name == "confirm") { Begin(Call(owner, "Confirm", 2u)); return "accepted"; }
        if (name == "gui")
        {
            try { Call(owner, "Begin", Enum.Parse(Resolve("GameXAction"), "Play"), 0, true, Profile, 1u); }
            catch (TargetInvocationException ex)
            {
                if (ex.GetBaseException() is InvalidOperationException) return "busy";
                throw;
            }
            return "started";
        }
        var stop = (CancellationTokenSource)run.GetType().GetField("Stop", Methods).GetValue(run);
        if (stop.IsCancellationRequested)
        {
            Call(owner, "Settle", run, 5);
            run = null;
            return "cancelled";
        }
        if (name != "effect" && name != "finish" && name != "loss") throw new InvalidDataException();
        Board(0);
        ReceiveEvent("routes 310 290 312");
        ReceiveEvent("thinking");
        ReceiveEvent("ranked 3 0 1 0 0 1 0");
        Board(7);
        ReceiveEvent("executing");
        ReceiveEvent("wave 1 10");
        File.AppendAllText("effects", id + "\n");
        ReceiveEvent("applied 5");
        if (name == "effect") return "sent";
        ReceiveEvent("ended 7");
        ReceiveEvent(name == "loss" ? "defeat 0 28" : "score 3 100");
        ReceiveEvent("done");
        Call(owner, "Settle", run, 0);
        run = null;
        return "settled";
    }

    [STAThread]
    static void Main(string[] args)
    {
        string folder = Path.GetFullPath(".");
        if (!File.Exists("fixture.owned")) throw new InvalidOperationException();
        studio = Assembly.LoadFrom(args[0]);
        owner = Resolve("PracticeOwner").GetConstructors(Methods)[0].Invoke(new object[] { folder });
        var dispatcher = Dispatcher.CurrentDispatcher;
        SynchronizationContext.SetSynchronizationContext(new DispatcherSynchronizationContext(dispatcher));
        var generation = Guid.NewGuid().ToString("N");
        var process = Process.GetCurrentProcess();
        File.WriteAllText(@"data\bridge\supervisor-Studio.txt", "reflexcore.supervisor.v1 " + process.Id +
            " " + process.StartTime.ToUniversalTime().Ticks + " " + generation);
        using (var lifetime = new CancellationTokenSource())
        {
            var serve = Resolve("StudioWindow").GetMethod("ServePractice", BindingFlags.Static | BindingFlags.NonPublic);
            var task = (Task)serve.Invoke(null, new object[] { generation, new Func<bool>(() => true),
                new Func<string, string>(Handle), lifetime.Token });
            if (task.IsFaulted) throw task.Exception;
            session = NewControl(false);
            var shareListener = Resolve("StudioWindow").GetMethod("ServeControl", BindingFlags.Static | BindingFlags.NonPublic);
            var active = (Task)shareListener.Invoke(null, new object[] { generation, new Func<bool>(() => true),
                new Func<string, string>(line => (string)Call(session, "Receive", line)), lifetime.Token });
            if (active.IsFaulted) throw active.Exception;
            var read = Resolve("StudioWindow").GetMethod("ServeObservation", BindingFlags.Static | BindingFlags.NonPublic);
            var view = (Task)read.Invoke(null, new object[] { generation, new Func<bool>(() => true),
                new Func<string, string>(Observe), lifetime.Token });
            if (view.IsFaulted) throw view.Exception;
            ensureProbeListener = () =>
            {
                var expected = probe;
                probeLifetime = CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);
                var listen = Resolve("StudioWindow").GetMethod("ServeProbe", BindingFlags.Static | BindingFlags.NonPublic);
                probeListener = (Task)listen.Invoke(null, new object[] { generation, new Func<bool>(() => probe == expected),
                    new Func<string, string>(line =>
                    {
                        string result = (string)Call(expected, "Receive", line);
                        if (dropProbeReply && result.StartsWith("done ", StringComparison.Ordinal))
                        {
                            dropProbeReply = false;
                            // Simulate a lost response at the real pipe boundary,
                            // after the exact on-dispatcher operation consumed its grant.
                            throw new IOException("Fixture intentionally drops the accepted response");
                        }
                        return result;
                    }), probeLifetime.Token });
                if (probeListener.IsFaulted) throw probeListener.Exception;
            };
            Console.WriteLine(generation);
            var input = Task.Run(() =>
            {
                try
                {
                    // Windows PowerShell may prefix redirected stdin with the host's UTF-8 BOM.
                    // Console.ReadLine can expose it as part of the first command.
                    using (var commands = new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false, true), true))
                    {
                        for (string line; (line = commands.ReadLine()) != null;)
                        {
                            if (line == "exit") break;
                            dispatcher.Invoke(new Action(() => Console.WriteLine(Control(line))));
                        }
                    }
                }
                finally
                {
                    dispatcher.Invoke(new Action(() => { Call(owner, "Cancel"); RevokeProbe(); lifetime.Cancel(); dispatcher.InvokeShutdown(); }));
                }
            });
            Dispatcher.Run();
            input.GetAwaiter().GetResult();
        }
    }
}
