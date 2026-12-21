using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace ReflexCore.CS16
{
    public static class OwnerConsole
    {
        [StructLayout(LayoutKind.Explicit, Size = 20)]
        struct InputRecord
        {
            [FieldOffset(0)] internal ushort Kind;
            [FieldOffset(4)] internal int KeyDown;
            [FieldOffset(8)] internal ushort RepeatCount;
            [FieldOffset(10)] internal ushort VirtualKey;
            [FieldOffset(14)] internal ushort Character;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool AttachConsole(uint processId);

        [DllImport("kernel32.dll", SetLastError = true)]
        static extern bool FreeConsole();

        [DllImport("kernel32.dll", SetLastError = true)]
        static extern uint GetConsoleProcessList([Out] uint[] ids, uint count);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern SafeFileHandle CreateFile(string path, uint access, uint share, IntPtr security,
            uint creation, uint flags, IntPtr template);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern bool WriteConsoleInput(SafeFileHandle input, InputRecord[] records,
            uint count, out uint written);

        public static void ReleasePrivateWorkerConsole()
        {
            // Windows PowerShell may allocate a console even when Studio starts it hidden.
            // Only release a console whose sole member is this worker.
            uint sender;
            using (var worker = Process.GetCurrentProcess()) sender = (uint)worker.Id;
            var ids = new uint[2];
            uint attached = GetConsoleProcessList(ids, (uint)ids.Length);
            if (attached != 0 && (attached != 1 || ids[0] != sender || !FreeConsole()))
                throw new InvalidOperationException("The Studio worker cannot release its private console.");
        }

        public static void RunMatchConfig(Process server, bool status)
        {
            // The caller holds the exact child process handle until it stops the match.
            if (server.HasExited)
                throw new InvalidOperationException("The owned Reflex match has exited.");
            uint child = (uint)server.Id;
            ReleasePrivateWorkerConsole();
            if (!AttachConsole(child))
            {
                int error = Marshal.GetLastWin32Error();
                throw new Win32Exception(error, "Could not attach to the owned HLDS console (Windows error " + error + ").");
            }

            try
            {
                uint sender;
                using (var worker = Process.GetCurrentProcess()) sender = (uint)worker.Id;
                var ids = new uint[2];
                if (GetConsoleProcessList(ids, (uint)ids.Length) != ids.Length ||
                    Array.IndexOf(ids, child) < 0 || Array.IndexOf(ids, sender) < 0 || server.HasExited)
                    throw new InvalidOperationException("The HLDS console is not exclusively owned by this match.");

                const uint GenericWrite = 0x40000000, ReadWriteShare = 3, OpenExisting = 3;
                using (var input = CreateFile("CONIN$", GenericWrite, ReadWriteShare, IntPtr.Zero,
                                              OpenExisting, 0, IntPtr.Zero))
                {
                    if (input.IsInvalid)
                        throw new Win32Exception(Marshal.GetLastWin32Error(), "Could not open the owned HLDS console input.");
                    string command = status ? "exec rc_owner_match_status.cfg\r" : "exec rc_owner_match_roster.cfg\r";
                    var records = new InputRecord[command.Length];
                    for (int i = 0; i < command.Length; ++i)
                    {
                        records[i].Kind = 1;
                        records[i].KeyDown = 1;
                        records[i].RepeatCount = 1;
                        records[i].VirtualKey = char.IsLetterOrDigit(command[i]) ? char.ToUpperInvariant(command[i]) :
                                                command[i] == '\r' ? (ushort)13 : (ushort)0;
                        records[i].Character = command[i];
                    }
                    uint written;
                    if (server.HasExited || !WriteConsoleInput(input, records, (uint)records.Length, out written) ||
                        written != records.Length)
                        throw new InvalidOperationException("The full owned HLDS console command could not be submitted.");
                }
            }
            finally { FreeConsole(); }
        }
    }
}
