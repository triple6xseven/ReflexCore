using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;

namespace ReflexCore.Studio;

// Both callers enter on Studio's dispatcher. The requester never owns the
// worker, the stop token, the outcome verifier or the lifetime of a run.
internal sealed class PracticeRun : IDisposable
{
    internal readonly Guid Id;
    internal readonly GameXAction Action;
    internal readonly int Choice;
    internal readonly bool Native;
    internal readonly bool Bridge;
    internal readonly string Profile;
    internal readonly uint InputMark;
    internal readonly CancellationTokenSource Stop = new();
    internal readonly Stopwatch Clock = Stopwatch.StartNew();
    internal readonly PracticeIntent Intent;
    internal readonly PracticeAttempt Attempt;
    internal PracticeRecord Reading { get; private set; }

    internal PracticeRun(Guid id, GameXAction action, int choice, bool native, string profile, uint mark, bool bridge)
    {
        Id = id;
        Action = action;
        Choice = choice;
        Native = native;
        Bridge = bridge;
        Profile = profile;
        InputMark = mark;
        if (action != GameXAction.Play) return;
        Intent = new PracticeIntent { Run = id, Utc = DateTime.UtcNow, Bridge = bridge, Native = native,
            Choice = choice, Profile = profile };
        Attempt = new PracticeAttempt { Run = id, Utc = Intent.Utc, Exercise = choice, NativeOnly = native };
        Stop.CancelAfter(TimeSpan.FromMinutes(7));
    }

    internal void Observe(GameXUpdate update)
    {
        Stop.Token.ThrowIfCancellationRequested();
        Attempt?.Observe(update);
        Intent?.Observe(update, (int)Clock.ElapsedMilliseconds);
        if (update.Kind == "progress") Reading = Score(update, PracticeRecord.Evidence.Reading);
    }

    PracticeRecord Score(GameXUpdate update, PracticeRecord.Evidence evidence) => new()
    {
        Run = Id, Utc = DateTime.UtcNow, Exercise = update.Exercise, Kind = evidence,
        Stars = update.Numbers[0], Damage = update.Numbers[1]
    };

    // Only the validated GX1 terminal (including a zero-star loss) can replace a live reading.
    internal void FinishReading(GameXUpdate terminal)
    {
        Stop.Token.ThrowIfCancellationRequested();
        if (terminal.Kind != "done" || terminal.Numbers.Length != 2 || Reading?.Kind == PracticeRecord.Evidence.Final ||
            Action is not (GameXAction.Play or GameXAction.Check)) throw new InvalidDataException();
        Reading = Score(terminal, PracticeRecord.Evidence.Final);
    }

    public void Dispose() => Stop.Dispose();
}

internal sealed class PracticeOwner
{
    readonly string requests, attempts, scores;
    readonly Stopwatch lifetime = new();
    internal PracticeRun Active { get; private set; }
    internal Guid Ticket { get; private set; }
    internal int Selection { get; private set; }
    internal bool Armed => Ticket != Guid.Empty;
    internal bool Pending { get; private set; }
    internal bool ReviewRequired { get; private set; }
    internal int SecondsLeft => Armed ? Math.Max(0, 90 - (int)lifetime.Elapsed.TotalSeconds) : 0;
    string profile;
    uint mark;

    internal PracticeOwner(string folder)
    {
        requests = Path.Combine(folder, "practice-requests.v1");
        attempts = Path.Combine(folder, "practice-attempts.v1");
        scores = Path.Combine(folder, "practice-results.v1");
    }

    internal Guid Arm(int choice, string verifiedProfile, uint inputMark)
    {
        if (Active != null || Armed || choice is < 0 or > 2 || string.IsNullOrEmpty(verifiedProfile))
            throw new InvalidOperationException();
        Selection = choice;
        profile = verifiedProfile;
        mark = inputMark;
        lifetime.Restart();
        return Ticket = Guid.NewGuid();
    }

    internal void RequireReview()
    {
        if (Armed) ReviewRequired = true;
    }

    internal bool Unchanged(uint inputMark) => mark == inputMark && !ReviewRequired;

    internal PracticeRun Confirm(uint inputMark)
    {
        if (!Armed || !Pending || SecondsLeft == 0 || Active != null) throw new InvalidOperationException();
        return AcceptTicket(inputMark);
    }

    PracticeRun AcceptTicket(uint inputMark)
    {
        var id = Ticket;
        var selected = profile;
        Revoke();
        return Accept(id, GameXAction.Play, Selection, true, selected, inputMark, true);
    }

    internal void Revoke()
    {
        Ticket = Guid.Empty;
        Pending = ReviewRequired = false;
        lifetime.Reset();
        profile = null;
    }

    internal void Cancel()
    {
        Revoke();
        if (Active == null || Active.Stop.IsCancellationRequested) return;
        if (Active.Intent != null) Active.Intent.Stop = "local";
        Active.Stop.Cancel();
    }

    internal PracticeRun Begin(GameXAction action, int choice, bool native, string verifiedProfile, uint inputMark)
    {
        if (Armed || Active != null) throw new InvalidOperationException();
        return Accept(Guid.NewGuid(), action, choice, native, verifiedProfile, inputMark, false);
    }

    internal PracticeRun BeginControl(Guid ticket, GameXAction action, int choice, string verifiedProfile, uint inputMark)
    {
        if (ticket == Guid.Empty || Armed || Active != null) throw new InvalidOperationException();
        return Accept(ticket, action, choice, true, verifiedProfile, inputMark, true);
    }

    PracticeRun Accept(Guid id, GameXAction action, int choice, bool native, string verifiedProfile, uint inputMark, bool bridge)
    {
        var run = new PracticeRun(id, action, choice, native, verifiedProfile, inputMark, bridge);
        try
        {
            if (run.Intent != null)
            {
                if (PracticeAttempt.Load(attempts).Any(r => r.Run == id) ||
                    PracticeRecord.Load(scores).Any(r => r.Run == id)) throw new InvalidDataException();
                run.Intent.Reserve(requests);
            }
            return Active = run;
        }
        catch { run.Dispose(); throw; }
    }

    internal void Settle(PracticeRun run, int issue)
    {
        if (Active == null || Active != run) throw new InvalidOperationException();
        try
        {
            bool stopped = run.Stop.IsCancellationRequested;
            if (run.Intent != null && run.Intent.Stop == "none")
                run.Intent.Stop = stopped ? "deadline" : issue == 5 ? "input_or_window" : "none";
            run.Attempt?.End(run.Reading, stopped, stopped ? 5 : issue, run.Clock.ElapsedMilliseconds);
            run.Reading?.Save(scores);
            if (run.Attempt == null) return;
            run.Attempt.Save(attempts);
            run.Intent.Seal(requests, run.Attempt);
        }
        finally { Active = null; run.Dispose(); }
    }

    // Only a freshly minted local ticket can start work, even after history
    // rolls over or Studio dies. Lookup and cancellation cannot grant input.
    internal string Receive(string line, Func<bool> ready, Action<PracticeRun> dispatch)
    {
        var p = line.Split(' ');
        if (p.Length != 4 || p[0] != "GXB1" || p[1] is not ("start" or "result" or "cancel") ||
            !Guid.TryParseExact(p[2], "N", out var id) || id == Guid.Empty || p[2] != id.ToString("N") ||
            (p[1] == "start" ? p[3] is not ("0" or "1" or "2") : p[3] != "-")) return "invalid";
        int choice = p[3][0] - '0';
        if (id == Ticket)
        {
            if (SecondsLeft == 0) { Revoke(); return "expired"; }
            if (p[1] == "cancel") { Revoke(); return "cancelled"; }
            if (p[1] == "result") return Pending ? "pending_approval" : "armed";
            if (Selection != choice) return "conflict";
            if (Active != null || !ready()) { Revoke(); return "unavailable"; }
            if (ReviewRequired)
            {
                Pending = true;
                return "pending_approval";
            }
            dispatch(AcceptTicket(mark));
            return "accepted";
        }
        if (Active?.Id == id && Active.Intent?.Bridge == true)
        {
            if (p[1] == "start" && !Active.Intent.Matches(choice)) return "conflict";
            if (p[1] == "cancel" && !Active.Stop.IsCancellationRequested)
            {
                Active.Intent.Stop = "bridge";
                Active.Stop.Cancel();
            }
            return Active.Stop.IsCancellationRequested ? "stopping" : "running";
        }
        var intent = PracticeIntent.Load(requests).Find(r => r.Run == id && r.Bridge);
        if (intent == null) return "unknown";
        if (p[1] == "start" && !intent.Matches(choice)) return "conflict";
        var row = PracticeAttempt.Load(attempts).Find(r => r.Run == id);
        if (!intent.Bound(row)) return "unresolved";
        if (p[1] == "cancel") return "settled";
        return FormattableString.Invariant(
            $"settled {(int)row.Result} {row.Exercise} {row.Source} {row.Confirmed} {row.Stars} {row.Damage} {row.ElapsedMs} {row.Failure} {intent.FirstMs} {intent.AppliedMs} {row.Candidates} {row.RankingUs} {intent.Entry} {intent.FieldMs} {intent.PlanMs} {intent.DispatchMs} {intent.Scrolls} {intent.Prior} {intent.Stop} {row.Reloads}");
    }
}
