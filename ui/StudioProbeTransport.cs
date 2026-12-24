using System;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // Dedicated fixed endpoint. This does not expose the passive Activity or
    // Strategy Games request handlers, any desktop input, or arbitrary payloads.
    internal static async Task ServeProbe(string generation, Func<bool> enabled,
        Func<string, string> handle, CancellationToken stop)
    {
        if (!Guid.TryParseExact(generation, "N", out var id) || id == Guid.Empty ||
            id.ToString("N") != generation) throw new InvalidDataException();
        const int frameLimit = 128;
        while (!stop.IsCancellationRequested && enabled())
        {
            // Call on the owning dispatcher. The handler and last permission
            // check must run there together, with no asynchronous gap.
            using var pipe = OpenCurrentUserPipe("ReflexCore.Studio.Probe." + generation);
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

                string result = complete && !invalid
                    ? handle(Encoding.ASCII.GetString(bytes, 0, used)) : "invalid";
                var reply = Encoding.ASCII.GetBytes("SC1 " + result);
                if (reply.Length > frameLimit) throw new InvalidDataException();
                await pipe.WriteAsync(reply, 0, reply.Length, deadline.Token);
            }
            // A disconnected or slow client may lose its reply, but cannot
            // cause a second test effect. The one-time receipt belongs to Studio.
            catch (Exception ex) when (ex is IOException or ObjectDisposedException or OperationCanceledException) { }
        }
    }
}
