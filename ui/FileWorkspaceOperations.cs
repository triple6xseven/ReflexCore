using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;

namespace ReflexCore.Studio;

// Value identity of a saved observation, not the mutable native scope DTO.
// A delayed reply cannot become current again when a scope is reselected.
internal readonly struct FileObservation : IEquatable<FileObservation>
{
    internal readonly long Scope, Generation, ScannedUtcMs, Skipped;
    internal readonly string Root, Coverage;
    internal FileObservation(long scope, long generation, long scannedUtcMs, long skipped, string root, string coverage)
    {
        Scope = scope;
        Generation = generation;
        ScannedUtcMs = scannedUtcMs;
        Skipped = skipped;
        Root = root;
        Coverage = coverage;
    }

    private (long, long, long, long, string, string) Identity =>
        (Scope, Generation, ScannedUtcMs, Skipped, Root, Coverage);
    public bool Equals(FileObservation other) => Identity.Equals(other.Identity);
    public override bool Equals(object obj) => obj is FileObservation other && Equals(other);
    public override int GetHashCode() => Identity.GetHashCode();
}

// All methods run on the workspace dispatcher. Workers receive only the token;
// completion/progress returns to that dispatcher before checking a lease.
internal sealed class FileWorkspaceOperations
{
    internal enum Kind { Search, Storage, Inspect, Content, Delta }
    internal enum Surface { Search, Storage, Activity, Statistics, Content, Delta }

    readonly Dictionary<Kind, Lease> active = new();
    FileObservation observation;
    Surface surface;
    bool visible, closing, closed;

    internal void Present(FileObservation snapshot, Surface view, bool shown)
    {
        observation = snapshot;
        surface = view;
        visible = shown;
        foreach (var lease in active.Values.ToArray())
            if (!Eligible(lease.Operation) || !observation.Equals(lease.Snapshot))
                lease.Invalidate(!lease.CheckpointWrite);
    }

    bool Eligible(Kind kind) => !closed && !closing && observation.Scope > 0 &&
        (kind == Kind.Delta || visible && (kind switch
        {
            Kind.Search or Kind.Inspect => surface == Surface.Search,
            Kind.Storage => surface == Surface.Storage,
            Kind.Content => surface == Surface.Content,
            _ => false
        }));

    internal bool IsBusy(Kind kind) => active.ContainsKey(kind);
    internal bool IsRunning(Kind kind) => active.TryGetValue(kind, out var lease) && lease.CanPublish;
    internal bool WritingCheckpoint => active.TryGetValue(Kind.Delta, out var lease) && lease.CheckpointWrite;

    internal Lease Begin(Kind kind, FileObservation expected, bool checkpointWrite = false)
    {
        if (checkpointWrite && kind != Kind.Delta) throw new ArgumentException(nameof(checkpointWrite));
        if (!Eligible(kind) || !observation.Equals(expected)) return null;
        if (active.TryGetValue(kind, out var previous))
        {
            // Content reads and checkpoint operations retire before the next
            // call; lightweight UI queries may be superseded immediately.
            if (kind is Kind.Content or Kind.Delta) return null;
            previous.Invalidate(true);
        }
        var lease = new Lease(this, kind, observation, checkpointWrite);
        active[kind] = lease;
        return lease;
    }

    internal void Invalidate(Kind kind)
    {
        if (active.TryGetValue(kind, out var lease)) lease.Invalidate(!lease.CheckpointWrite);
    }

    // Explicit Stop may cancel an already consented checkpoint mutation.
    // The slot remains occupied until native work actually returns.
    internal void Stop(Kind kind)
    {
        if (active.TryGetValue(kind, out var lease)) lease.Stop();
    }

    internal void WaitForClose()
    {
        closing = true;
        foreach (var lease in active.Values.ToArray()) lease.Invalidate(!lease.CheckpointWrite);
    }

    internal void Close()
    {
        closed = true;
        foreach (var lease in active.Values.ToArray()) lease.Invalidate(true);
    }

    internal sealed class Lease : IDisposable
    {
        readonly FileWorkspaceOperations owner;
        readonly CancellationTokenSource cancellation = new();
        bool invalidated, released;
        internal readonly Kind Operation;
        internal readonly FileObservation Snapshot;
        internal readonly bool CheckpointWrite;
        internal CancellationToken Token { get; }

        internal Lease(FileWorkspaceOperations owner, Kind operation, FileObservation snapshot, bool checkpointWrite)
        {
            this.owner = owner;
            Operation = operation;
            Snapshot = snapshot;
            CheckpointWrite = checkpointWrite;
            Token = cancellation.Token;
        }

        bool OwnsSlot => !released && owner.active.TryGetValue(Operation, out var current) && current == this;

        // Explicit Stop may still report "cancelled" to the current view.
        // Invalidation permanently forbids publication, even after navigating back.
        internal bool IsCurrent => OwnsSlot && !invalidated && owner.Eligible(Operation) &&
            Snapshot.Equals(owner.observation);
        internal bool CanPublish => IsCurrent && !Token.IsCancellationRequested;
        internal void Invalidate(bool stop)
        {
            invalidated = true;
            if (stop) Stop();
        }
        internal void Stop()
        {
            if (!released) cancellation.Cancel();
        }

        internal bool Complete()
        {
            if (released) return false;
            bool current = OwnsSlot;
            if (current) owner.active.Remove(Operation);
            released = true;
            cancellation.Dispose();
            return current;
        }

        public void Dispose() => Complete();
    }
}
