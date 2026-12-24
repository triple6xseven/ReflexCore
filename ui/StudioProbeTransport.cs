using System;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Wire = ReflexCore.Bridge.OracleObservationProtocol;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // Both endpoints use the dispatcher and the same bounded single-request
    // framing. Keep their names, handlers, permissions and replies separate.
    internal static Task ServeProbe(string generation, Func<bool> enabled,
        Func<string, string> handle, CancellationToken stop) =>
        ServeLocalFrame(generation, enabled, handle, stop, false);

    internal static Task ServeObservation(string generation, Func<bool> enabled,
        Func<string, string> handle, CancellationToken stop) =>
        ServeLocalFrame(generation, enabled, handle, stop, true);

    static async Task ServeLocalFrame(string generation, Func<bool> enabled,
        Func<string, string> handle, CancellationToken stop, bool observation)
    {
        if (!Guid.TryParseExact(generation, "N", out var id) || id == Guid.Empty ||
            id.ToString("N") != generation) throw new InvalidDataException();
        const int frameLimit = 128;
        string endpoint = (observation ? Wire.PipePrefix : "ReflexCore.Studio.Probe.") + generation;
        while (!stop.IsCancellationRequested && enabled())
        {
            // Call on the owning dispatcher. The handler and last permission
            // check must run there together, with no asynchronous gap.
            using var pipe = OpenCurrentUserPipe(endpoint);
            using var close = stop.Register(pipe.Dispose);
            await pipe.WaitForConnectionAsync(stop);
            using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(2));
            using var closeSlow = deadline.Token.Register(pipe.Dispose);
            try
            {
                var bytes = new byte[frameLimit];
                int used = 0;
                bool complete = false, invalid = false;
                while (used < bytes.Length)
                {
                    int count = await pipe.ReadAsync(bytes, used, bytes.Length - used, deadline.Token);
                    if (count == 0) break;
                    int end = used + count;
                    for (; used < end; used++)
                    {
                        byte value = bytes[used];
                        if (value == '\n')
                        {
                            complete = true;
                            // Reject additional bytes presented in the same frame.
                            invalid = used != end - 1;
                            break;
                        }
                        if (value < 0x20 || value > 0x7e) { invalid = true; break; }
                    }
                    if (complete || invalid) break;
                }
                if (!complete && !invalid && used < frameLimit) continue;  // incomplete EOF
                if (stop.IsCancellationRequested || deadline.IsCancellationRequested || !enabled()) break;

                string result = complete && !invalid && (!observation || used == Wire.RequestChars)
                    ? handle(Encoding.ASCII.GetString(bytes, 0, used))
                    : observation ? Wire.UnavailablePayload : "invalid";
                if (stop.IsCancellationRequested || deadline.IsCancellationRequested) break;
                var reply = Encoding.ASCII.GetBytes((observation ? Wire.Version + " " : "SC1 ") + result);
                if (reply.Length > (observation ? Wire.MaxReplyChars : frameLimit)) throw new InvalidDataException();
                await pipe.WriteAsync(reply, 0, reply.Length, deadline.Token);
            }
            // A disconnected or slow client may lose its reply, but cannot
            // repeat a probe effect or read a consumed observation grant.
            catch (Exception ex) when (ex is IOException or ObjectDisposedException or OperationCanceledException) { }
        }
    }
}
