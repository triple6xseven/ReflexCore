using System;
using System.Diagnostics;

namespace ReflexCore.Studio
{
    // One explicitly granted, synchronous in-memory probe. All calls belong to
    // the Studio dispatcher. This class has no window, input, file or IPC API.
    internal sealed class StudioProbe
    {
        const long LifetimeMilliseconds = 90000;
        readonly Action effect;
        readonly Func<long> clock;
        readonly long startedAt;
        long lastAt;
        readonly Guid ticket = Guid.NewGuid();
        Guid owner;
        string terminal;
        bool closed;

        internal StudioProbe(Action effect, Func<long> monotonicMilliseconds = null)
        {
            if (effect == null) throw new ArgumentNullException("effect");
            this.effect = effect;
            if (monotonicMilliseconds == null)
            {
                var stopwatch = Stopwatch.StartNew();
                clock = () => stopwatch.ElapsedMilliseconds;
            }
            else clock = monotonicMilliseconds;
            startedAt = lastAt = clock();
        }

        // Expiry is permanent. A clock violating its monotonic contract cannot
        // silently renew a grant; the only renewal is a fresh local instance.
        long RemainingMilliseconds()
        {
            if (closed) return 0;
            long now = clock();
            if (now < lastAt) { Close(); return 0; }
            lastAt = now;
            long elapsed = unchecked(now - startedAt);
            if (elapsed < 0 || elapsed >= LifetimeMilliseconds) { Close(); return 0; }
            return LifetimeMilliseconds - elapsed;
        }

        internal bool Expired { get { return RemainingMilliseconds() == 0; } }
        internal int SecondsLeft { get { return (int)((RemainingMilliseconds() + 999) / 1000); } }
        internal bool Consumed { get { return owner != Guid.Empty; } }
        internal void Close() { closed = true; }

        static bool Id(string text, out Guid id)
        {
            return Guid.TryParseExact(text, "N", out id) && id != Guid.Empty && id.ToString("N") == text;
        }

        internal string Receive(string line)
        {
            if (Expired) return "expired";
            if (line == null || line.Length > 128) return "invalid";
            var p = line.Split(' ');
            Guid client;
            if (p.Length != 4 || p[0] != "SC1" || !Id(p[1], out client)) return "invalid";
            string operation = p[2];
            if (operation != "read" && operation != "probe" && operation != "stop") return "invalid";

            bool discovery = operation == "read" && p[3] == "-";
            Guid requested;
            if (discovery) requested = Guid.Empty;
            else if (!Id(p[3], out requested)) return "invalid";

            if (Consumed && client != owner) return "busy";
            if (discovery) return Consumed ? "stale" : "ready " + ticket.ToString("N");
            if (requested != ticket) return "stale";

            // The ticket already accepted an operation. Read or repeat that
            // exact ticket; never press again, even if a reply was lost.
            if (Consumed) return terminal ?? "busy";
            if (operation == "read") return "stale";
            if (Expired) return "expired";

            owner = client;
            if (operation == "stop") terminal = "stopped " + ticket.ToString("N");
            else
            {
                // Consume before running even a trivial mark. If the callback
                // throws, delivery is uncertain; deliberately do not retry.
                // Reentrant reads see busy until this single call returns.
                try
                {
                    effect();
                    terminal = "done " + ticket.ToString("N");
                }
                catch (Exception)
                {
                    terminal = "unconfirmed " + ticket.ToString("N");
                }
            }
            return Expired ? "expired" : terminal;
        }
    }
}
