using System;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    internal sealed class MediaQueueJob
    {
        public string Id, Name, Status, Reason, Priority, Format, Channel;
        public int Width, Height, Bytes, Position, Recent;
        public int? Received, Expected;
        public object Selection() => new { id = Id, name = Name, bytes = Bytes, width = Width, height = Height };
        public int? Percent => Expected.HasValue ? Received * 100 / Expected : null;
        public string Transfer => Received.HasValue ? Expected.HasValue
            ? $"{Percent}% received · {Received:N0} / {Expected:N0} bytes"
            : $"{Received:N0} bytes received" : null;
    }

    // Display rows and their command closures can retain a previous receipt
    // only when the incoming accepted, ordered snapshot is exactly equal.
    // Do not skip metadata, filters, thumbnails or status processing.
    internal static class MediaQueueSnapshot
    {
        internal static bool CanReuse(string operation, MediaQueueJob[] rendered, MediaQueueJob[] incoming)
        {
            if (!String.Equals(operation, "media-status", StringComparison.Ordinal) || rendered == null ||
                incoming == null || rendered.Length != incoming.Length) return false;
            for (int i = 0; i < rendered.Length; i++)
                if (!SameJob(rendered[i], incoming[i])) return false;
            return true;
        }

        static bool SameJob(MediaQueueJob a, MediaQueueJob b)
        {
            return a != null && b != null &&
                a.Id == b.Id && a.Name == b.Name && a.Status == b.Status && a.Reason == b.Reason &&
                a.Priority == b.Priority && a.Format == b.Format && a.Channel == b.Channel &&
                a.Width == b.Width && a.Height == b.Height && a.Bytes == b.Bytes &&
                a.Position == b.Position && a.Recent == b.Recent &&
                a.Received == b.Received && a.Expected == b.Expected;
        }
    }
}
