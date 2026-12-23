// Exercises the real dispatcher-owned state machine from the compiled Studio
// assembly without opening a desktop, reading a user's index or launching a worker.
using System;
using System.Reflection;
using System.Threading;
using System.Threading.Tasks;

static class StudioFileOperationsFixture
{
    const BindingFlags Members = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    static Type ownerType, observationType, kindType, surfaceType;
    static readonly string[] Kinds = { "Search", "Storage", "Inspect", "Content", "Delta" };
    static readonly string[] Surfaces = { "Search", "Storage", "Activity", "Statistics", "Content", "Delta" };
    static int checks;

    static void Require(bool condition, string failure)
    {
        if (!condition) throw new InvalidOperationException(failure);
        checks++;
    }

    static object Call(object owner, string method, params object[] args)
    {
        return owner.GetType().GetMethod(method, Members).Invoke(owner, args);
    }

    static bool Flag(object owner, string name)
    {
        return (bool)owner.GetType().GetProperty(name, Members).GetValue(owner);
    }

    static CancellationToken Token(object lease)
    {
        return (CancellationToken)lease.GetType().GetProperty("Token", Members).GetValue(lease);
    }

    static object Snapshot(long scope = 1, long generation = 9, long scanned = 123456,
        long skipped = 0, string root = "C:\\owned-fixture", string coverage = "complete")
    {
        return Activator.CreateInstance(observationType, Members, null,
            new object[] { scope, generation, scanned, skipped, root, coverage }, null);
    }

    static object Owner()
    {
        return Activator.CreateInstance(ownerType, true);
    }

    static void Present(object owner, object snapshot, string surface, bool shown = true)
    {
        Call(owner, "Present", snapshot, Enum.Parse(surfaceType, surface), shown);
    }

    static object Begin(object owner, string kind, object snapshot, bool checkpointWrite = false)
    {
        return Call(owner, "Begin", Enum.Parse(kindType, kind), snapshot, checkpointWrite);
    }

    static bool Busy(object owner, string kind)
    {
        return (bool)Call(owner, "IsBusy", Enum.Parse(kindType, kind));
    }

    static void Stop(object owner, string kind)
    {
        Call(owner, "Stop", Enum.Parse(kindType, kind));
    }

    static string SurfaceFor(string kind)
    {
        return kind == "Inspect" ? "Search" : kind;
    }

    static void VisibilityAndScope(object saved)
    {
        foreach (var surface in Surfaces)
        foreach (bool shown in new[] { true, false })
        foreach (var kind in Kinds)
        {
            object owner = Owner();
            Present(owner, saved, surface, shown);
            object lease = Begin(owner, kind, saved);
            bool allowed = kind == "Delta" || shown && surface == SurfaceFor(kind);
            Require((lease != null) == allowed, "Wrong surface/visibility policy: " + kind + "/" + surface);
            if (lease != null)
            {
                Require(Flag(lease, "CanPublish"), "Eligible observation was hidden.");
                ((IDisposable)lease).Dispose();
            }
            Require(!Busy(owner, kind), "Completed operation still occupies its slot.");
        }

        object empty = Owner();
        Present(empty, Snapshot(scope: 0), "Search");
        foreach (var kind in Kinds)
            Require(Begin(empty, kind, Snapshot(scope: 0)) == null, "Operation started without a scope.");
        Present(empty, saved, "Search");
        Require(Begin(empty, "Search", Snapshot(generation: 8)) == null, "A stale request was allowed to start.");
    }

    static void ReplacedQueries(object saved)
    {
        foreach (var kind in new[] { "Search", "Storage", "Inspect" })
        {
            var owner = Owner();
            Present(owner, saved, SurfaceFor(kind));
            var first = Begin(owner, kind, saved);
            var firstReply = new TaskCompletionSource<string>();
            var successor = Begin(owner, kind, saved);
            var successorReply = Task.FromResult("new-result");
            Require(Flag(successor, "CanPublish") && successorReply.Result == "new-result", "Current request lost authority.");
            Require(Token(first).IsCancellationRequested, "Superseded child did not receive Stop.");
            firstReply.SetResult("old-result"); // Force obsolete completion after successor is ready.
            Require(firstReply.Task.Result == "old-result" && !Flag(first, "CanPublish"), "Old reply regained authority.");
            Require(!(bool)Call(first, "Complete") && Busy(owner, kind), "Old finally cleared the successor.");
            Require(Flag(successor, "CanPublish"), "Successor was lost.");
            Require((bool)Call(successor, "Complete") && !Busy(owner, kind), "Current completion did not retire.");
            Require(!Flag(successor, "CanPublish"), "Publication allowed after completion.");
            ((IDisposable)successor).Dispose();
        }
    }

    static void ObservationChanges(object saved)
    {
        var changed = new[] {
            Snapshot(scope: 2), Snapshot(generation: 10), Snapshot(scanned: 123457),
            Snapshot(skipped: 1), Snapshot(root: "C:\\other-owned-fixture"), Snapshot(coverage: "partial")
        };
        foreach (var kind in Kinds)
        foreach (var snapshot in changed)
        {
            object owner = Owner();
            Present(owner, saved, SurfaceFor(kind));
            object lease = Begin(owner, kind, saved);
            Present(owner, snapshot, SurfaceFor(kind));
            Require(Token(lease).IsCancellationRequested && !Flag(lease, "CanPublish"),
                "Changed observation accepted a stale " + kind + " reply.");
            Present(owner, saved, SurfaceFor(kind));
            Require(!Flag(lease, "IsCurrent"), "Navigating back revived " + kind + ".");
            ((IDisposable)lease).Dispose();
        }
    }

    static void NavigationAndStops(object saved)
    {
        foreach (var kind in new[] { "Search", "Storage", "Inspect", "Content" })
        {
            var owner = Owner();
            Present(owner, saved, SurfaceFor(kind));
            var lease = Begin(owner, kind, saved);
            Present(owner, saved, SurfaceFor(kind), false);
            Require(Token(lease).IsCancellationRequested && !Flag(lease, "CanPublish"), "Hidden view read was not revoked.");
            Present(owner, saved, SurfaceFor(kind));
            Require(!Flag(lease, "CanPublish"), "Showing the same view revived a hidden reply.");
            ((IDisposable)lease).Dispose();
            lease = Begin(owner, kind, saved);
            Present(owner, saved, "Activity");
            Require(Token(lease).IsCancellationRequested && !Flag(lease, "CanPublish"), "Leaving a section retained read authority.");
            ((IDisposable)lease).Dispose();
            Present(owner, saved, SurfaceFor(kind));
            lease = Begin(owner, kind, saved);
            Call(owner, "Invalidate", Enum.Parse(kindType, kind));
            Require(!Flag(lease, "IsCurrent") && Token(lease).IsCancellationRequested, "Editing a query did not invalidate its lease.");
            ((IDisposable)lease).Dispose();
        }

        object content = Owner();
        Present(content, saved, "Content");
        object read = Begin(content, "Content", saved);
        Require(Begin(content, "Content", saved) == null, "Content read overlap was allowed.");
        Stop(content, "Content");
        Require(Flag(read, "IsCurrent") && !Flag(read, "CanPublish") && Token(read).IsCancellationRequested,
            "Explicit Cancel cannot show its terminal status safely.");
        Require(Begin(content, "Content", saved) == null, "Cancelled read freed its slot before it retired.");
        ((IDisposable)read).Dispose();
        read = Begin(content, "Content", saved);
        Require(read != null && Flag(read, "CanPublish"), "Content read slot could not be reused.");
        ((IDisposable)read).Dispose();
    }

    static void Checkpoints(object saved)
    {
        var owner = Owner();
        Present(owner, saved, "Delta");
        object read = Begin(owner, "Delta", saved);
        Present(owner, saved, "Search", false);
        Require(Flag(read, "CanPublish") && !Token(read).IsCancellationRequested, "Background compare stopped on navigation.");
        Require(Begin(owner, "Delta", saved, true) == null, "Checkpoint mutation overtook the read.");
        ((IDisposable)read).Dispose();

        var write = Begin(owner, "Delta", saved, true);
        Require(Flag(owner, "WritingCheckpoint") && Flag(write, "CanPublish"), "Checkpoint mutation did not own the slot.");
        Present(owner, Snapshot(generation: 10), "Delta");
        Require(!Flag(write, "CanPublish") && !Token(write).IsCancellationRequested && Flag(owner, "WritingCheckpoint"),
            "A committed selection change interrupted the previously authorized mutation.");
        Require(Begin(owner, "Delta", Snapshot(generation: 10)) == null, "Checkpoint slot was released too early.");
        Present(owner, saved, "Search");
        Require(!Flag(write, "CanPublish"), "An obsolete mutation became a current UI receipt again.");
        Stop(owner, "Delta");
        Require(Token(write).IsCancellationRequested && Flag(owner, "WritingCheckpoint"), "Explicit Stop failed to preserve retirement ownership.");
        ((IDisposable)write).Dispose();

        write = Begin(owner, "Delta", saved, true);
        var search = Begin(owner, "Search", saved);
        Call(owner, "WaitForClose");
        Require(Token(search).IsCancellationRequested && !Flag(search, "CanPublish"), "Graceful close retained foreground read.");
        Require(!Token(write).IsCancellationRequested && Flag(owner, "WritingCheckpoint") && !Flag(write, "CanPublish"),
            "Graceful close cancelled checkpoint publication or accepted a late UI receipt.");
        Require(Begin(owner, "Search", saved) == null && Begin(owner, "Delta", saved) == null, "Closing workspace started another request.");
        ((IDisposable)search).Dispose();
        ((IDisposable)write).Dispose();
        Require(!Flag(owner, "WritingCheckpoint"), "Completed checkpoint prevented closing.");
        Call(owner, "Close");

        owner = Owner();
        Present(owner, saved, "Delta");
        write = Begin(owner, "Delta", saved, true);
        Call(owner, "Close");
        Require(Token(write).IsCancellationRequested && !Flag(write, "CanPublish"), "Final close left a live checkpoint lease.");
        ((IDisposable)write).Dispose();
    }

    static int Main(string[] args)
    {
        var assembly = Assembly.LoadFrom(args[0]);
        ownerType = assembly.GetType("ReflexCore.Studio.FileWorkspaceOperations", true);
        observationType = assembly.GetType("ReflexCore.Studio.FileObservation", true);
        kindType = ownerType.GetNestedType("Kind", BindingFlags.NonPublic);
        surfaceType = ownerType.GetNestedType("Surface", BindingFlags.NonPublic);
        object saved = Snapshot();
        VisibilityAndScope(saved);
        ReplacedQueries(saved);
        ObservationChanges(saved);
        NavigationAndStops(saved);
        Checkpoints(saved);
        Console.WriteLine("PASS " + checks + " file operation ownership assertions.");
        return 0;
    }
}
