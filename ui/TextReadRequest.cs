using System;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio
{
    // One deadline for queueing, pipe I/O and decoding. The timer belongs to
    // this request and never to whichever worker is current at callback time.
    internal sealed class TextReadRequest : IDisposable
    {
        private enum State { Pending, Completed, Expired, Retired }
        private readonly object gate = new object();
        private readonly Action expire;
        private readonly Func<long> milliseconds;
        private readonly long admitted;
        private readonly int limit;
        private readonly Timer timer;
        private State state;
        private Action dropQueued;
        private bool scheduled;

        internal TextReadRequest(int limit, Action expire, Func<long> clock = null)
        {
            if (limit <= 0) throw new ArgumentOutOfRangeException("limit");
            if (expire == null) throw new ArgumentNullException("expire");
            this.expire = expire;
            this.limit = limit;
            var watch = Stopwatch.StartNew();
            milliseconds = clock ?? (() => watch.ElapsedMilliseconds);
            admitted = milliseconds();
            timer = new Timer(OnTimeout, null, Timeout.Infinite, Timeout.Infinite);
            timer.Change(limit, Timeout.Infinite);
        }

        // Must hold gate. If the callback is delayed, the worker's own checks
        // still refuse execution/completion after the monotonic deadline.
        private void Expire()
        {
            state = State.Expired;
            DropQueued();
            expire();
        }

        private void OnTimeout(object unused)
        {
            lock (gate)
            {
                if (state != State.Pending) return;
                long remaining = limit - (milliseconds() - admitted);
                if (remaining <= 0) Expire();
                else timer.Change((int)remaining, Timeout.Infinite);
            }
        }

        internal bool Expired
        {
            get
            {
                lock (gate)
                {
                    if (state == State.Pending && milliseconds() - admitted >= limit) Expire();
                    return state == State.Expired;
                }
            }
        }

        private void RequirePending(bool completed)
        {
            lock (gate)
            {
                if (state == State.Pending && milliseconds() - admitted >= limit) Expire();
                if (state == State.Expired) throw new TimeoutException();
                if (state != State.Pending) throw new OperationCanceledException();
                if (completed) state = State.Completed;
            }
        }

        private void DropQueued()
        {
            if (dropQueued != null) dropQueued();
            dropQueued = null;
        }

        internal Task<T> Run<T>(Func<T> work, TaskScheduler scheduler)
        {
            if (work == null) throw new ArgumentNullException("work");
            var slot = work;
            lock (gate)
            {
                if (scheduled) throw new InvalidOperationException("Request already scheduled");
                scheduled = true;
                if (state == State.Pending) dropQueued = () => slot = null;
                else slot = null;
            }
            try
            {
                return Task.Factory.StartNew(() =>
                {
                    try
                    {
                        Func<T> execute;
                        lock (gate)
                        {
                            RequirePending(false);
                            execute = slot;
                            DropQueued();
                        }
                        T result;
                        try { result = execute(); }
                        catch { RequirePending(true); throw; }
                        RequirePending(true);
                        return result;
                    }
                    finally { Dispose(); }
                }, CancellationToken.None, TaskCreationOptions.DenyChildAttach, scheduler);
            }
            catch { Dispose(); throw; }
        }

        public void Dispose()
        {
            lock (gate)
            {
                if (state == State.Pending) state = State.Retired;
                DropQueued();
                timer.Dispose();
            }
        }
    }
}
