// Shared by the Studio launcher and the legacy foreground tools.
// Never take a path, command or input plan from a session token.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;

namespace ReflexCore.SharedControl
{
    public sealed class PracticeTarget : IDisposable
    {
        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] internal static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
        [DllImport("user32.dll")] static extern bool IsIconic(IntPtr window);

        const string Pattern = @"\A[a-f0-9]{32}\.[a-f0-9]{32}\.[a-f0-9]{64}\z";
        static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
        public readonly string Binding;
        readonly string folder;
        readonly Process[] owners = new Process[4];
        readonly long[] started = new long[4];
        readonly IntPtr window;
        readonly uint thread, clientPid;
        int revoked;

        static string Field(Dictionary<string, object> row, string key)
        {
            return Convert.ToString(row[key], Inv);
        }

        static long Number(Dictionary<string, object> row, string key)
        {
            long value = long.Parse(Field(row, key), NumberStyles.None, Inv);
            if (value <= 0) throw new InvalidDataException();
            return value;
        }

        static DateTime Time(string value)
        {
            DateTime stamp = DateTime.ParseExact(value, "o", Inv, DateTimeStyles.RoundtripKind);
            if (stamp.Kind != DateTimeKind.Utc) throw new InvalidDataException();
            return stamp;
        }

        static bool Fresh(DateTime stamp)
        {
            TimeSpan age = DateTime.UtcNow - stamp;
            return age >= TimeSpan.Zero && age <= TimeSpan.FromSeconds(4);
        }

        // Include the lifetime of every process and the exact host life in the
        // immutable grant. Heartbeats may advance without changing the grant.
        internal static string Describe(Dictionary<string, object> row)
        {
            var player = (Dictionary<string, object>)row["selected_player"];
            var server = (Dictionary<string, object>)row["server"];
            var actor = (Dictionary<string, object>)row["actor"];
            string session = Field(row, "session");
            string team = Field(actor, "host_team");
            DateTime stamp = Time(Field(actor, "observed_utc"));
            long port = Number(row, "port"), clientPort = Number(actor, "host_port");
            if (Field(row, "schema") != "reflexcore.cs16.lobby-status.v1" ||
                Field(row, "state") != "running" || Field(row, "configured_endpoint") != "" ||
                port < 1024 || port > 65535 || clientPort < 1024 || clientPort > 65535 ||
                Field(server, "startup_stage") != "ready" ||
                Field(server, "endpoint") != "127.0.0.1:" + port.ToString(Inv) ||
                Field(player, "state") != "sent" || Field(player, "mode") != "connected" ||
                !Fresh(stamp) || stamp < Time(Field(player, "written")) ||
                Field(actor, "schema") != "reflexcore.cs16.actor.v1" ||
                Field(actor, "actor_session") != session || Field(actor, "pilot_link") != "connected" ||
                Field(actor, "pilot_mode") != "manual" || (team != "t" && team != "ct") ||
                Number(actor, "host_userid") != Number(player, "userid") ||
                clientPort != Number(player, "client_port")) return "";

            var values = new long[] {
                Number(player, "studio_pid"), Number(player, "studio_created"),
                Number(player, "worker_pid"), Number(player, "worker_created"),
                Number(server, "server_pid"), Number(server, "server_created"), port,
                Number(player, "client_pid"), Number(player, "client_created"),
                Number(player, "client_window"), clientPort,
                Number(actor, "host_userid"), Number(actor, "host_life")
            };
            string key = team + "/" + string.Join("/", Array.ConvertAll(values, n => n.ToString(Inv)));
            using (var hash = SHA256.Create())
            {
                string digest = BitConverter.ToString(hash.ComputeHash(Encoding.ASCII.GetBytes(key)))
                    .Replace("-", "").ToLowerInvariant();
                string token = session + "." + Field(player, "id") + "." + digest;
                return Regex.IsMatch(token, Pattern) ? token : "";
            }
        }

        internal static Process Pin(Dictionary<string, object> row, string key, string name)
        {
            Process p = Process.GetProcessById(checked((int)Number(row, key + "_pid")));
            try
            {
                if (p.HasExited ||
                    p.StartTime.ToUniversalTime().ToFileTimeUtc() != Number(row, key + "_created") ||
                    !string.Equals(p.ProcessName, name, StringComparison.OrdinalIgnoreCase))
                    throw new InvalidOperationException();
                return p;
            }
            catch { p.Dispose(); throw; }
        }

        PracticeTarget(string binding)
        {
            if (!Regex.IsMatch(binding ?? "", Pattern)) throw new InvalidDataException();
            Binding = binding;
            folder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "ReflexCore", "runtime", "cs16-lobby", binding.Substring(0, 32));
            var row = Read(folder);
            if (Describe(row) != binding) throw new InvalidDataException();
            var player = (Dictionary<string, object>)row["selected_player"];
            try
            {
                owners[0] = Pin(player, "studio", "ReflexCore.StudioHost");
                owners[1] = Pin(player, "worker", "powershell");
                owners[2] = Pin((Dictionary<string, object>)row["server"], "server", "hlds");
                owners[3] = Pin(player, "client", "hl");
                for (int i = 0; i < owners.Length; i++)
                    started[i] = owners[i].StartTime.ToUniversalTime().ToFileTimeUtc();
                window = new IntPtr(Number(player, "client_window"));
                uint pid;
                thread = GetWindowThreadProcessId(window, out pid);
                clientPid = (uint)owners[3].Id;
                if (thread == 0 || pid != clientPid || !Current())
                    throw new InvalidOperationException();
            }
            catch { Dispose(); throw; }
        }

        public static PracticeTarget Bind(string token)
        {
            try { return new PracticeTarget(token); }
            catch { throw new InvalidOperationException("Reopen Shared Control from Studio for a connected private player in Manual mode."); }
        }

        static bool Changing(string folder)
        {
            return File.Exists(Path.Combine(folder, "stop.signal")) ||
                File.Exists(Path.Combine(folder, "player.request")) ||
                File.Exists(Path.Combine(folder, "pilot-link.request"));
        }

        internal static Dictionary<string, object> Read(string folder)
        {
            // The producer replaces status.json atomically. Allow one newer
            // heartbeat, never a partial read or a fallback to an old packet.
            return ReadPacket(folder, true);
        }

        static Dictionary<string, object> ReadPacket(string folder, bool retry)
        {
            string path = Path.Combine(folder, "status.json");
            var file = new FileInfo(path);
            if (Changing(folder) ||
                (File.GetAttributes(Path.GetDirectoryName(folder)) & FileAttributes.ReparsePoint) != 0 ||
                (File.GetAttributes(folder) & FileAttributes.ReparsePoint) != 0 ||
                (file.Attributes & FileAttributes.ReparsePoint) != 0 || !Fresh(file.LastWriteTimeUtc))
                throw new InvalidDataException();
            byte[] data;
            using (var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete))
            {
                if (stream.Length < 2 || stream.Length > 65536) throw new InvalidDataException();
                data = new byte[(int)stream.Length];
                for (int n = 0; n < data.Length; )
                {
                    int got = stream.Read(data, n, data.Length - n);
                    if (got == 0) throw new EndOfStreamException();
                    n += got;
                }
            }
            if (Changing(folder)) throw new InvalidDataException();
            if (File.GetLastWriteTimeUtc(path) != file.LastWriteTimeUtc)
            {
                if (retry) return ReadPacket(folder, false);
                throw new InvalidDataException();
            }
            return new JavaScriptSerializer { MaxJsonLength = 65536, RecursionLimit = 8 }
                .Deserialize<Dictionary<string, object>>(new UTF8Encoding(false, true).GetString(data));
        }

        internal static bool Matches(IntPtr window, uint thread, uint process, IntPtr observed, IntPtr foreground)
        {
            uint current;
            return window != IntPtr.Zero && window == observed && observed == foreground &&
                thread != 0 && GetWindowThreadProcessId(window, out current) == thread &&
                current == process && !IsIconic(window);
        }

        // The global input callbacks must not read a file or wait on a worker.
        internal bool Focused()
        {
            return Volatile.Read(ref revoked) == 0 &&
                Matches(window, thread, clientPid, window, GetForegroundWindow());
        }

        internal bool Revoked { get { return Volatile.Read(ref revoked) != 0; } }

        public bool Current()
        {
            if (Volatile.Read(ref revoked) != 0) return false;
            lock (owners)
            {
                try
                {
                    if (Volatile.Read(ref revoked) == 0 && Describe(Read(folder)) == Binding)
                    {
                        for (int i = 0; i < owners.Length; i++)
                        {
                            owners[i].Refresh();
                            if (owners[i].HasExited ||
                                owners[i].StartTime.ToUniversalTime().ToFileTimeUtc() != started[i])
                                throw new InvalidOperationException();
                        }
                        if (owners[3].MainWindowHandle == window && !Changing(folder) &&
                            Volatile.Read(ref revoked) == 0)
                            return true;
                    }
                }
                catch { }
                Interlocked.Exchange(ref revoked, 1);
                return false;
            }
        }

        // Focus may move while the worker status and process lifetimes are checked.
        // Never reuse an earlier foreground result, even for the same process.
        internal static bool Check(IntPtr expected, uint tid, uint pid, IntPtr observed,
            Func<IntPtr> foreground, Func<bool> current)
        {
            return Matches(expected, tid, pid, observed, foreground()) && current() &&
                Matches(expected, tid, pid, observed, foreground());
        }

        public bool Allows(IntPtr source)
        {
            return Volatile.Read(ref revoked) == 0 &&
                Check(window, thread, clientPid, source, GetForegroundWindow, Current);
        }

        public void Dispose()
        {
            Interlocked.Exchange(ref revoked, 1);
            lock (owners) foreach (Process owner in owners) if (owner != null) owner.Dispose();
        }
    }
}
