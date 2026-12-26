using System;
using System.IO;
using System.Net;
using System.Runtime.InteropServices;

namespace ReflexCore.Studio
{
    // Match only the enrolled emulator family and port. One exact owner and
    // connection birth are needed even after a disconnect on the same socket.
    public static class GameXPeer
    {
        [DllImport("iphlpapi.dll")]
        static extern int GetExtendedTcpTable([Out] byte[] rows, ref int length, bool sorted, int family, int table, int flags);

        public sealed class Connection
        {
            public int OwningProcess { get; internal set; }
            public int LocalPort { get; internal set; }
            public DateTime CreationTime { get; internal set; }
            public string RemoteAddress { get; internal set; }
        }

        // Read a fresh process table at each checkpoint. Restrict results to the
        // selected emulator family, without a WMI query or a cache of stale PIDs.
        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        struct Entry
        {
            public uint Size, Usage;
            public int Pid;
            public UIntPtr Heap;
            public uint Module, Threads;
            public int Parent, Priority;
            public uint Flags;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Name;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        static extern Microsoft.Win32.SafeHandles.SafeFileHandle CreateToolhelp32Snapshot(uint flags, uint pid);
        [DllImport("kernel32.dll", SetLastError = true, ExactSpelling = true)]
        static extern bool Process32FirstW(Microsoft.Win32.SafeHandles.SafeFileHandle snapshot, ref Entry entry);
        [DllImport("kernel32.dll", SetLastError = true, ExactSpelling = true)]
        static extern bool Process32NextW(Microsoft.Win32.SafeHandles.SafeFileHandle snapshot, ref Entry entry);

        public sealed class EmulatorGroup
        {
            public int Parent { get; internal set; }
            public int[] Owners { get; internal set; }
        }

        public static EmulatorGroup Family(int selected)
        {
            if (selected <= 0) throw new ArgumentOutOfRangeException("selected");
            var family = new System.Collections.Generic.Dictionary<int, int>();
            using (var snapshot = CreateToolhelp32Snapshot(2 /* TH32CS_SNAPPROCESS */, 0))
            {
                var row = new Entry { Size = (uint)Marshal.SizeOf(typeof(Entry)) };
                if (snapshot.IsInvalid || !Process32FirstW(snapshot, ref row))
                    throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
                do
                {
                    if (String.Equals(row.Name, "crosvm.exe", StringComparison.OrdinalIgnoreCase))
                        family.Add(row.Pid, row.Parent);
                } while (Process32NextW(snapshot, ref row));
                int error = Marshal.GetLastWin32Error();
                if (error != 18 /* ERROR_NO_MORE_FILES */) throw new System.ComponentModel.Win32Exception(error);
            }
            return SelectFamily(family, selected);
        }

        internal static EmulatorGroup SelectFamily(System.Collections.Generic.Dictionary<int, int> family, int selected)
        {
            int parent;
            if (!family.TryGetValue(selected, out parent) || parent <= 0 || parent == selected || !family.ContainsKey(parent))
                throw new InvalidDataException("No developer VM");
            var owners = new System.Collections.Generic.List<int>();
            foreach (var member in family) if (member.Value == parent) owners.Add(member.Key);
            return new EmulatorGroup { Parent = parent, Owners = owners.ToArray() };
        }

        public static Connection Match(int[] owners, int port)
        {
            if (owners == null || owners.Length < 1 || port < 1 || port > 65535)
                throw new ArgumentOutOfRangeException();
            Connection found = null;
            foreach (int family in new[] { 2, 23 })
            {
                // TCP_TABLE_OWNER_MODULE_CONNECTIONS. Windows uses an 8-byte
                // aligned header and 16 module words after the creation time.
                byte[] rows = new byte[16384];
                int length;
                for (int attempt = 0; ; attempt++)
                {
                    length = rows.Length;
                    int error = GetExtendedTcpTable(rows, ref length, false, family, 7, 0);
                    if (error == 0)
                    {
                        if (length < 4 || length > rows.Length) throw new InvalidDataException();
                        break;
                    }
                    if (error != 122 || attempt >= 3 || length <= rows.Length || length > 16 * 1024 * 1024)
                        throw new InvalidDataException();
                    rows = new byte[length];
                }
                bool v4 = family == 2;
                int count = BitConverter.ToInt32(rows, 0), stride = v4 ? 160 : 192;
                if (count < 0 || count > (length - 8) / stride) throw new InvalidDataException();
                for (int i = 0, pos = 8; i < count; i++, pos += stride)
                {
                    int pid = BitConverter.ToInt32(rows, pos + (v4 ? 20 : 52));
                    if (BitConverter.ToInt32(rows, pos + (v4 ? 0 : 48)) != 5 ||
                        Port(rows, pos + (v4 ? 16 : 44)) != port || Array.IndexOf(owners, pid) < 0) continue;
                    if (found != null) throw new InvalidDataException("Multiple private connections");
                    var address = new byte[v4 ? 4 : 16];
                    Buffer.BlockCopy(rows, pos + (v4 ? 12 : 24), address, 0, address.Length);
                    long birth = BitConverter.ToInt64(rows, pos + (v4 ? 24 : 56));
                    if (birth <= 0) throw new InvalidDataException();
                    found = new Connection {
                        OwningProcess = pid,
                        LocalPort = Port(rows, pos + (v4 ? 8 : 20)),
                        CreationTime = DateTime.FromFileTimeUtc(birth),
                        RemoteAddress = new IPAddress(address).ToString()
                    };
                }
            }
            return found;
        }

        static int Port(byte[] buffer, int start) { return (buffer[start] << 8) | buffer[start + 1]; }
    }
}
