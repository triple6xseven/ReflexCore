using System;
using System.Collections.Generic;
using System.Threading;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
using ReflexCore.Studio;

// An owned deterministic queue and timer. No window, OCR pack or captured data.
public static class TextReadRequestFixture
{
    private sealed class HeldScheduler : TaskScheduler
    {
        private Task task;
        protected override void QueueTask(Task value) { task = value; }
        protected override bool TryExecuteTaskInline(Task value, bool previouslyQueued) { return false; }
        protected override IEnumerable<Task> GetScheduledTasks() { return new[] { task }; }
        internal void Release() { TryExecuteTask(task); }
    }

    private static void Check(bool success, string stage)
    {
        if (!success) throw new Exception(stage);
    }

    private static void Expect<T>(Task task) where T : Exception
    {
        try { task.GetAwaiter().GetResult(); }
        catch (T) { return; }
        throw new Exception("Expected " + typeof(T).Name);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference QueueImage(TextReadRequest request, TaskScheduler scheduler, out Task<int> task)
    {
        var image = new byte[4 * 1024 * 1024];
        task = request.Run(() => image.Length, scheduler);
        return new WeakReference(image);
    }

    public static void Run()
    {
        // Queue age counts even when the real timer callback is late.
        long now = 0;
        int stops = 0, calls = 0;
        var held = new HeldScheduler();
        using (var request = new TextReadRequest(4500, () => ++stops, () => now))
        {
            var task = request.Run(() => ++calls, held);
            now = 4501;
            held.Release();
            Expect<TimeoutException>(task);
            Check(stops == 1 && calls == 0, "Expired work reached the OCR pipe");
        }

        // A UI poll can settle the same timeout before either queued work
        // or a timer callback is scheduled to run.
        now = stops = calls = 0;
        held = new HeldScheduler();
        using (var request = new TextReadRequest(4500, () => ++stops, () => now))
        {
            var task = request.Run(() => ++calls, held);
            now = 4500;
            Check(request.Expired && stops == 1 && !task.IsCompleted, "Owner cannot retire a starved queue");
            Check(request.Expired && stops == 1, "Timeout notified twice");
            held.Release();
            Expect<TimeoutException>(task);
            Check(calls == 0, "Expired work executed after owner poll");
        }

        // Completion after the cutoff cannot publish a successful reading.
        now = stops = calls = 0;
        held = new HeldScheduler();
        using (var request = new TextReadRequest(4500, () => ++stops, () => now))
        {
            var task = request.Run(() => { now = 4500; return ++calls; }, held);
            held.Release();
            Expect<TimeoutException>(task);
            Check(stops == 1 && calls == 1, "Late completion published");
        }

        // A retired queue entry has no authority over an already stopped
        // observer, even if subsequently released onto a worker thread.
        now = stops = calls = 0;
        held = new HeldScheduler();
        using (var request = new TextReadRequest(4500, () => ++stops, () => now))
        {
            var task = request.Run(() => ++calls, held);
            request.Dispose();
            now = 4501;
            held.Release();
            Expect<OperationCanceledException>(task);
            Check(stops == 0 && calls == 0, "Disposed request started or stopped again");
        }

        now = stops = calls = 0;
        held = new HeldScheduler();
        using (var request = new TextReadRequest(4500, () => ++stops, () => now))
        {
            var task = request.Run(() => { now = 4499; return ++calls; }, held);
            held.Release();
            Check(task.Result == 1 && stops == 0, "Valid recognition lost");
        }

        // The watchdog operates even if there is no worker thread for this
        // request yet, including when a UI thread has not polled its result.
        using (var signal = new ManualResetEvent(false))
        {
            stops = calls = 0;
            held = new HeldScheduler();
            using (var request = new TextReadRequest(50,
                () => { Interlocked.Increment(ref stops); signal.Set(); }))
            {
                var task = request.Run(() => ++calls, held);
                Check(signal.WaitOne(5000), "Queue watchdog never started");
                held.Release();
                Expect<TimeoutException>(task);
                Check(stops == 1 && calls == 0, "Watchdog lost or ran more than once");
            }
        }

        // A scheduled task that cannot start must not keep an abandoned
        // image alive in a ThreadPool queue after its owner disposes it.
        held = new HeldScheduler();
        using (var request = new TextReadRequest(4500, () => {}, () => 0))
        {
            Task<int> task;
            var image = QueueImage(request, held, out task);
            Check(image.IsAlive, "Queued image was not owned");
            request.Dispose();
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();
            Check(!image.IsAlive, "Retired queue entry retained its image");
            held.Release();
            Expect<OperationCanceledException>(task);
        }

        // Ordinary faults remain faults; they are not reported as timeout.
        now = stops = calls = 0;
        held = new HeldScheduler();
        using (var request = new TextReadRequest(4500, () => ++stops, () => now))
        {
            var task = request.Run<int>(() => { throw new InvalidDataExceptionForTest(); }, held);
            held.Release();
            Expect<InvalidDataExceptionForTest>(task);
            Check(stops == 0, "Fault altered the deadline");
        }
    }

    private sealed class InvalidDataExceptionForTest : Exception { }
}
