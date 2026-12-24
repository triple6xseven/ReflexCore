// Owned child and headless verifier for the same transport used by Studio.
using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

static class StudioPipeFixture
{
    static string ReadWireLine(StreamReader input, string[] args)
    {
        string line = input.ReadLine();
        File.WriteAllText("fixture-input", "argc=" + args.Length + ", length=" + (line == null ? -1 : line.Length) +
            ", leading_bom=" + (line != null && line.Length > 0 && line[0] == '\uFEFF'));
        return line;
    }

    static int Child(string[] args)
    {
        // The native protocol is raw UTF-8. Do not silently hide a BOM.
        using (var input = new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false, true), false))
            return ReadRequest(args, input);
    }

    static int ReadRequest(string[] args, StreamReader input)
    {
        if (args.Length == 2 && args[0] == "shelf" && args[1] == "inspect" &&
            File.Exists("shelf-blocked"))
        {
            Thread.Sleep(6500);
            if (ReadWireLine(input, args) == null) return 2;
            Console.Write("late");
            return 0;
        }
        if (args.Length == 2 && args[0] == "handoff" && args[1] == "--preview-selection")
        {
            if (File.Exists("delay-before-read")) Thread.Sleep(6500);
            string request = ReadWireLine(input, args);
            if (request == null || request.Length != 16383) return 2;
            Console.Write("complete");
            return 0;
        }
        string mode = ReadWireLine(input, args);
        if (mode == "lease")
        {
            File.WriteAllText("lease-open", "waiting");
            if (input.Read() != -1) return 2;
            Console.Out.Write("settled");
        }
        else if (mode == "exact") Console.Out.Write("abcd");
        else if (mode == "large-out" || mode == "large-err" || mode == "rank")
        {
            TextWriter stream = mode == "large-out" ? Console.Out : Console.Error;
            string chunk = new string('x', 8192);
            for (int i = 0; i < 128; i++) stream.Write(chunk);
            stream.Flush();
            if (mode != "large-out") Console.Out.Write("abcd");
        }
        else return 2;
        Console.Out.Flush();
        File.WriteAllText("drained-" + mode, "finished");
        return 0;
    }

    static void CheckMediaDeadline(MethodInfo method, string root, bool cancel)
    {
        // A maximum-size Shelf reference exceeds the usual Windows pipe.
        using (var stop = new CancellationTokenSource())
        {
            var bytes = Encoding.UTF8.GetBytes(new string('a', 8192) + "\n");
            var timing = Stopwatch.StartNew();
            if (cancel) stop.CancelAfter(300);
            var reply = (Task<string>)method.Invoke(null, new object[] { root, "shelf-inspect",
                bytes, 128, cancel ? 10000 : 450, stop.Token });
            try
            {
                reply.GetAwaiter().GetResult();
                throw new Exception("Accepted a late Shelf reply.");
            }
            catch (OperationCanceledException) { if (!cancel || !stop.IsCancellationRequested) throw; }
            catch (IOException) { if (cancel) throw; }
            if (timing.ElapsedMilliseconds >= 6000) throw new Exception("Waited for a blocked Shelf reader.");
        }
    }

    static int Main(string[] args)
    {
        if (args.Length != 3 || args[0] != "test") return Child(args);
        // .NET Framework's Process.Start opens stdin with Console.InputEncoding
        // and immediately flushes its preamble. Unlike the normal Studio WinExe,
        // this console driver can inherit UTF-8 codepage 65001 from the CI host.
        // Keep the codepage but remove its preamble in this fixture process only.
        Console.WriteLine("Fixture console codepage=" + Console.InputEncoding.CodePage +
            ", preamble_bytes=" + Console.InputEncoding.GetPreamble().Length);
        if (Console.InputEncoding.GetPreamble().Length != 0)
        {
            if (Console.InputEncoding.CodePage != Encoding.UTF8.CodePage)
                throw new Exception("Unexpected fixture console encoding.");
            Console.InputEncoding = new UTF8Encoding(false);
            if (Console.InputEncoding.GetPreamble().Length != 0)
                throw new Exception("Could not suppress the fixture console preamble.");
        }
        var library = Assembly.LoadFrom(args[1]);
        var type = library.GetType("ReflexCore.Studio.MediaWorkerTransport", true);
        var method = type.GetMethod("MediaReply", BindingFlags.Static | BindingFlags.NonPublic);
        string root = args[2];
        string witness = Path.Combine(root, "fixture-input");
        Func<string> observed = () => File.Exists(witness) ? File.ReadAllText(witness) : "no owned input marker";
        foreach (string mode in new[] { "exact", "large-out", "large-err", "rank" })
        {
            if (File.Exists(Path.Combine(root, "drained-" + mode))) throw new Exception("Stale fixture marker.");
            File.Delete(witness);
            bool refused = false;
            string reply = null;
            var output = (Task<string>)method.Invoke(null, new object[] { root,
                mode == "rank" ? "media-rank" : "shelf-inspect",
                Encoding.UTF8.GetBytes(mode + "\n"), 4, 5000, CancellationToken.None });
            try { reply = output.GetAwaiter().GetResult(); }
            catch (IOException) { refused = true; }
            catch (InvalidDataException) { refused = true; }
            bool valid = mode == "exact" || mode == "rank";
            if (!File.Exists(Path.Combine(root, "drained-" + mode)))
                throw new Exception(mode + ": finite output was not drained before retirement (" + observed() + ").");
            if (valid ? refused || reply != "abcd" : !refused || reply != null)
                throw new Exception(mode + ": wrong protocol result.");
            Console.WriteLine("PASS " + mode);
        }
        var blocked = Path.Combine(root, "shelf-blocked");
        File.WriteAllText(blocked, "fixture");
        CheckMediaDeadline(method, root, false);
        CheckMediaDeadline(method, root, true);
        File.Delete(blocked);
        using (var stop = new CancellationTokenSource())
        {
            var receipt = (Task<string>)method.Invoke(null, new object[] { root, "save-png",
                Encoding.UTF8.GetBytes("lease\n"), 128, 10000, stop.Token });
            var time = Stopwatch.StartNew();
            while (!File.Exists(Path.Combine(root, "lease-open")) && time.ElapsedMilliseconds < 5000)
                Thread.Sleep(15);
            if (!File.Exists(Path.Combine(root, "lease-open"))) throw new Exception("No publication lease.");
            stop.Cancel();
            if (receipt.GetAwaiter().GetResult() != "settled") throw new Exception("Lost publication receipt.");
        }
        Console.WriteLine("PASS blocked Shelf input, cancellation and pending publication receipt");
        var folder = library.GetType("ReflexCore.Studio.FolderWorker", true).GetMethod("Request");
        string json = "\"" + new string('x', 16381) + "\""; // Exactly 16 KiB with newline.
        object[] request = { root, "handoff --preview-selection", json, CancellationToken.None, null, null };
        File.Delete(witness);
        if ((string)folder.Invoke(null, request) != "complete")
            throw new Exception("Maximum-size preview failed (" + observed() + ").");
        File.WriteAllText(Path.Combine(root, "delay-before-read"), "owned");
        if (folder.Invoke(null, request) != null) throw new Exception("Accepted a preview after the five-second deadline.");
        Console.WriteLine("PASS maximum-size preview and late-reader refusal");
        return 0;
    }
}
