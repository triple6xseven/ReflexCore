using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using Microsoft.Win32.SafeHandles;

namespace ReflexCore.Bridge
{
    public enum SupervisorRole { Tray, Studio }
    public enum SupervisorCommand { Stop, Exit, Overview, Agent, Models, Diagnostics, Shelf }

    // The global mutex excludes duplicate UI owners. A private endpoint binds
    // local signals to one role, runtime root, process lifetime and generation.
    public sealed class SupervisorEndpoint : IDisposable
    {
        const string Schema = "reflexcore.supervisor.v1";
        const int RecordLimit = 256;
        public const int StudioStartupMs = 2000;
        readonly Dictionary<SupervisorCommand,EventWaitHandle> signals =
            new Dictionary<SupervisorCommand,EventWaitHandle>();
        static readonly SupervisorCommand[] TrayCommands = { SupervisorCommand.Stop, SupervisorCommand.Exit };
        static readonly SupervisorCommand[] StudioCommands = {
            SupervisorCommand.Exit, SupervisorCommand.Overview, SupervisorCommand.Agent,
            SupervisorCommand.Models, SupervisorCommand.Diagnostics, SupervisorCommand.Shelf
        };
        static readonly Encoding Utf8 = new UTF8Encoding(false, true);

        [StructLayout(LayoutKind.Sequential)]
        struct DirectoryId
        {
            public ulong Volume, Low, High;
        }
        [StructLayout(LayoutKind.Sequential)]
        struct AttributeTag
        {
            public uint Attributes, Tag;
        }

        [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
        static extern SafeFileHandle CreateFile(string path, uint access, uint share, IntPtr security,
            uint creation, uint flags, IntPtr template);

        [DllImport("kernel32.dll", SetLastError=true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        static extern bool GetFileInformationByHandleEx(SafeFileHandle file, int kind,
            out DirectoryId information, uint size);
        [DllImport("kernel32.dll", EntryPoint="GetFileInformationByHandleEx", SetLastError=true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        static extern bool GetAttributesByHandle(SafeFileHandle file, int kind,
            out AttributeTag information, uint size);

        static SupervisorCommand[] Commands(SupervisorRole role)
        {
            if (role == SupervisorRole.Tray) return TrayCommands;
            if (role == SupervisorRole.Studio) return StudioCommands;
            throw new ArgumentOutOfRangeException("role");
        }

        static string Root(string value)
        {
            string path = Path.GetFullPath(value);
            return path.Length > Path.GetPathRoot(path).Length ? path.TrimEnd('\\', '/') : path;
        }

        static string Marker(string root, SupervisorRole role)
        {
            return Path.Combine(root, "data", "bridge", "supervisor-" + role + ".txt");
        }

        static string RootKey(string root)
        {
            const uint readAttributes = 0x80, readAndWriteSharing = 3, openExisting = 3;
            const uint openDirectoryAndReparsePoint = 0x02200000;
            const int attributeTagInfo = 9, fileIdInfo = 18;
            const uint directoryAttribute = (uint)FileAttributes.Directory;
            const uint directoryOrAlias = directoryAttribute | (uint)FileAttributes.ReparsePoint;
            using (var directory = CreateFile(root, readAttributes, readAndWriteSharing, IntPtr.Zero,
                openExisting, openDirectoryAndReparsePoint, IntPtr.Zero))
            {
                AttributeTag attributes;
                DirectoryId id;
                if (directory.IsInvalid ||
                    !GetAttributesByHandle(directory, attributeTagInfo, out attributes, (uint)Marshal.SizeOf(typeof(AttributeTag))) ||
                    (attributes.Attributes & directoryOrAlias) != directoryAttribute ||
                    !GetFileInformationByHandleEx(directory, fileIdInfo, out id, (uint)Marshal.SizeOf(typeof(DirectoryId))) ||
                    (id.Low == 0 && id.High == 0)) throw new IOException("Supervisor root identity is unavailable.");
                using (var sha = SHA256.Create())
                {
                    var identity = String.Format(CultureInfo.InvariantCulture, "{0:x16}{1:x16}{2:x16}|{3}",
                        id.Volume, id.Low, id.High, root.ToUpperInvariant());
                    return BitConverter.ToString(sha.ComputeHash(Utf8.GetBytes(identity))).Replace("-", "");
                }
            }
        }

        static string Signal(string key, SupervisorRole role, Guid generation, SupervisorCommand command)
        {
            return @"Local\ReflexCore-" + role + "-" + key + "-" + generation.ToString("N") + "-" + command;
        }

        public Guid Generation { get; private set; }

        public SupervisorEndpoint(string rootPath, SupervisorRole role)
        {
            var commands = Commands(role);
            string root = Root(rootPath);
            string key = RootKey(root);
            Guid generation = Generation = Guid.NewGuid();
            try
            {
                foreach (var command in commands)
                {
                    bool created;
                    var signal = new EventWaitHandle(false, EventResetMode.AutoReset,
                        Signal(key, role, generation, command), out created);
                    if (!created)
                    {
                        signal.Dispose();
                        throw new IOException("Supervisor generation already exists.");
                    }
                    signals.Add(command, signal);
                }
                using (var process = Process.GetCurrentProcess())
                {
                    var record = String.Join(" ", Schema, process.Id.ToString(CultureInfo.InvariantCulture),
                        process.StartTime.ToUniversalTime().Ticks.ToString(CultureInfo.InvariantCulture),
                        generation.ToString("N"));
                    Publish(Marker(root, role), record);
                }
            }
            catch
            {
                Dispose();
                throw;
            }
        }

        internal static void Publish(string path, string record)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            string temp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                File.WriteAllText(temp, record, Utf8);
                if (File.Exists(path)) File.Replace(temp, path, null);
                else File.Move(temp, path);
            }
            finally { if (File.Exists(temp)) File.Delete(temp); }
        }

        public bool Consume(SupervisorCommand command)
        {
            EventWaitHandle signal;
            return signals.TryGetValue(command, out signal) && signal.WaitOne(0);
        }

        public sealed class Target
        {
            enum SignalUse { Probe, Set, Reset }
            readonly string root, key;
            readonly SupervisorRole role;
            readonly int processId;
            readonly long processStart;
            readonly Guid generation;
            public Guid Generation { get { return generation; } }

            internal Target(string root, string key, SupervisorRole role, int processId, long processStart, Guid generation)
            {
                this.root = root; this.key = key; this.role = role; this.processId = processId;
                this.processStart = processStart; this.generation = generation;
            }

            bool Use(SupervisorCommand command, SignalUse operation)
            {
                if (Array.IndexOf(Commands(role), command) < 0) return false;
                try
                {
                    if (operation != SignalUse.Probe && RootKey(root) != key) return false;
                    using (var owner = Process.GetProcessById(processId))
                    using (var caller = Process.GetCurrentProcess())
                    {
                        if (owner.HasExited || owner.SessionId != caller.SessionId ||
                            owner.StartTime.ToUniversalTime().Ticks != processStart) return false;
                        using (var signal = EventWaitHandle.OpenExisting(Signal(key, role, generation, command),
                            EventWaitHandleRights.Modify))
                        {
                            if (operation == SignalUse.Set) return signal.Set();
                            if (operation == SignalUse.Reset) return signal.Reset();
                            return true;
                        }
                    }
                }
                catch (ArgumentException) { return false; }
                catch (InvalidOperationException) { return false; }
                catch (System.ComponentModel.Win32Exception) { return false; }
                catch (UnauthorizedAccessException) { return false; }
                catch (WaitHandleCannotBeOpenedException) { return false; }
                catch (IOException) { return false; }
            }

            public bool IsLive() { return Use(SupervisorCommand.Exit, SignalUse.Probe); }
            public bool Request(SupervisorCommand command) { return Use(command, SignalUse.Set); }
            public bool WithdrawExit() { return Use(SupervisorCommand.Exit, SignalUse.Reset); }
        }

        // Only a second Studio launcher waits. The owner acquires its mutex
        // before publishing its events. Never delay tray Stop or Exit here.
        public static Target ResolveStartingStudio(string rootPath)
        {
            var elapsed = Stopwatch.StartNew();
            for (;;)
            {
                var owner = Resolve(rootPath, SupervisorRole.Studio);
                if (owner != null || elapsed.ElapsedMilliseconds >= StudioStartupMs) return owner;
                Thread.Sleep(40);
            }
        }

        public static Target Resolve(string rootPath, SupervisorRole role)
        {
            try
            {
                var root = Root(rootPath);
                using (var input = new FileStream(Marker(root, role), FileMode.Open, FileAccess.Read,
                    FileShare.Read | FileShare.Delete))
                using (var reader = new BinaryReader(input, Utf8))
                {
                    var bytes = reader.ReadBytes(RecordLimit + 1);
                    if (bytes.Length > RecordLimit) return null;
                    var fields = Utf8.GetString(bytes).Split(' ');
                    int processId;
                    long processStart;
                    Guid generation;
                    if (fields.Length != 4 || fields[0] != Schema ||
                        !Int32.TryParse(fields[1], NumberStyles.None, CultureInfo.InvariantCulture, out processId) ||
                        !Int64.TryParse(fields[2], NumberStyles.None, CultureInfo.InvariantCulture, out processStart) ||
                        !Guid.TryParseExact(fields[3], "N", out generation)) return null;
                    var target = new Target(root, RootKey(root), role, processId, processStart, generation);
                    return target.IsLive() ? target : null;
                }
            }
            catch (IOException) { return null; }
            catch (UnauthorizedAccessException) { return null; }
            catch (ArgumentException) { return null; }
        }

        public void Dispose()
        {
            // A stale marker is harmless once its uniquely named signals close.
            foreach (var signal in signals.Values) signal.Dispose();
            signals.Clear();
        }
    }
}
