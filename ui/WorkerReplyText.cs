using System;
using System.IO;
using System.Text;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

internal static class WorkerReplyText
{
    // Drain both streams even on overflow so the child can report provider
    // completion and retire normally. Never accept a partially read reply.
    internal static async Task<string> Drain(StreamReader reader, int limit, Func<string, bool> progress = null)
    {
        var result = new StringBuilder();
        var chunk = new char[1024];
        bool overflow = false;
        int n;
        while ((n = await reader.ReadAsync(chunk, 0, chunk.Length).ConfigureAwait(false)) != 0)
        {
            if (overflow) continue;
            if (n > limit - result.Length) { overflow = true; continue; }
            result.Append(chunk, 0, n);
            if (progress == null) continue;
            while (true)
            {
                string buffer = result.ToString();
                int end = buffer.IndexOf('\n');
                if (end < 0 || !progress(buffer.Substring(0, end).TrimEnd('\r'))) break;
                result.Remove(0, end + 1);
            }
        }
        return overflow ? null : result.ToString();
    }
}
