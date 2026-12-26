using System;
using System.IO;
using System.Text;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

internal static class WorkerReplyText
{
    // Negative limit: privately drain diagnostics, never retain them. Overflow:
    // keep the pipe moving, but reject the entire reply. A worker writing its
    // last buffer must not deadlock behind the very guard that rejected it.
    internal static async Task<string> Drain(StreamReader reader, int limit, Func<string, bool> progress = null)
    {
        var buffer = new char[4096];
        var text = new StringBuilder();
        bool overflow = false;
        int n;
        while ((n = await reader.ReadAsync(buffer, 0, buffer.Length).ConfigureAwait(false)) != 0)
        {
            if (limit < 0 || overflow) continue;
            if (progress == null)
            {
                if (n > limit - text.Length) { overflow = true; continue; }
                text.Append(buffer, 0, n);
                continue;
            }
            // Account for complete progress lines before charging the terminal
            // diagnostic. Framing must not depend on host pipe chunk sizes.
            for (int i = 0; i < n; ++i)
            {
                if (text.Length == limit) { overflow = true; break; }
                char c = buffer[i];
                text.Append(c);
                if (c != '\n') continue;
                if (progress(text.ToString(0, text.Length - 1).TrimEnd('\r'))) text.Clear();
                else progress = null; // Unrecognised stderr is diagnostic text.
            }
        }
        return overflow ? null : text.ToString();
    }
}
