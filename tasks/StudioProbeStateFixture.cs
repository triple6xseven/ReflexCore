using System;
using ReflexCore.Studio;

// Compiles the exact production grant class with synthetic time and callbacks.
// No running Studio, browser, emulator, window handle, or input is needed.
static class StudioProbeStateFixture
{
    const string A = "abcdef1234567890abcdef1234567890";
    const string B = "abcdef1234567890abcdef1234567891";
    const string OtherTicket = "abcdef1234567890abcdef1234567892";
    static int checks;

    static void Check(bool condition, string title)
    {
        checks++;
        if (!condition) throw new InvalidOperationException(title);
    }

    static void Equal(string expected, string actual, string title)
    {
        Check(expected == actual, title + ": expected " + expected + ", got " + actual);
    }

    static string Request(StudioProbe probe, string client, string operation, string ticket)
    {
        return probe.Receive("SC1 " + client + " " + operation + " " + ticket);
    }

    static string Grant(StudioProbe probe, string client)
    {
        var fields = Request(probe, client, "read", "-").Split(' ');
        Guid id;
        Check(fields.Length == 2 && fields[0] == "ready" &&
            Guid.TryParseExact(fields[1], "N", out id) && id != Guid.Empty &&
            id.ToString("N") == fields[1], "canonical ready ticket");
        return fields[1];
    }

    public static void Main()
    {
        long now = 47000;
        int marks = 0;
        var probe = new StudioProbe(() => marks++, () => now);
        var t = Grant(probe, A);
        Equal("ready " + t, Request(probe, B, "read", "-"), "discovery does not take ownership");
        Check(!probe.Consumed && !probe.Expired && probe.SecondsLeft == 90, "initial lifetime");
        foreach (var malformed in new[] {
            null, "", "SC2 " + A + " read -", "SC1 " + A + " read - ",
            "SC1  " + A + " read -", "SC1 " + A + " read -\n", "SC1 " + A + " probe -",
            "SC1 " + A + " stop -", "SC1 " + A + " send_keys " + t,
            "SC1 " + A.ToUpperInvariant() + " read -", "SC1 " + new string('0', 32) + " read -",
            "SC1 " + A + " read " + new string('0', 32), new string('x', 129)
        }) Equal("invalid", probe.Receive(malformed), "malformed request");
        Equal("stale", Request(probe, A, "probe", OtherTicket), "wrong ticket");
        Equal("stale", Request(probe, A, "read", t), "offered ticket is not a receipt");
        Check(marks == 0 && !probe.Consumed, "invalid and stale requests never consume");
        now += 89999;
        Check(!probe.Expired && probe.SecondsLeft == 1, "just before 90 seconds");
        Equal("done " + t, Request(probe, A, "probe", t), "single mark");
        Check(probe.Consumed && marks == 1, "consumed once");
        Equal("done " + t, Request(probe, A, "probe", t), "lost reply duplicate");
        Equal("done " + t, Request(probe, A, "read", t), "read exact receipt");
        Equal("done " + t, Request(probe, A, "stop", t), "finished effect cannot be undone");
        Equal("stale", Request(probe, A, "read", "-"), "no new ticket or implicit receipt");
        Equal("stale", Request(probe, A, "probe", OtherTicket), "no second ticket accepted");
        Equal("busy", Request(probe, B, "read", "-"), "wrong client cannot discover receipt");
        Equal("busy", Request(probe, B, "probe", t), "wrong client cannot replay");
        Equal("busy", Request(probe, B, "stop", t), "wrong client cannot cancel");
        Equal("busy", Request(probe, B, "read", t), "wrong client cannot read receipt");
        Check(marks == 1, "all replays preserved one mark");
        now++;
        Check(probe.Expired && probe.SecondsLeft == 0, "90-second boundary");
        Equal("expired", Request(probe, A, "read", t), "terminal receipt expires");
        now -= 500;
        Equal("expired", Request(probe, A, "read", t), "expired session never revives");

        var unused = new StudioProbe(() => marks++, () => now);
        string old = Grant(unused, A);
        now += 90000;
        Equal("expired", Request(unused, A, "probe", old), "undispatched ticket expires");
        Check(!unused.Consumed && marks == 1, "expired ticket has no effects");

        var halted = new StudioProbe(() => marks++, () => now);
        var stopTicket = Grant(halted, A);
        Equal("stopped " + stopTicket, Request(halted, B, "stop", stopTicket), "stop consumes offered grant");
        Equal("busy", Request(halted, A, "probe", stopTicket), "stop's owner is protected");
        Equal("stopped " + stopTicket, Request(halted, B, "probe", stopTicket), "no start after stop");
        Equal("stopped " + stopTicket, Request(halted, B, "stop", stopTicket), "duplicate stop");
        Equal("stopped " + stopTicket, Request(halted, B, "read", stopTicket), "stop receipt");
        Check(halted.Consumed && marks == 1, "stop before probe causes zero marks");
        halted.Close();
        halted.Close();
        Equal("expired", Request(halted, B, "stop", stopTicket), "revoked owner cannot use receipt");

        var revoked = new StudioProbe(() => marks++, () => now);
        var revokedTicket = Grant(revoked, A);
        revoked.Close();
        Equal("expired", Request(revoked, A, "probe", revokedTicket), "revocation before dispatch");
        Equal("expired", Request(revoked, A, "read", "-"), "revocation prevents discovery");
        Check(!revoked.Consumed && marks == 1, "revocation has no effects");

        int failed = 0;
        foreach (bool markBeforeFailure in new[] { false, true })
        {
            var broken = new StudioProbe(() =>
            {
                failed++;
                if (markBeforeFailure) marks++;
                throw new InvalidOperationException("synthetic effect failure");
            }, () => now);
            var u = Grant(broken, A);
            Equal("unconfirmed " + u, Request(broken, A, "probe", u), "failed effect outcome uncertain");
            Equal("unconfirmed " + u, Request(broken, A, "probe", u), "uncertain outcome cannot retry");
            Equal("unconfirmed " + u, Request(broken, A, "read", u), "uncertainty receipt");
            Equal("unconfirmed " + u, Request(broken, A, "stop", u), "stop cannot imply non-delivery");
            Equal("stale", Request(broken, A, "read", "-"), "uncertainty cannot grant new ticket");
        }
        Check(failed == 2 && marks == 2, "each failure attempted only once");

        StudioProbe reentrant = null;
        string r = null;
        reentrant = new StudioProbe(() =>
        {
            Equal("busy", Request(reentrant, A, "probe", r), "nested replay during dispatch");
            Equal("busy", Request(reentrant, A, "read", r), "nested read cannot announce completion");
            marks++;
        }, () => now);
        r = Grant(reentrant, A);
        Equal("done " + r, Request(reentrant, A, "probe", r), "reentrant callback returns one receipt");
        Check(marks == 3, "reentrant replay dispatched once");

        var fresh = new StudioProbe(() => marks++, () => now);
        var freshTicket = Grant(fresh, A);
        Check(freshTicket != revokedTicket, "new local grant uses a different ticket");
        Equal("stale", Request(fresh, A, "probe", revokedTicket), "old ticket cannot cross grants");
        Equal("done " + freshTicket, Request(fresh, A, "probe", freshTicket), "new local grant is independent");
        Check(marks == 4, "fresh grant adds one mark");

        var reversedClock = new StudioProbe(() => marks++, () => now);
        var c = Grant(reversedClock, A);
        now += 10;
        Check(!reversedClock.Expired, "monotonic clock before rollback");
        now--;
        Equal("expired", Request(reversedClock, A, "probe", c), "clock reversal after an observed sample fails closed");
        now++;
        Equal("expired", Request(reversedClock, A, "probe", c), "clock recovery does not reopen session");
        Check(marks == 4, "clock reversal never dispatches");

        int clockCalls = 0;
        var edge = new StudioProbe(() => marks++, () => ++clockCalls <= 3 ? 0L : 90000L);
        var edgeTicket = Grant(edge, A);
        Equal("expired", Request(edge, A, "probe", edgeTicket), "deadline crossed before dispatch");
        Check(!edge.Consumed && marks == 4, "dispatch guard respects deadline");

        Console.WriteLine("PASS: " + checks + " pure Studio probe state checks.");
    }
}
