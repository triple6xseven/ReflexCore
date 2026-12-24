// Exercise the exact selection/evidence logic in the compiled Studio assembly.
// This fixture constructs only records and delegates. No Window, queue, IPC or files are opened.
using System;
using System.IO;
using System.Linq;
using System.Linq.Expressions;
using System.Reflection;

static class QueueInspectorFixture
{
    const BindingFlags Flags = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static;
    const string A = "20261224010203000-abcdef1234567890abcdef1234567890";
    const string B = "20261224010203000-abcdef1234567890abcdef1234567891";
    static object state;
    static Type selection, rowType;
    static int checks;

    static void Check(bool value, string description)
    {
        checks++;
        if (!value) throw new InvalidOperationException(description);
    }

    static object Invoke(string method, params object[] args)
    {
        var call = selection.GetMethod(method, Flags);
        return call.Invoke(call.IsStatic ? null : state, args);
    }

    static void Put(object target, string property, object value)
    {
        rowType.GetProperty(property).SetValue(target, value, null);
    }

    static object Row(string id, bool pending)
    {
        object row = Activator.CreateInstance(rowType);
        Put(row, "Id", id);
        Put(row, "Task", "Compose text");
        Put(row, "State", pending ? "pending" : "completed");
        Put(row, "Status", pending ? "Awaiting approval" : "Verified");
        Put(row, "Evidence", pending ? "Awaiting execution. No result yet." : "Independent verification recorded.");
        Put(row, "Approve", pending);
        Put(row, "Cancel", pending);
        Put(row, "Report", !pending);
        Put(row, "Continue", !pending);
        return row;
    }

    static Delegate Adapt(Func<string, object> provider)
    {
        if (provider == null) return null;
        var parameter = Expression.Parameter(typeof(string), "id");
        var body = Expression.Convert(Expression.Invoke(Expression.Constant(provider), parameter), rowType);
        return Expression.Lambda(typeof(Func<,>).MakeGenericType(typeof(string), rowType), body, parameter).Compile();
    }

    static object Read(object visible, Func<string, object> provider)
    {
        return Invoke("Read", visible, Adapt(provider));
    }

    static Array Projection(Array rows, string query, string filter, Func<string, object> provider)
    {
        return (Array)Invoke("Project", rows, query, filter, Adapt(provider));
    }

    static object Get(object row, string property) { return rowType.GetProperty(property).GetValue(row, null); }
    static bool Exact(string query) { return (bool)Invoke("ExactId", query); }
    static bool Allows(object row, string command) { return (bool)Invoke("Allows", row, command); }
    static bool Match(object row, string query) { return (bool)Invoke("Matches", row, query); }
    static bool Record(string id, long revision, string notice) { return (bool)Invoke("Record", id, revision, notice); }
    static long Revision { get { return (long)selection.GetProperty("Revision", Flags).GetValue(state, null); } }
    static string Notice { get { return (string)selection.GetProperty("Notice", Flags).GetValue(state, null); } }

    static void Unavailable(object candidate, Func<string, object> provider, string label)
    {
        long version = Revision;
        Check(Record(A, version, "An old notice"), label + " setup");
        var result = Read(candidate, provider);
        Check(result == null, label + " no fallback to cached row");
        Check(Notice == "", label + " cleared notice");
        Check(!Record(A, version, "Late result"), label + " invalidated old operation");
        Check(new[]{"approve", "cancel", "report", "continue"}.All(op => !Allows(result, op)), label + " no offered actions");
    }

    static void Main(string[] args)
    {
        if (args.Length != 1) throw new ArgumentException("Supply the compiled Studio assembly.");
        var studio = Assembly.LoadFrom(Path.GetFullPath(args[0]));
        selection = studio.GetType("ReflexCore.Studio.QueueInspectorSelection", true);
        rowType = studio.GetType("ReflexCore.Studio.StudioQueueRow", true);
        state = Activator.CreateInstance(selection, true);
        var a = Row(A, true);
        var b = Row(B, true);
        var terminalA = Row(A, false);
        Check(Match(a, A) && !Match(b, A), "exact task ID distinguishes same workflow/timestamp");
        Check(Match(b, B) && !Match(a, B), "second exact task ID");
        Check(Match(a, "compose") && Match(b, "Awaiting approval"), "preserve workflow and status search");
        Check(Match(a, "") && !Match(a, "missing-task"), "empty and no-match queries");

        Check(Read(a, id => id == A ? a : null) == a, "fresh inspection");
        Check(Allows(a, "approve") && Allows(a, "cancel") && !Allows(a, "report") && !Allows(a, "continue"), "pending actions");
        Check(!Allows(a, "arbitrary"), "no additional command");
        long initial = Revision;
        Check(Record(A, initial, "Approved this composition."), "receipt for selected row");
        Check(Read(a, id => terminalA) == terminalA, "current row replaces cached approval flags");
        Check(Notice == "Approved this composition." && Revision == initial, "same exact selection preserves notice on refresh");
        Check(!Allows(terminalA, "approve") && !Allows(terminalA, "cancel") && Allows(terminalA, "report") && Allows(terminalA, "continue"), "terminal actions from fresh row");
        Check(Read(b, id => b) == b && Notice == "", "switch to duplicate workflow clears A notice");
        Check(!Record(A, initial, "Approval cancelled."), "late modal result cannot describe B");
        long second = Revision;
        Check(Record(B, second, "Cancellation requested."), "B gets its own notice");
        Check(Read(a, id => a) == a && Notice == "", "switch back clears B notice");
        Check(!Record(A, initial, "Old A modal result"), "A-B-A cannot restore an old modal result");
        Check(!Record(B, second, "Old B result"), "old B task result rejected");

        Unavailable(a, id => null, "missing or capped task");
        Check(Read(a, id => a) == a, "recover same task when inspection becomes available");
        Unavailable(a, id => { throw new IOException(); }, "temporary I/O");
        Check(Read(a, id => a) == a, "recover after I/O");
        Unavailable(a, id => { throw new UnauthorizedAccessException(); }, "temporary access failure");
        Check(Read(a, id => a) == a, "recover after denied access");
        Unavailable(a, id => b, "wrong inspection identity");
        Check(Read(a, id => a) == a, "recover exact identity");
        Unavailable(a, null, "no inspector available");
        Check(Read(a, id => a) == a, "recover installed inspector");
        long selectionBeforeClear = Revision;
        Check(Record(A, selectionBeforeClear, "Selected"), "notice before clear");
        Check(Read(null, null) == null && Notice == "", "selection removed by filter or state change");
        Check(!Record(A, selectionBeforeClear, "Late result after removal"), "no feedback on empty selection");

        Check(Exact(A) && Exact(B) && !Exact(A.ToUpperInvariant()) && !Exact(A + " ") && !Exact(A.Substring(1)), "canonical full IDs only");
        // Simulate the bounded projection of 100 recent records while the exact
        // backend still holds a 101st distinct request. The fixture never opens a queue.
        var recent = Array.CreateInstance(rowType, 100);
        recent.SetValue(a, 0);
        for (int i = 1; i < recent.Length; i++)
            recent.SetValue(Row("20261224010203000-" + i.ToString("x32"), true), i);
        int reads = 0;
        var projection = Projection(recent, B, "All", id => { reads++; return id == B ? b : null; });
        Check(projection.Length == 1 && projection.GetValue(0) == b && reads == 1, "101st exact ID found using one backend read");
        reads = 0;
        projection = Projection(recent, "Compose text", "Awaiting approval", id => { reads++; return b; });
        Check(projection.Length == 100 && reads == 0, "ordinary search stays within recent projection");
        projection = Projection(recent, B.Substring(0, B.Length - 1), "All", id => { reads++; return b; });
        Check(projection.Length == 1 && projection.GetValue(0) == a && reads == 0, "partial ID only filters bounded projection");
        Check(Projection(recent, B, "Verified", id => b).Length == 0, "exact pending row respects verified filter");
        var terminalB = Row(B, false);
        Check(Projection(recent, B, "History", id => terminalB).GetValue(0) == terminalB, "matching exact terminal row");
        Check(Projection(recent, B, "Awaiting approval", id => terminalB).Length == 0, "terminal row leaves pending filter");
        Check(Projection(recent, B, "All", id => a).Length == 0, "wrong identity not appended to projection");
        Check(Projection(recent, A, "All", id => null).Length == 0, "stale cached exact match withheld");
        Check(Projection(recent, A, "All", id => { throw new IOException(); }).Length == 0, "unavailable exact lookup has no fallback");
        Check(Projection(recent, A, "All", id => { throw new UnauthorizedAccessException(); }).Length == 0, "denied exact lookup has no fallback");
        Check(Projection(recent, A, "All", null).Length == 0, "no inspect function cannot expose cached match");

        var observed = Row(A, true);
        Put(observed, "State", "running");
        Put(observed, "Progress", "Step 2 · artifact.verify_saved_text");
        var running = Row(A, true);
        Put(running, "State", "running");
        Check(Get(Read(observed, id => running), "Progress").Equals("Last observed: Step 2 · artifact.verify_saved_text"), "matching running progress explicitly historical");
        Check(Get(Read(observed, id => terminalA), "Progress") == null, "terminal state does not inherit live progress");
        var freshRunning = Row(A, true);
        Put(freshRunning, "State", "running");
        recent.SetValue(observed, 0);
        projection = Projection(recent, A, "In progress", id => freshRunning);
        Check(projection.Length == 1 && (string)Get(projection.GetValue(0), "Progress") == "Last observed: Step 2 · artifact.verify_saved_text", "exact running projection keeps only matching observed progress");
        var nextRunning = Row(A, true);
        Put(nextRunning, "State", "running");
        Check((string)Get(Read(freshRunning, id => nextRunning), "Progress") == "Last observed: Step 2 · artifact.verify_saved_text", "no repeated historical prefix");
        Console.WriteLine("PASS: " + checks + " exact Studio queue inspector checks.");
    }
}
