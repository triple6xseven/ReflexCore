// Exact production Setup transaction and typed MCP queue on owned inert data.
// The shared SetupRecoveryDataFixture provides test-only extraction, shell and
// WMI doubles. No Studio, worker, installed Setup or operator grant is used.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using ReflexCore.Bridge;

public static class SetupBridgeRecoveryFixture
{
    static readonly JavaScriptSerializer Json = new JavaScriptSerializer();
    static int checks;
    static void Check(bool value, string label)
    {
        checks++;
        if (!value) throw new InvalidOperationException(label);
    }
    static void Equal(object expected, object actual, string label)
    {
        Check(Object.Equals(expected, actual), label + ": unexpected value");
    }
    static Dictionary<string, object> Obj(params object[] entries)
    {
        var row = new Dictionary<string, object>();
        for (int i = 0; i < entries.Length; i += 2)
            row.Add((string)entries[i], entries[i + 1]);
        return row;
    }
    static Dictionary<string, object> Dict(object value) { return (Dictionary<string, object>)value; }
    static void Write(string file, string value)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(file));
        File.WriteAllText(file, value);
    }
    static string Id() { return Guid.NewGuid().ToString("N"); }
    static string[] Capture(string root)
    {
        var result = new List<string>();
        Capture(root, root, result);
        return result.ToArray();
    }
    static void Capture(string root, string directory, List<string> result)
    {
        foreach (string path in Directory.GetFileSystemEntries(directory).OrderBy(x => x, StringComparer.Ordinal))
        {
            var attributes = File.GetAttributes(path);
            Check((attributes & FileAttributes.ReparsePoint) == 0, "Unexpected link in owned fixture");
            string relative = path.Substring(root.Length + 1);
            if ((attributes & FileAttributes.Directory) != 0)
            {
                result.Add("directory:" + relative);
                Capture(root, path, result);
            }
            else using (var stream = File.OpenRead(path))
            using (var sha = SHA256.Create())
                result.Add("file:" + relative + ":" + stream.Length + ":" +
                    File.GetLastWriteTimeUtc(path).Ticks + ":" + BitConverter.ToString(sha.ComputeHash(stream)));
        }
    }
    // Real MCP parser and typed service; only the transport is in-memory stdio.
    static Dictionary<string, object> Call(string root, string tool, Dictionary<string, object> args)
    {
        var init = Obj("jsonrpc", "2.0", "id", 1, "method", "initialize",
            "params", Obj("protocolVersion", "2025-06-18"));
        var initialized = Obj("jsonrpc", "2.0", "method", "notifications/initialized");
        var request = Obj("jsonrpc", "2.0", "id", 2, "method", "tools/call",
            "params", Obj("name", tool, "arguments", args));
        var originalInput = Console.In; var originalOutput = Console.Out;
        var writer = new StringWriter();
        try
        {
            Console.SetIn(new StringReader(Json.Serialize(init) + "\n" + Json.Serialize(initialized) +
                "\n" + Json.Serialize(request) + "\n"));
            Console.SetOut(writer);
            McpServer.Run(root, null, false, null, false, null);
        }
        finally { Console.SetIn(originalInput); Console.SetOut(originalOutput); }
        var packets = writer.ToString().Split(new[] {'\n'}, StringSplitOptions.RemoveEmptyEntries)
            .Select(line => Dict(Json.DeserializeObject(line))).ToArray();
        Equal(2, packets.Length, "MCP response count");
        Check(packets.All(packet => !packet.ContainsKey("error")), "Unexpected MCP envelope failure");
        var response = packets.Single(packet => Object.Equals(2, packet["id"]));
        return Dict(response["result"]);
    }
    static Dictionary<string, object> Result(Dictionary<string, object> packet)
    {
        Check(!packet.ContainsKey("isError") || !Object.Equals(true, packet["isError"]), "MCP tool rejected expected request");
        return Dict(packet["structuredContent"]);
    }

    static void Observe(string root, Dictionary<string, object> args, string task, string[] fingerprint, string label)
    {
        string data = Path.Combine(root, "data");
        Check(fingerprint.SequenceEqual(Capture(data)), label + " changed owned data before lookup");
        var status = Result(Call(root, "get_submission_status", args));
        Equal(args["submission_id"], status["submission_id"], label + " submission ID");
        Equal("claimed", status["reservation_state"], label + " claim");
        Equal(task, status["task_id"], label + " task ID");
        Equal("pending_approval", status["state"], label + " REVIEW state");
        Equal("approve_in_studio", status["next_action"], label + " next action");
        var conflict = new Dictionary<string, object>(args);
        conflict["report"] = "different.json";
        var denied = Call(root, "get_submission_status", conflict);
        Check(Object.Equals(true, denied["isError"]) && !denied.ContainsKey("structuredContent") &&
              !Json.Serialize(denied).Contains(task), label + " accepted changed request or leaked task");
        Check(fingerprint.SequenceEqual(Capture(data)), label + " lookup changed data");
        string pending = Path.Combine(data, "bridge", "pending");
        Equal(1, Directory.GetFiles(pending, "*.job").Length, label + " pending count");
        Check(File.Exists(Path.Combine(pending, task + ".job")), label + " REVIEW absent");
        string approvals = Path.Combine(data, "bridge", "queue-requests");
        string reports = Path.Combine(data, "private", "mcp-reports");
        Check(!Directory.Exists(approvals) || !Directory.GetFiles(approvals, "*.approve").Any(), label + " approval created");
        Check(!Directory.Exists(reports) || !Directory.GetFiles(reports).Any(), label + " report created");
        Check(!File.Exists(Path.Combine(root, "report.json")), label + " worker effect");
        Check(!Directory.Exists(root + ".reflexcore-setup"), label + " leftover transaction");
    }

    public static void Execute(string scratch)
    {
        scratch = Path.GetFullPath(scratch);
        InstallPath.RejectLinks(scratch);
        if (!File.Exists(Path.Combine(scratch, "fixture.owned"))) throw new IOException("Use owned scratch");
        string root = Path.Combine(scratch, "bridge-recovery-installation");
        string work = root + ".reflexcore-setup";
        if (InstallPath.Exists(root) || InstallPath.Exists(work)) throw new IOException("Use fresh fixture root");
        foreach (string path in new[] {"data/settings","data/bridge/pending","data/bridge/running","data/bridge/queue-history","tasks","folder"})
            Directory.CreateDirectory(Path.Combine(root, path));
        Write(Path.Combine(root, "data/settings/mcp.enabled"), "on");
        Write(Path.Combine(root, "data/settings/mcp-scope.txt"), root);
        Write(Path.Combine(root, "checklist.json"), "{}");
        Write(Path.Combine(root, "tasks/verify-handoff.ps1"), "throw 'Inert fixture never runs a worker'");
        Write(Path.Combine(root, "ReflexCore.exe"), "original program");
        Write(Path.Combine(root, "ReflexCore-Uninstall.exe"), "original uninstaller");
        var old = new InstallRecord { Id = Id(), Transaction = Id(), Version = "old",
            Files = InstallPath.Walk(root, true).Select(path => path.Substring(root.Length + 1)).ToArray() };
        old.Write(root);
        var request = Obj("submission_id", Id(), "folder", "folder", "checklist", "checklist.json", "report", "report.json");
        var submitted = Result(Call(root, "submit_handoff_check", request));
        Equal("pending_approval", submitted["state"], "Initial request did not await approval");
        string task = (string)submitted["task_id"];
        Check(QueueStore.ValidId(task), "Invalid reserved task");
        request["method"] = "submit_handoff_check";
        string data = Path.Combine(root, "data");
        var fingerprint = Capture(data);
        Observe(root, request, task, fingerprint, "preflight");
        foreach (string fault in new[] {"cancel", "withdraw", "repair", "repair-again", "retained-reinstall"})
        {
            string prior = InstallRecord.Read(root).Transaction;
            if (fault == "repair-again") File.Delete(Path.Combine(root, "ReflexCore.exe"));
            if (fault == "retained-reinstall")
            {
                InstallTransaction.Remove(root, true);
                Check(fingerprint.SequenceEqual(Capture(data)), "Retained uninstall changed data");
                Equal(old.Id, InstallRecord.DetectRetained(root), "Retained installation identity");
            }
            ShellRegistration.ExpectedValidationRoot = root; Setup.ExpectedWork = work;
            try
            {
                using (var token = new CancellationTokenSource())
                {
                    bool sealedOnce = false, completed = false;
                    Exception observed = null;
                    try
                    {
                        InstallTransaction.Install(root, false, false, false, token.Token,
                            n => { if (n == 100) completed = true; }, () => {
                                Check(!sealedOnce, "Setup sealing repeated");
                                sealedOnce = true;
                                if (fault == "cancel") token.Cancel();
                                if (fault == "withdraw")
                                    Directory.Move(Path.Combine(work, "ReflexCore"), Path.Combine(work, "withdrawn"));
                            });
                    }
                    catch (Exception error) { observed = error; }
                    Check(sealedOnce, fault + " did not reach sealing");
                    if (fault == "cancel" || fault == "withdraw")
                    {
                        Check(!completed && (fault == "cancel" ? observed is OperationCanceledException :
                            observed is DirectoryNotFoundException), fault + " unexpected rollback result");
                        Equal(prior, InstallRecord.Read(root).Transaction, fault + " rollback transaction");
                    }
                    else
                    {
                        Check(completed && observed == null, fault + " unexpected repair result");
                        Check(prior != InstallRecord.Read(root).Transaction, fault + " transaction did not change");
                    }
                }
            }
            finally { ShellRegistration.ExpectedValidationRoot = null; Setup.ExpectedWork = null; }
            Equal(old.Id, InstallRecord.Read(root).Id, fault + " installation identity");
            Observe(root, request, task, fingerprint, fault);
        }
        Console.WriteLine("PASS: " + checks + " Setup/Bridge checks. Same claimed REVIEW after cancellation, rollback, repair and retained reinstall; zero approvals or worker effects.");
    }
    public static int Main(string[] args)
    {
        Execute(args[0]);
        return 0;
    }
}
