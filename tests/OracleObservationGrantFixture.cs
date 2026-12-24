using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Threading;
using ReflexCore.Studio;
using ReflexCore.Vision;
using Grant = ReflexCore.Studio.OracleObservationGrant;
using Wire = ReflexCore.Bridge.OracleObservationProtocol;

// Compiles the exact production core and VisionFrameInfo/Source definitions.
// This fixture has no Windows APIs, real windows, pixels, MCP or input.
static class OracleObservationGrantFixture
{
    static readonly Guid Client = Guid.Parse("11111111-1111-1111-1111-111111111111");
    static readonly Guid Stranger = Guid.Parse("22222222-2222-2222-2222-222222222222");
    const long Ms = 10000, Fresh = Grant.FreshMilliseconds * Ms, Life = Grant.GrantMilliseconds * Ms;
    static int checks;

    static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
        ++checks;
    }

    sealed class Sample
    {
        internal readonly VisionWindowSource Source = new VisionWindowSource(123, new IntPtr(456), 789, "PRIVATE_CANARY_TITLE_PATH");
        internal readonly object Session = new object(), Capture = new object();
        internal long Now = Math.Max(1, VisionFrameInfo.Now100ns() - 60 * 1000 * Ms);
        internal long Stamp;
        internal Sample() { Stamp = Now; }
        internal Grant.Candidate Candidate(long? stamp = null, long seq = 10, long generation = 2,
            int width = 960, int height = 540, int clientWidth = 1920, int clientHeight = 1080,
            VisionWindowSource source = null, object session = null, object capture = null)
        {
            return new Grant.Candidate(source ?? Source, session ?? Session,
                new VisionFrameInfo(width, height, seq, generation, stamp ?? Stamp, capture ?? Capture), clientWidth, clientHeight);
        }
        internal Grant Issue(Func<Grant.Candidate, bool> verify = null)
        {
            Check(Grant.TryIssue(Client, Candidate(), verify ?? (_ => true), () => Now, out var grant), "issue valid local fixture");
            Check(grant.Ticket != Guid.Empty && grant.Ticket != Client, "opaque local ticket");
            return grant;
        }
        internal object Read(Grant grant, Grant.Candidate candidate, Func<Grant.Candidate, bool> verify = null)
        {
            Check(grant.TryRead(Client, grant.Ticket, candidate, verify ?? (_ => true), out var packet), "read valid local fixture");
            Check(packet != null && !grant.Available, "one grant produces one private reply");
            Check(Wire.TryDecodeReply("OW1 " + packet, new Wire.Request(Client, grant.Ticket), 0, 0, 1000, out var result),
                "producer and consumer agree on the wire and the public projection");
            return result;
        }
        internal void Deny(Grant grant, Grant.Candidate candidate, Func<Grant.Candidate, bool> verify = null)
        {
            Check(!grant.TryRead(Client, grant.Ticket, candidate, verify ?? (_ => true), out var packet) && packet == null,
                "denial contains no observation");
        }
    }

    static JsonElement Json(object packet) => JsonSerializer.SerializeToElement(packet);

    static void IdentityAndPrivacy()
    {
        var f = new Sample(); var grant = f.Issue(); int verifier = 0;
        bool Verify(Grant.Candidate _) { ++verifier; return true; }
        Check(!grant.TryRead(Stranger, grant.Ticket, f.Candidate(), Verify, out var foreign) && foreign == null, "foreign connection");
        Check(!grant.TryRead(Client, Stranger, f.Candidate(), Verify, out var wrong) && wrong == null, "wrong ticket");
        Check(!grant.TryRead(Client, Guid.Empty, f.Candidate(), Verify, out var empty) && empty == null, "empty ticket");
        var deniedOnThread = false;
        var other = new Thread(() => deniedOnThread = !grant.TryRead(Client, grant.Ticket, f.Candidate(), Verify, out var p) && p == null);
        other.Start(); other.Join();
        Check(deniedOnThread && verifier == 0, "wrong thread and identity do not claim or inspect frame");
        ++f.Now; // A fractional millisecond rounds up, never down.
        var cloneSource = new VisionWindowSource(123, new IntPtr(456), 789, "PRIVATE_SECOND_CANARY");
        var selected = f.Candidate(source: cloneSource);
        var json = Json(f.Read(grant, selected, current => {
            Check(ReferenceEquals(current.Frame, selected.Frame) && ReferenceEquals(current.Session, selected.Session),
                "verifier receives the exact supplied candidate");
            return Verify(current);
        }));
        Check(verifier == 1, "one live verifier call");
        var fields = json.EnumerateObject().Select(p => p.Name).OrderBy(n => n).ToArray();
        var expected = new[] {"schema", "status", "observation_id", "generation", "sequence", "width", "height",
            "age_ms", "freshness_limit_ms", "execution_authority"}.OrderBy(n => n).ToArray();
        Check(fields.SequenceEqual(expected), "strict structural field allowlist");
        Check(json.GetProperty("schema").GetString() == "reflexcore.oracle.observation.v1" &&
            json.GetProperty("status").GetString() == "fresh_displayed", "explicit displayed observation schema/status");
        string id = json.GetProperty("observation_id").GetString();
        Check(Guid.TryParseExact(id, "N", out var observed) && observed != Guid.Empty && id == observed.ToString("N") &&
            observed != grant.Ticket && observed != Client, "non-authorizing observation identity");
        Check(json.GetProperty("generation").GetInt64() == 2 && json.GetProperty("sequence").GetInt64() == 10 &&
            json.GetProperty("width").GetInt32() == 960 && json.GetProperty("height").GetInt32() == 540, "existing frame metadata only");
        Check(json.GetProperty("age_ms").GetInt32() == 1 && json.GetProperty("freshness_limit_ms").GetInt32() == 650 &&
            !json.GetProperty("execution_authority").GetBoolean(), "conservative age and no execution authority");
        string text = json.GetRawText();
        Check(System.Text.Encoding.UTF8.GetByteCount(text) <= 512, "bounded packet bytes");
        Check(!text.Contains("PRIVATE_") && !text.Contains(grant.Ticket.ToString("N")) && !text.Contains(Client.ToString("N")), "no private canaries or authorization material");
        f.Deny(grant, f.Candidate(stamp: f.Now, seq: 11), Verify);
        Check(verifier == 1, "consumed grant cannot inspect or produce newer observation");
    }

    static void Boundaries()
    {
        var f = new Sample(); var grant = f.Issue(); f.Now += Fresh;
        Check(Json(f.Read(grant, f.Candidate())).GetProperty("age_ms").GetInt32() == 650, "650ms inclusive");
        f = new Sample(); grant = f.Issue(); f.Now += Fresh + 1; f.Deny(grant, f.Candidate());
        f = new Sample(); grant = f.Issue(); f.Now += Fresh; f.Deny(grant, f.Candidate(), _ => { ++f.Now; return true; });
        f = new Sample(); grant = f.Issue(); f.Now += Life - 1;
        f.Read(grant, f.Candidate(stamp: f.Now, seq: 11));
        f = new Sample(); grant = f.Issue(); f.Now += Life;
        f.Deny(grant, f.Candidate(stamp: f.Now, seq: 11));
        f = new Sample(); grant = f.Issue(); --f.Now; f.Deny(grant, f.Candidate());
        f.Now = f.Stamp + 1; f.Deny(grant, f.Candidate()); // no reversal revival
        f = new Sample(); grant = f.Issue(); f.Now += 2;
        f.Deny(grant, f.Candidate(), _ => { --f.Now; return true; });
        f = new Sample(); grant = f.Issue(); f.Now = long.MaxValue;
        f.Deny(grant, f.Candidate(stamp: long.MaxValue, seq: 11));
        f = new Sample(); grant = f.Issue(); f.Now += 1;
        f.Deny(grant, f.Candidate(stamp: f.Now + 1, seq: 11));
        f = new Sample(); f.Now += Fresh + 1;
        Check(!Grant.TryIssue(Client, f.Candidate(), _ => true, () => f.Now, out var no) && no == null, "stale at issue");
        f = new Sample(); f.Now += Fresh;
        Check(!Grant.TryIssue(Client, f.Candidate(), _ => { ++f.Now; return true; }, () => f.Now, out no) && no == null, "issue crossed age boundary");
        f = new Sample();
        Check(!Grant.TryIssue(Client, f.Candidate(), _ => true, () => 0, out no) && no == null, "unavailable clock");
        Check(!Grant.TryIssue(Client, f.Candidate(), _ => true, () => long.MinValue, out no) && no == null, "negative clock");
        Check(!Grant.TryIssue(Client, f.Candidate(), _ => true, () => f.Now - 1, out no) && no == null, "future sample");
        Check(!Grant.TryIssue(Guid.Empty, f.Candidate(), _ => true, () => f.Now, out no) && no == null, "no connection identity");
    }

    static void ReplacedSourceAndMalformedFrames()
    {
        var cases = new Func<Sample, Grant.Candidate>[] {
            f => f.Candidate(source: new VisionWindowSource(124, new IntPtr(456), 789, "same label")),
            f => f.Candidate(source: new VisionWindowSource(123, new IntPtr(457), 789, "same label")),
            f => f.Candidate(source: new VisionWindowSource(123, new IntPtr(456), 790, "same label")),
            f => f.Candidate(session: new object()), f => f.Candidate(capture: new object()),
            f => f.Candidate(generation: 3), f => f.Candidate(generation: 1), f => f.Candidate(seq: 9),
            f => f.Candidate(stamp: f.Stamp + 1), f => f.Candidate(seq: 11),
            f => f.Candidate(seq: 11, stamp: f.Stamp - 1),
            f => f.Candidate(width: 800, height: 600, clientWidth: 800, clientHeight: 600),
            f => f.Candidate(clientWidth: 1919), // identical output dimensions, changed source geometry
            f => f.Candidate(width: 959), f => f.Candidate(height: 541), f => f.Candidate(stamp: 0),
            f => f.Candidate(stamp: -1), f => f.Candidate(seq: 0), f => f.Candidate(generation: 0),
            f => f.Candidate(seq: long.MaxValue), f => f.Candidate(generation: long.MaxValue),
            f => f.Candidate(width: 0), f => f.Candidate(height: 2161), f => f.Candidate(width: 961),
            f => f.Candidate(clientWidth: 0), f => f.Candidate(clientHeight: -1),
            f => new Grant.Candidate(f.Source, f.Session, null, 1920, 1080),
            f => new Grant.Candidate(f.Source, null, f.Candidate().Frame, 1920, 1080),
            f => new Grant.Candidate(null, f.Session, f.Candidate().Frame, 1920, 1080),
            f => new Grant.Candidate(f.Source, f.Session, new VisionFrameInfo(960, 540, 10, 2, f.Stamp), 1920, 1080),
        };
        foreach (var make in cases)
        {
            var f = new Sample(); var grant = f.Issue(); f.Now += 2; int verifier = 0;
            f.Deny(grant, make(f), _ => { ++verifier; return true; });
            Check(verifier == 0, "malformed or replaced source rejected before local verifier");
            f.Deny(grant, f.Candidate()); // the exact attempted grant does not revive
        }
        // Fit formula is the existing Oracle floor-ratio, not a second scaler.
        var odd = new Sample(); var candidate = odd.Candidate(width: 960, height: 540, clientWidth: 1919, clientHeight: 1080);
        Check(Grant.TryIssue(Client, candidate, _ => true, () => odd.Now, out var fit), "odd size exact integer fit");
        odd.Read(fit, candidate);
        var small = new Sample(); candidate = small.Candidate(width: 321, height: 123, clientWidth: 321, clientHeight: 123);
        Check(Grant.TryIssue(Client, candidate, _ => true, () => small.Now, out fit), "no scale smaller than limit");
        small.Read(fit, candidate);
        var edge = new Sample(); candidate = edge.Candidate(width: 1, height: 1, clientWidth: 1, clientHeight: 1,
            generation: 9007199254740991L, seq: 9007199254740991L);
        Check(Grant.TryIssue(Client, candidate, _ => true, () => edge.Now, out fit), "exact safe JSON integer and one pixel boundary");
        edge.Read(fit, candidate);
        candidate = edge.Candidate(seq: 9007199254740992L);
        Check(!Grant.TryIssue(Client, candidate, _ => true, () => edge.Now, out fit) && fit == null, "beyond exact JSON integer");
        var gap = new Sample(); var coalesced = gap.Issue(); gap.Now += 5;
        Check(Json(gap.Read(coalesced, gap.Candidate(stamp: gap.Now, seq: 21))).GetProperty("sequence").GetInt64() == 21,
            "coalesced sequence gap with original newer timestamp");
        int issueVerifierCalls = 0;
        Check(!Grant.TryIssue(Client, default, _ => { ++issueVerifierCalls; return true; }, () => edge.Now, out fit) && fit == null && issueVerifierCalls == 0,
            "invalid issue rejects before verifier");
    }

    static void RevocationAndLocalEligibility()
    {
        var f = new Sample(); var grant = f.Issue(); grant.Revoke(); f.Deny(grant, f.Candidate());
        f = new Sample(); grant = f.Issue(); f.Deny(grant, f.Candidate(), _ => { grant.Revoke(); return true; });
        f = new Sample(); grant = f.Issue(); var revoked = new Thread(grant.Revoke); revoked.Start(); revoked.Join(); f.Deny(grant, f.Candidate());
        f = new Sample(); grant = f.Issue(); f.Deny(grant, f.Candidate(), _ => false); f.Deny(grant, f.Candidate());
        f = new Sample(); grant = f.Issue(); f.Deny(grant, f.Candidate(), _ => throw new IOException("PRIVATE_CANARY_ERROR"));
        f = new Sample(); grant = f.Issue(); f.Deny(grant, f.Candidate(), _ => throw new OperationCanceledException()); f.Deny(grant, f.Candidate());
        f = new Sample(); grant = f.Issue(); f.Read(grant, f.Candidate(), _ => {
            Check(!grant.TryRead(Client, grant.Ticket, f.Candidate(), _ => true, out var p) && p == null,
                "re-entrant read cannot consume twice"); return true; });
        f = new Sample(); Check(!Grant.TryIssue(Client, f.Candidate(), _ => false, () => f.Now, out var no) && no == null, "no local eligibility at issue");
        Check(!Grant.TryIssue(Client, f.Candidate(), null, () => f.Now, out no) && no == null, "no verifier");
        Check(!Grant.TryIssue(Client, f.Candidate(), _ => throw new InvalidOperationException(), () => f.Now, out no) && no == null, "failed verifier");
        Check(!Grant.TryIssue(Client, f.Candidate(), _ => throw new OperationCanceledException(), () => f.Now, out no) && no == null, "cancelled verifier at issue");
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static Grant CollectibleSession(out WeakReference weak)
    {
        var source = new VisionWindowSource(1, new IntPtr(2), 3, "owned fixture");
        var session = new object();
        long now = Math.Max(1L, VisionFrameInfo.Now100ns());
        var frame = new VisionFrameInfo(10, 10, 1, 1, now, new object());
        weak = new WeakReference(session);
        Check(Grant.TryIssue(Client, new Grant.Candidate(source, session, frame, 10, 10),
            _ => true, () => now, out var grant), "issue collectible session");
        return grant;
    }

    static void NoSessionRetention()
    {
        var grant = CollectibleSession(out var weak);
        GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect();
        Check(!weak.IsAlive, "grant must not root a disposed preview's capture buffer owner");
        GC.KeepAlive(grant);
    }

    static int Main()
    {
        IdentityAndPrivacy(); Boundaries(); ReplacedSourceAndMalformedFrames(); RevocationAndLocalEligibility(); NoSessionRetention();
        Console.WriteLine("PASS Oracle observation grant: " + checks + " checks; synthetic metadata only");
        return 0;
    }
}
