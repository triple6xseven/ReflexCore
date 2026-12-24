// Compile with the exact production InstallPath and InstallTransaction only.
// The platform operations below are test doubles: this fixture never touches
// the real registry, shortcuts, installed Setup, WMI or running processes.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Threading;

namespace System.Management
{
    internal sealed class ManagementObjectSearcher : IDisposable
    {
        public ManagementObjectSearcher(string query) { }
        public ManagementObjectCollection Get() { return new ManagementObjectCollection(); }
        public void Dispose() { }
    }
    internal sealed class ManagementObjectCollection : List<ManagementObject>, IDisposable
    {
        public void Dispose() { }
    }
    internal sealed class ManagementObject : IDisposable
    {
        public object this[string name] { get { throw new InvalidOperationException("No live process in fixture"); } }
        public void Dispose() { }
    }
}
internal static class ShellRegistration
{
    internal static readonly List<string> Calls = new List<string>();
    internal static string ExpectedValidationRoot;
    internal static void Validate(string root, InstallRecord record)
    {
        if (root != ExpectedValidationRoot) throw new InvalidOperationException("Unexpected installer validation");
        Calls.Add("validate:" + root);
    }
    internal static void Clear(string root, InstallRecord record) { Calls.Add("clear:" + root + ":" + record.Transaction); }
    internal static void Apply(string root, InstallRecord record) { Calls.Add("apply:" + root + ":" + record.Transaction); }
}
internal static class Setup
{
    internal const string Version = "fixture";
    internal static string ExpectedWork;
    internal static void Extract(string work, CancellationToken token, Action<int> progress)
    {
        if (work != ExpectedWork || File.ReadAllText(Path.Combine(work, "owner")) != ShellRegistration.ExpectedValidationRoot)
            throw new InvalidOperationException("Unexpected Setup extraction");
        var stage = Path.Combine(work, "ReflexCore");
        Directory.CreateDirectory(stage);
        File.WriteAllText(Path.Combine(stage, "ReflexCore.exe"), "candidate only");
        File.WriteAllText(Path.Combine(stage, "ReflexCore-Uninstall.exe"), "candidate only");
        Directory.CreateDirectory(Path.Combine(stage, "data"));
        File.WriteAllText(Path.Combine(stage, "data", "settings.txt"), "candidate defaults");
    }
    internal static bool EnsureFramework(string work, CancellationToken token)
    {
        if (work != ExpectedWork) throw new InvalidOperationException("Unexpected Framework setup");
        return false;
    }
}

public static class SetupRecoveryDataFixture
{
    static readonly MethodInfo Recover = typeof(InstallTransaction).GetMethod("Recover",
        BindingFlags.NonPublic | BindingFlags.Static);
    static readonly DateTime Stamp = new DateTime(2020, 3, 10, 12, 0, 0, DateTimeKind.Utc);
    const string AmbiguousData = "Setup cannot determine the unique current data directory. Leave the installation and Setup work folder in place for review.";
    const string UnjournaledData = "Setup found unfinished or ambiguous data without a valid rollback journal. Leave the installation and Setup work folder in place for review.";
    const string InvalidJournal = "The Setup rollback journal is invalid.";
    static int checks, refused, restored;

    static void Check(bool condition, string label)
    {
        checks++;
        if (!condition) throw new InvalidOperationException(label);
    }
    static string Id() { return Guid.NewGuid().ToString("N"); }
    static void Write(string path, string content)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        File.WriteAllText(path, content);
        File.SetLastWriteTimeUtc(path, Stamp);
    }
    static void Data(string installation, string label)
    {
        string data = Path.Combine(installation, "data");
        Write(Path.Combine(data, "settings.txt"), label + "-settings");
        Write(Path.Combine(data, "private", "mcp-submissions", "fixture.claim"), label + "-private");
        Directory.CreateDirectory(Path.Combine(data, "empty"));
        Directory.SetLastWriteTimeUtc(data, Stamp);
    }
    sealed class State
    {
        internal readonly string Case, Root, Work, Backup, Stage, Cancelled, Journal;
        internal readonly InstallRecord Previous, Current;
        internal State(string scratch, string name, bool hadRoot = true, bool hadData = true)
        {
            Case = Path.Combine(scratch, name);
            if (Directory.Exists(Case) || File.Exists(Case)) throw new IOException("Use a new fixture case");
            Directory.CreateDirectory(Case);
            Root = Path.Combine(Case, "installation");
            Work = Root + ".reflexcore-setup";
            Backup = Path.Combine(Work, "previous");
            Stage = Path.Combine(Work, "ReflexCore");
            Cancelled = Path.Combine(Work, "cancelled");
            Journal = Path.Combine(Work, "publish");
            string id = Id();
            Previous = Record(id, "old");
            Current = Record(id, "new");
            Write(Path.Combine(Work, "owner"), Root);
            Write(Journal, Current.Transaction + "\n" + (hadRoot ? "1" : "0") + "\n" + (hadData ? "1" : "0") + "\n");
            ShellRegistration.Calls.Clear();
        }
        static InstallRecord Record(string id, string version)
        {
            return new InstallRecord { Id = id, Transaction = SetupRecoveryDataFixture.Id(), Version = version,
                Files = new[] {"ReflexCore-Uninstall.exe", "ReflexCore.exe"}, Desktop = true };
        }
        internal void Install(string location, InstallRecord record)
        {
            Write(Path.Combine(location, "ReflexCore-Uninstall.exe"), record.Version + "-uninstaller");
            Write(Path.Combine(location, "ReflexCore.exe"), record.Version + "-launcher");
            record.Write(location);
            File.SetLastWriteTimeUtc(Path.Combine(location, InstallRecord.FileName), Stamp);
        }
        internal string Shell(string verb, InstallRecord record) { return verb + ":" + Root + ":" + record.Transaction; }
    }

    // Snapshot the whole isolated state, including empty directories, exact
    // file bytes and last-write timestamps (not access times). Never follow links.
    static void Capture(string root, string path, List<string> output, bool directoryTimes)
    {
        var attrs = File.GetAttributes(path);
        if ((attrs & FileAttributes.ReparsePoint) != 0) throw new IOException("Unexpected link in fixture");
        string relative = path.Substring(root.Length);
        bool dir = (attrs & FileAttributes.Directory) != 0;
        string time = dir ? (directoryTimes ? Directory.GetLastWriteTimeUtc(path).Ticks.ToString() : "") :
            File.GetLastWriteTimeUtc(path).Ticks.ToString();
        output.Add((dir ? "D:" : "F:") + relative + ":" + (int)attrs + ":" + time +
            (dir ? "" : ":" + Convert.ToBase64String(File.ReadAllBytes(path))));
        if (dir)
            foreach (string child in Directory.GetFileSystemEntries(path).OrderBy(x => x, StringComparer.Ordinal))
                Capture(root, child, output, directoryTimes);
    }
    static string[] Capture(string root, bool directoryTimes)
    {
        var output = new List<string>();
        Capture(root, root, output, directoryTimes);
        return output.ToArray();
    }
    static Exception Invoke(State state)
    {
        try {
            Recover.Invoke(null, new object[] {state.Root, state.Work});
            return null;
        }
        catch (TargetInvocationException error) { return error.InnerException; }
    }
    static void Refuse(State state, string label, string expectedMessage = AmbiguousData)
    {
        string[] before = Capture(state.Case, true);
        Exception error = Invoke(state);
        // Inspect independently even if the operation wrongly returned normally.
        string[] after = Capture(state.Case, true);
        Check(before.SequenceEqual(after), label + ": recovery changed the owned journal, records or data");
        Check(ShellRegistration.Calls.Count == 0, label + ": recovery reached shell registration");
        Check(error is IOException && error.Message == expectedMessage,
            label + ": recovery must refuse for the identified data/journal ambiguity, observed " + error);
        refused++;
    }
    static void Restore(State state, string priorDataRoot, string label, bool clear = false)
    {
        string[] data = Capture(Path.Combine(priorDataRoot, "data"), false);
        Exception error = Invoke(state);
        Check(error == null, label + ": valid recovery failed: " + error);
        Check(!Directory.Exists(state.Work), label + ": stale Setup workspace");
        var old = InstallRecord.Read(state.Root);
        Check(old != null && old.Transaction == state.Previous.Transaction &&
              old.Id == state.Previous.Id && old.Version == state.Previous.Version,
              label + ": previous installation record not restored");
        Check(File.ReadAllText(Path.Combine(state.Root, "ReflexCore.exe")) == "old-launcher" &&
              File.ReadAllText(Path.Combine(state.Root, "ReflexCore-Uninstall.exe")) == "old-uninstaller",
              label + ": previous program inventory not restored");
        Check(data.SequenceEqual(Capture(Path.Combine(state.Root, "data"), false)),
              label + ": data file bytes or last-write timestamps changed");
        string[] calls = clear ? new[] {state.Shell("clear", state.Current),state.Shell("apply", state.Previous)}
            : new[] {state.Shell("apply", state.Previous)};
        Check(ShellRegistration.Calls.SequenceEqual(calls), label + ": unexpected shell operations");
        restored++;
    }

    static void Ambiguous(string scratch)
    {
        // Put both copies in the old publication state and cover the
        // earlier/later states too: unique data is required before any action.
        for (int i = 0; i < 10; i++)
        {
            var state = new State(scratch, "refuse-" + i);
            state.Install(state.Root, state.Current);
            state.Install(state.Backup, state.Previous);
            switch (i)
            {
                case 0: Data(state.Root, "new"); Data(state.Backup, "old"); break;
                case 1: break; // No surviving copy.
                case 2: Data(state.Backup, "old"); Write(Path.Combine(state.Root, "data"), "unrelated file"); break;
                case 3: Write(Path.Combine(state.Backup, "data"), "unrelated file"); Data(state.Root, "new"); break;
                case 4: Write(Path.Combine(state.Root, "data"), "ordinary file"); break;
                case 5: Write(Path.Combine(state.Backup, "data"), "ordinary file"); break;
                case 6: // Existing unique prior data, but the currently published root is a file.
                    Directory.Move(state.Root, state.Cancelled);
                    Data(state.Backup, "old");
                    Write(state.Root, "unrelated file"); break;
                case 7: // Existing unique active data; previous path is a file.
                    Directory.Move(state.Backup, state.Stage);
                    Data(state.Root, "new");
                    Write(state.Backup, "unrelated file"); break;
                case 8: // Pre-publication old root still present; stale duplicate previous must not be deleted.
                    state.Install(state.Root, state.Previous);
                    Data(state.Root, "new"); Data(state.Backup, "old"); break;
                case 9: // Matching record already restored, but the unique data copy is missing.
                    state.Install(state.Root, state.Previous);
                    Directory.Move(state.Backup, state.Cancelled); break;
            }
            Refuse(state, "ambiguous data " + i);
        }
    }

    static void ConflictingWorkspace(string scratch)
    {
        for (int i = 0; i < 5; i++)
        {
            bool hadRoot = i != 3 && i != 4;
            bool hadData = i == 0 || i == 1;
            var state = new State(scratch, "workspace-conflict-" + i, hadRoot, hadData);
            switch (i)
            {
                case 0:
                    state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous);
                    Data(state.Root, "old"); Data(state.Cancelled, "unexpected-third-copy"); break;
                case 1:
                    state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous);
                    Data(state.Root, "old"); state.Install(state.Cancelled, state.Current); break;
                case 2:
                    state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous);
                    Data(state.Backup, "contradicts-hadData-zero"); break;
                case 3:
                    state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous); break;
                case 4:
                    // The initial publication never had a previous installation.
                    // An unrelated non-directory previous is not disposable.
                    state.Install(state.Root, state.Current); Write(state.Backup, "ordinary-file"); break;
            }
            Refuse(state, "conflicting workspace " + i);
        }
        var missing = new State(scratch, "workspace-both-containers-missing", true, false);
        Refuse(missing, "previous root lost with no data");
        var foreign = new State(scratch, "workspace-foreign-cancelled", true, false);
        foreign.Install(foreign.Backup, foreign.Previous);
        foreign.Install(foreign.Cancelled, foreign.Previous);
        Data(foreign.Cancelled, "unrelated-defaults");
        Refuse(foreign, "cancelled data not from journal transaction");

    }

    static void InvalidPrevious(string scratch)
    {
        for (int i = 0; i < 3; i++)
        {
            var state = new State(scratch, "invalid-previous-" + i);
            state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous);
            Data(state.Root, "sole-surviving-old-data");
            string message;
            if (i == 0) {
                File.Delete(Path.Combine(state.Backup, InstallRecord.FileName));
                message = "This folder contains a portable, older, or unrelated installation. Choose an empty folder.";
            } else if (i == 1) {
                Write(Path.Combine(state.Backup, "foreign.txt"), "not-in-managed-inventory");
                message = "The installation has files outside its managed inventory. Move those files to a safe location before upgrading.";
            } else {
                state.Previous.Files = new[] {"ReflexCore-Uninstall.exe","ReflexCore.exe","data"};
                state.Previous.Write(state.Backup);
                message = "The installation record includes a reserved path.";
            }
            Refuse(state, "invalid previous record " + i, message);
        }
    }

    static void NoJournal(string scratch)
    {
        for (int i = 0; i < 7; i++)
        {
            var state = new State(scratch, "no-journal-refuse-" + i);
            File.Delete(state.Journal);
            if (i != 4) state.Install(state.Root, state.Current);
            switch (i)
            {
                case 0: Data(state.Backup, "previous"); break;
                case 1: Data(state.Cancelled, "cancelled"); break;
                case 2: Write(Path.Combine(state.Backup, "data"), "ordinary-file"); break;
                case 3: Write(Path.Combine(state.Cancelled, "data"), "ordinary-file"); break;
                case 4: state.Install(state.Backup, state.Previous); break;
                case 5: Directory.CreateDirectory(state.Journal); break;
                case 6:
                    state.Install(state.Backup, state.Previous);
                    File.Delete(Path.Combine(state.Root, InstallRecord.FileName)); break;
            }
            Refuse(state, "no usable journal " + i, i == 5 ? InvalidJournal : UnjournaledData);
        }

        for (int i = 0; i < 3; i++)
        {
            var state = new State(scratch, "no-journal-cleanup-" + i);
            File.Delete(state.Journal);
            if (i == 0) state.Install(state.Stage, state.Current);
            else {
                state.Install(state.Root, i == 1 ? state.Current : state.Previous);
                Data(state.Root, "unchanged");
                state.Install(i == 1 ? state.Backup : state.Cancelled, i == 1 ? state.Previous : state.Current);
            }
            string[] before = i == 0 ? null : Capture(state.Root, false);
            Check(Invoke(state) == null, "normal no-journal cleanup refused " + i);
            Check(!Directory.Exists(state.Work), "normal no-journal cleanup left workspace " + i);
            Check(i == 0 ? !Directory.Exists(state.Root) : before.SequenceEqual(Capture(state.Root, false)),
                "normal no-journal cleanup changed root " + i);
            Check(ShellRegistration.Calls.Count == 0, "no-journal cleanup changed shell registrations");
            restored++;
        }
    }

    static void Interrupted(string scratch)
    {
        var state = new State(scratch, "before-old-move");
        state.Install(state.Root, state.Previous); Data(state.Root, "old");
        state.Install(state.Stage, state.Current);
        Restore(state, state.Root, "old root remains");

        state = new State(scratch, "after-old-move");
        state.Install(state.Backup, state.Previous); Data(state.Backup, "old");
        state.Install(state.Stage, state.Current);
        Restore(state, state.Backup, "root absent after backup");

        state = new State(scratch, "published-before-data-move");
        state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous);
        Data(state.Backup, "old");
        Restore(state, state.Backup, "old data still in previous", true);

        state = new State(scratch, "published-after-data-move");
        state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous);
        Data(state.Root, "old");
        Restore(state, state.Root, "sole old data moved to current root", true);

        state = new State(scratch, "recovery-data-moved-back");
        state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous);
        Data(state.Backup, "old");
        Restore(state, state.Backup, "resume after rollback data move", true);

        state = new State(scratch, "recovery-new-root-archived");
        state.Install(state.Backup, state.Previous); state.Install(state.Cancelled, state.Current);
        Data(state.Backup, "old");
        Restore(state, state.Backup, "resume after new root archived");

        state = new State(scratch, "new-root-withdrawn");
        state.Install(state.Backup, state.Previous); state.Install(Path.Combine(state.Work, "withdrawn"), state.Current);
        Data(state.Backup, "old");
        Restore(state, state.Backup, "root and staged missing after external withdraw");

        state = new State(scratch, "recovery-old-root-restored");
        state.Install(state.Root, state.Previous); state.Install(state.Cancelled, state.Current);
        Data(state.Root, "old");
        Restore(state, state.Root, "resume after restore");
    }

    static void InvalidJournals(string scratch)
    {
        for (int i = 0; i < 6; i++)
        {
            var state = new State(scratch, "journal-" + i);
            state.Install(state.Root, state.Current); state.Install(state.Backup, state.Previous);
            Data(state.Root, "old");
            string invalid = i == 0 ? state.Current.Transaction + "\n1\n" :
                i == 1 ? "not-an-id\n1\n1\n" :
                i == 2 ? state.Current.Transaction + "\n1\nother\n" :
                i == 3 ? state.Current.Transaction + "\n0\n1\n" :
                i == 4 ? new string('x', 129) : state.Current.Transaction + "\n1\n1\nextra\n";
            Write(state.Journal, invalid);
            Refuse(state, "invalid journal " + i, InvalidJournal);
        }
    }

    static void OtherValid(string scratch)
    {
        // Fresh install with no prior data: new package data may be removed
        // during the rollback (the journal never promised a user data copy).
        var state = new State(scratch, "fresh-install", false, false);
        state.Install(state.Root, state.Current); Data(state.Root, "new-package");
        Check(Invoke(state) == null, "fresh install rollback refused");
        Check(!Directory.Exists(state.Root) && !Directory.Exists(state.Work), "fresh failed installation not removed");
        Check(ShellRegistration.Calls.SequenceEqual(new[] {state.Shell("clear",state.Current)}),
            "fresh rollback shell calls");
        restored++;

        for (int i = 0; i < 3; i++)
        {
            state = new State(scratch, "no-prior-data-" + i, true, false);
            bool emptyPrior = i == 2;
            if (emptyPrior) Directory.CreateDirectory(state.Backup);
            else state.Install(state.Backup, state.Previous);
            state.Install(i == 1 ? state.Cancelled : state.Root, state.Current);
            Data(i == 1 ? state.Cancelled : state.Root, "candidate-defaults");
            Check(Invoke(state) == null, "no-prior-data rollback refused " + i);
            Check(!Directory.Exists(state.Work) && Directory.Exists(state.Root) &&
                !Directory.Exists(Path.Combine(state.Root, "data")), "candidate defaults incorrectly retained " + i);
            var prior = InstallRecord.Read(state.Root);
            Check(emptyPrior ? prior == null && !Directory.EnumerateFileSystemEntries(state.Root).Any() :
                prior != null && prior.Transaction == state.Previous.Transaction, "no-prior-data previous root lost");
            var expected = new List<string>();
            if (i != 1) expected.Add(state.Shell("clear", state.Current));
            if (!emptyPrior) expected.Add(state.Shell("apply", state.Previous));
            Check(ShellRegistration.Calls.SequenceEqual(expected), "no-prior-data shell operations");
            restored++;
        }

        // A retained-data-only previous folder has no old installation record.
        state = new State(scratch, "retained-data");
        state.Install(state.Root, state.Current);
        Write(Path.Combine(state.Backup, InstallRecord.Retained), state.Previous.Id);
        Data(state.Root, "retained");
        var before = Capture(Path.Combine(state.Root, "data"), false);
        Check(Invoke(state) == null, "retained data rollback refused");
        Check(!Directory.Exists(state.Work) && InstallRecord.Read(state.Root) == null &&
            InstallRecord.DetectRetained(state.Root) == state.Previous.Id, "retained marker not restored");
        Check(before.SequenceEqual(Capture(Path.Combine(state.Root, "data"), false)), "retained data changed");
        Check(ShellRegistration.Calls.SequenceEqual(new[] {state.Shell("clear",state.Current)}), "retained rollback shell calls");
        restored++;
    }

    // Inject only at the actual last pre-publication sealing callback, after
    // the initial data observation. No Setup process, registry or native WMI.
    static void SealingChangedData(string scratch)
    {
        for (int i = 0; i < 2; i++)
        {
            string root = Path.Combine(scratch, "sealing-" + i);
            if (InstallPath.Exists(root)) throw new IOException("Use fresh sealing fixture");
            string work = root + ".reflexcore-setup";
            var old = new InstallRecord {
                Id = Id(), Transaction = Id(), Version = "old",
                Files = new[] {"ReflexCore.exe","ReflexCore-Uninstall.exe"}
            };
            Write(Path.Combine(root, "ReflexCore.exe"), "old-launcher");
            Write(Path.Combine(root, "ReflexCore-Uninstall.exe"), "old-uninstaller");
            old.Write(root);
            string[] afterSealing = null;
            bool sealedOnce = false;
            Exception observed = null;
            ShellRegistration.Calls.Clear();
            ShellRegistration.ExpectedValidationRoot = root;
            Setup.ExpectedWork = work;
            try {
                InstallTransaction.Install(root, false, false, false, CancellationToken.None, progress => { }, () => {
                    Check(!sealedOnce && !InstallPath.Exists(Path.Combine(root, "data")), "Unexpected initial sealing state");
                    Check(!InstallPath.Exists(Path.Combine(work, "publish")) &&
                          !InstallPath.Exists(Path.Combine(work, "previous")), "Sealing happened after publication");
                    sealedOnce = true;
                    if (i == 0) Data(root, "late-user-data");
                    else Write(Path.Combine(root, "data"), "late-ordinary-file");
                    afterSealing = Capture(root, true);
                });
            } catch (IOException error) { observed = error; }
            finally {
                Setup.ExpectedWork = null;
                ShellRegistration.ExpectedValidationRoot = null;
            }
            Check(sealedOnce && afterSealing != null, "Install did not reach actual sealing callback");
            Check(Directory.Exists(root) && afterSealing.SequenceEqual(Capture(root, true)),
                "Sealing failure changed newly created data or old root");
            Check(observed != null && observed.Message == (i == 0 ? AmbiguousData :
                "The installation data path must be an ordinary directory."), "Late data did not trigger the exact pre-publication refusal");
            Check(ShellRegistration.Calls.SequenceEqual(new[] {"validate:" + root}), "Sealing refusal reached publication shell effects");
            Check(!InstallPath.Exists(work), "Pre-publication rollback left the owned staged payload");
            refused++;
        }
    }

    public static void Execute(string scratch)
    {
        scratch = Path.GetFullPath(scratch);
        InstallPath.RejectLinks(scratch);
        if (!File.Exists(Path.Combine(scratch, "fixture.owned"))) throw new IOException("Use owned scratch");
        Check(Recover != null, "Recovery method not found");
        Ambiguous(scratch);
        ConflictingWorkspace(scratch);
        InvalidJournals(scratch);
        InvalidPrevious(scratch);
        NoJournal(scratch);
        Interrupted(scratch);
        OtherValid(scratch);
        SealingChangedData(scratch);
        Console.WriteLine("PASS: " + checks + " recovery checks across " + refused + " refused and " +
            restored + " restored crash states. Exact owned data retained; shell, WMI and Setup are inert doubles.");
    }
    public static int Main(string[] args)
    {
        Execute(args[0]);
        return 0;
    }
}
