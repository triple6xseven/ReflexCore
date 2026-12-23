// Owned child and headless verifier for the same transport used by Studio.
using System;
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
        if (args.Length == 2 && args[0] == "handoff" && args[1] == "--preview-selection")
        {
            if (File.Exists("delay-before-read")) Thread.Sleep(6500);
            string request = ReadWireLine(input, args);
            if (request == null || request.Length != 16383) return 2;
            Console.Write("complete");
            return 0;
        }
        string mode = ReadWireLine(input, args);
        if (mode == "exact") Console.Out.Write("abcd");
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
