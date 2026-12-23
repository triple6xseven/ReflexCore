using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Threading;
using static ReflexCore.Studio.MediaWorkerTransport;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // One foreground request at a time. The native owner lease is the input
    // pipe. No paths, model choice, cookies or new download authority here.
    sealed class SubjectSession
    {
        readonly Dispatcher dispatcher = Dispatcher.CurrentDispatcher;
        readonly Action refresh;
        Process worker;
        Stream input;
        Stream output;
        byte ordinal;
        bool busy;

        internal SubjectSession(Action refresh) => this.refresh = refresh;
        internal bool Loaded => worker != null && !worker.HasExited;
        internal bool Reused { get; private set; }
        internal bool ReusedText { get; private set; }

        void Start(string root)
        {
            var start = MediaStart(root, "media-rank-session");
            start.RedirectStandardInput = start.RedirectStandardOutput = start.RedirectStandardError = true;
            worker = Process.Start(start) ?? throw new IOException();
            ordinal = 0;
            input = worker.StandardInput.BaseStream;
            output = worker.StandardOutput.BaseStream;
            _ = worker.StandardError.BaseStream.CopyToAsync(Stream.Null);
            worker.Exited += OnExit;
            worker.EnableRaisingEvents = true;
        }

        void OnExit(object sender, EventArgs args)
        {
            if (dispatcher.HasShutdownStarted) return;
            dispatcher.BeginInvoke(new Action(() =>
            {
                // An exit callback can already be queued when Unload detaches.
                // The caller awaiting exit owns disposal once stdin is closed.
                if (!busy && input != null && ReferenceEquals(worker, sender))
                {
                    DisposeExited();
                    refresh();
                }
            }));
        }

        void DisposeExited()
        {
            worker.Exited -= OnExit;
            input?.Dispose();
            output?.Dispose();
            worker.Dispose();
            worker = null;
            input = output = null;
        }

        internal async Task Unload()
        {
            if (worker == null) return;
            var owned = worker;
            owned.Exited -= OnExit;
            input?.Dispose();
            input = null;
            await ConfirmMediaExit(owned);
            if (ReferenceEquals(worker, owned)) DisposeExited();
        }

        static (string Reply, byte Flags) Exchange(Stream write, Stream read, byte id, byte[] request,
            CancellationToken token)
        {
            token.ThrowIfCancellationRequested();
            try
            {
                write.WriteByte(id);
                write.Flush();
            }
            catch (IOException) when (id > 1) { return (null, 0); }
            int ready = read.ReadByte();
            if (ready == 0 || (ready < 0 && id > 1)) return (null, 0);
            if (ready != id) throw new InvalidDataException();

            // From here on even a lost reply might follow a cache publication.
            // Never resubmit the request on cancellation, timeout or failure.
            token.ThrowIfCancellationRequested();
            write.Write(request, 0, request.Length);
            write.Flush();
            if (read.ReadByte() != id) throw new InvalidDataException();
            int flags = read.ReadByte();
            int low = read.ReadByte(), high = read.ReadByte();
            int size = low | (high << 8);
            if ((flags & ~3) != 0 || (id == 1 && (flags & 2) != 0) || size is < 1 or > 8192)
                throw new InvalidDataException();
            byte[] body = new byte[size];
            for (int offset = 0; offset < body.Length;)
            {
                int count = read.Read(body, offset, body.Length - offset);
                if (count < 1) throw new EndOfStreamException();
                offset += count;
            }
            return (new UTF8Encoding(false, true).GetString(body), (byte)flags);
        }

        internal async Task<string> Match(string root, byte[] request, CancellationToken token)
        {
            if (busy) throw new InvalidOperationException();
            token.ThrowIfCancellationRequested();
            busy = true;
            Reused = ReusedText = false;
            bool keep = false;
            try
            {
                if (worker != null && worker.HasExited) DisposeExited();
                // A failed retirement leaves no writable pipe. Confirm that
                // process has exited before letting a replacement load.
                if (worker != null && input == null) await Unload();
                token.ThrowIfCancellationRequested();
                if (worker == null) Start(root);
                var write = input;
                var read = output;
                byte id = ++ordinal;
                using var deadline = CancellationTokenSource.CreateLinkedTokenSource(token);
                deadline.CancelAfter(60000);
                using var registration = deadline.Token.Register(write.Dispose);
                var lease = deadline.Token;
                var trip = Task.Run(() => Exchange(write, read, id, request, lease));
                var expiry = Task.Delay(Timeout.Infinite, deadline.Token);
                if (await Task.WhenAny(trip, expiry) != trip)
                {
                    _ = trip.ContinueWith(t => { _ = t.Exception; }, TaskContinuationOptions.OnlyOnFaulted);
                    token.ThrowIfCancellationRequested();
                    throw new IOException();
                }
                var answer = await trip;
                lease.ThrowIfCancellationRequested();
                if (answer.Reply == null)
                {
                    // The worker retired or declined before receiving any
                    // payload. Confirm release before the low-memory path.
                    await Unload();
                    return await MediaReply(root, "media-rank", request, 128 * 1024, 60000, token);
                }
                Reused = id > 1;
                ReusedText = (answer.Flags & 2) != 0;
                keep = (answer.Flags & 1) != 0 && Loaded;
                return answer.Reply;
            }
            finally
            {
                busy = false;
                if (!keep) await Unload();
            }
        }
    }
}
