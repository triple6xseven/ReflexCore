// Owned child and headless verifier for the same transport used by Studio.
using System;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

static class StudioPipeFixture
{
    static int Child(string[] args)
    {
        if (args.Length == 2 && args[0] == "handoff" && args[1] == "--preview-selection")
        {
            if (File.Exists("delay-before-read")) Thread.Sleep(6500);
            string request = Console.ReadLine();
            if (request == null || request.Length != 16383) return 2;
            Console.Write("complete");
            return 0;
        }
        string mode = Console.ReadLine();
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
        var library = Assembly.LoadFrom(args[1]);
        var type = library.GetType("ReflexCore.Studio.MediaWorkerTransport", true);
        var method = type.GetMethod("MediaReply", BindingFlags.Static | BindingFlags.NonPublic);
        string root = args[2];
        foreach (string mode in new[] { "exact", "large-out", "large-err", "rank" })
        {
            if (File.Exists(Path.Combine(root, "drained-" + mode))) throw new Exception("Stale fixture marker.");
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
                throw new Exception(mode + ": finite output was not drained before retirement.");
            if (valid ? refused || reply != "abcd" : !refused || reply != null)
                throw new Exception(mode + ": wrong protocol result.");
            Console.WriteLine("PASS " + mode);
        }
        var folder = library.GetType("ReflexCore.Studio.FolderWorker", true).GetMethod("Request");
        string json = "\"" + new string('x', 16381) + "\""; // Exactly 16 KiB with newline.
        object[] request = { root, "handoff --preview-selection", json, CancellationToken.None, null, null };
        if ((string)folder.Invoke(null, request) != "complete") throw new Exception("Maximum-size preview failed.");
        File.WriteAllText(Path.Combine(root, "delay-before-read"), "owned");
        if (folder.Invoke(null, request) != null) throw new Exception("Accepted a preview after the five-second deadline.");
        Console.WriteLine("PASS maximum-size preview and late-reader refusal");
        return 0;
    }
}
