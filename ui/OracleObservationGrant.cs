using System;
using System.ComponentModel;
using System.IO;
using System.Threading;
using ReflexCore.Vision;

namespace ReflexCore.Studio
{
    // Local, one-shot structural observation. This core is not an MCP route or
    // a source verifier: the future Studio dispatcher adapter must supply the
    // already displayed frame and its independent live-window/current-session
    // verification at both issue and read. No capture, pixels, OCR or input.
    internal sealed class OracleObservationGrant
    {
        internal const int FreshMilliseconds = 650;
        internal const int GrantMilliseconds = 30000;
        private const long TicksPerMillisecond = 10000;
        private const int WidthLimit = 960; // OracleView.WidthLimit, not full desktop
        private const long MaxJsonInteger = 9007199254740991L;

        internal struct Candidate
        {
            internal readonly VisionWindowSource Source;
            // Trusted local reference to the existing VisionFrameSession, never a tool argument.
            internal readonly object Session;
            internal readonly VisionFrameInfo Frame;
            internal readonly int ClientWidth, ClientHeight;

            internal Candidate(VisionWindowSource source, object session, VisionFrameInfo frame,
                int clientWidth, int clientHeight)
            {
                Source = source; Session = session; Frame = frame;
                ClientWidth = clientWidth; ClientHeight = clientHeight;
            }
        }

        private readonly VisionWindowSource source;
        private readonly VisionFrameInfo first;
        private readonly int clientWidth, clientHeight;
        // A dormant or terminal grant must not keep the capture session's
        // frame-buffer slots alive after the preview owner disposes it.
        private readonly WeakReference session;
        private readonly Guid connection, observationId = Guid.NewGuid();
        private readonly int dispatcherThread;
        private readonly long issued;
        private readonly Func<long> clock;
        private int consumed, revoked;
        internal Guid Ticket { get; private set; }

        private OracleObservationGrant(Guid connection, Candidate initial, long issued, Func<long> clock)
        {
            this.connection = connection;
            source = initial.Source; first = initial.Frame;
            clientWidth = initial.ClientWidth; clientHeight = initial.ClientHeight;
            session = new WeakReference(initial.Session);
            this.issued = issued; this.clock = clock;
            dispatcherThread = Thread.CurrentThread.ManagedThreadId;
            Ticket = Guid.NewGuid();
        }

        // Only a local operator-confirmed request for the exact verified MCP
        // connection may invoke this factory, on the Studio dispatcher. It is
        // intentionally not callable with a window name, coordinates or tool data.
        internal static bool TryIssue(Guid connection, Candidate current, Func<Candidate, bool> verifyCurrent,
            out OracleObservationGrant grant)
        {
            return TryIssue(connection, current, verifyCurrent, VisionFrameInfo.Now100ns, out grant);
        }

        // Monotonic clock injection for the isolated fixture. Production uses
        // the existing VisionFrameInfo QPC time domain, never DateTime.UtcNow.
        internal static bool TryIssue(Guid connection, Candidate current, Func<Candidate, bool> verifyCurrent,
            Func<long> clock, out OracleObservationGrant grant)
        {
            grant = null;
            if (connection == Guid.Empty || clock == null || !Shape(current)) return false;
            long before = clock();
            int age;
            if (!Fresh(current.Frame, before, out age) || !Verify(verifyCurrent, current)) return false;
            long now = clock();
            if (now < before || !Fresh(current.Frame, now, out age)) return false;
            grant = new OracleObservationGrant(connection, current, now, clock);
            return true;
        }

        // Revoke may also be signalled by an independent Stop path. Normal
        // ownership and the eventual pipe response stay on the dispatcher.
        internal void Revoke() { Interlocked.Exchange(ref revoked, 1); }

        private bool Alive(long now)
        {
            return now >= issued && now - issued < GrantMilliseconds * TicksPerMillisecond;
        }

        private static bool Shape(Candidate candidate)
        {
            var source = candidate.Source; var frame = candidate.Frame;
            if (source == null || source.Pid <= 0 || source.Window == IntPtr.Zero ||
                source.CreationFileTime <= 0 || candidate.Session == null || frame == null || frame.Capture == null ||
                frame.Generation <= 0 || frame.Generation > MaxJsonInteger ||
                frame.Sequence <= 0 || frame.Sequence > MaxJsonInteger ||
                candidate.ClientWidth <= 0 || candidate.ClientHeight <= 0 ||
                frame.Width <= 0 || frame.Width > WidthLimit || frame.Height <= 0 || frame.Height > VisionFrameInfo.MaxHeight)
                return false;
            return frame.Width == Math.Min(candidate.ClientWidth, WidthLimit) &&
                frame.Height == (long)candidate.ClientHeight * frame.Width / candidate.ClientWidth;
        }

        private static bool Fresh(VisionFrameInfo frame, long now, out int age)
        {
            age = 0;
            if (now <= 0 || frame.Captured100ns <= 0 || frame.Captured100ns > now) return false;
            long elapsed = now - frame.Captured100ns;
            if (elapsed > FreshMilliseconds * TicksPerMillisecond) return false;
            age = (int)((elapsed + TicksPerMillisecond - 1) / TicksPerMillisecond);
            return true;
        }

        private static bool Verify(Func<Candidate, bool> verifyCurrent, Candidate current)
        {
            if (verifyCurrent == null) return false;
            try { return verifyCurrent(current); }
            catch (Exception ex) when (ex is ArgumentException || ex is InvalidOperationException ||
                ex is Win32Exception || ex is UnauthorizedAccessException || ex is IOException || ex is OperationCanceledException)
            { return false; } // no private diagnostic strings in the observation packet
        }

        private bool Matches(Candidate current)
        {
            var frame = current.Frame;
            return Shape(current) && source.SameWindow(current.Source) &&
                ReferenceEquals(session.Target, current.Session) && ReferenceEquals(first.Capture, frame.Capture) &&
                current.ClientWidth == clientWidth && current.ClientHeight == clientHeight &&
                frame.Generation == first.Generation && frame.Sequence >= first.Sequence &&
                (frame.Sequence == first.Sequence ? frame.Captured100ns == first.Captured100ns :
                    frame.Captured100ns > first.Captured100ns);
        }

        // A foreign connection/ticket or wrong thread must neither claim nor
        // consume the grant. An exact authorized attempt is terminal even if
        // stale/unavailable. No replay or renewal, no cached private receipt.
        // packet is null on any refusal and never contains the grant ticket.
        internal bool TryRead(Guid caller, Guid ticket, Candidate current, Func<Candidate, bool> verifyCurrent, out object packet)
        {
            packet = null;
            if (Thread.CurrentThread.ManagedThreadId != dispatcherThread || caller != connection ||
                ticket == Guid.Empty || ticket != Ticket || Volatile.Read(ref revoked) != 0 ||
                Interlocked.Exchange(ref consumed, 1) != 0) return false;
            long before = clock();
            int age;
            if (!Alive(before) || !Matches(current) || !Fresh(current.Frame, before, out age) || !Verify(verifyCurrent, current))
                return false;
            // The verification may take time or trigger a re-entrant revoke.
            // Re-evaluate the *original* capture timestamp, not a new sample.
            long now = clock();
            if (now < before || !Alive(now) || !Fresh(current.Frame, now, out age) || Volatile.Read(ref revoked) != 0)
                return false;
            var frame = current.Frame;
            var result = new
            {
                schema = "reflexcore.oracle.observation.v1",
                status = "fresh_displayed",
                observation_id = observationId.ToString("N"),
                generation = frame.Generation, sequence = frame.Sequence,
                width = frame.Width, height = frame.Height,
                age_ms = age, freshness_limit_ms = FreshMilliseconds,
                execution_authority = false
            };
            if (Volatile.Read(ref revoked) != 0) return false;
            packet = result;
            return true;
        }
    }
}
