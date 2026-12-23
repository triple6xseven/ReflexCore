// Compiled into a disposable helper and, separately, into the test assembly.
// Never opens a real capture session or requires an interactive foreground window.
using System;
using System.Diagnostics;
using System.IO;
using System.Threading;

public static class PacketFixture
{
    internal static long Now()
    {
        return (long)(Stopwatch.GetTimestamp() * (10000000.0 / Stopwatch.Frequency));
    }

    public static void Main()
    {
        string mode = Environment.GetEnvironmentVariable("RV_TEST");
        long start = Now();
        using (var step = EventWaitHandle.OpenExisting(Environment.GetEnvironmentVariable("RV_NEXT")))
        using (var output = new BinaryWriter(Console.OpenStandardOutput()))
        {
            for (int i = 1; i <= (mode == "idle-storage" ? 9 : 8) && step.WaitOne(8000); ++i)
            {
                long generation = i, sequence = i, time = Now();
                int width = 160, height = 96;
                uint status = 0, magic = 0x31465652;
                if (mode == "preview") generation = i <= 3 ? 1 : i <= 5 ? 2 : 3;
                bool delayed = mode == "pending-preview" || mode == "expired-preview";
                if (i == 1 && mode == "expired-preview") time -= 10000000;
                if (i == 2)
                {
                    if (mode == "clean-eof") return;
                    if (mode == "prefix-eof") { output.Write((ushort)0x5652); return; }
                    if (mode == "header-eof") { output.Write(magic); output.Write(status); return; }
                    if (delayed) { status = 1; sequence = generation = 1; time = width = height = 0; }
                    if (mode == "magic") magic = 0;
                    if (mode == "generation") generation = 0;
                    if (mode == "sequence") sequence = 1;
                    if (mode == "time") time = start - 1;
                    if (mode == "future") time += 30000000L;
                    if (mode == "size") { generation = 1; width = 161; }
                    if (mode == "reset-eof" || mode == "geometry-eof" || mode == "geometry-stall")
                    {
                        status = mode == "reset-eof" ? 7u : 6u;
                        sequence = 1;
                        time = width = height = 0;
                    }
                    if (mode == "heartbeat" || mode == "gap" || mode == "reset" || mode == "lost")
                    {
                        status = mode == "reset" ? 7u : mode == "lost" ? 3u : 1u;
                        if (status == 1) generation = 1;
                        if (mode != "gap") sequence = 1;
                        time = width = height = 0;
                    }
                }
                if (i == 3 && mode == "reset") { sequence = 2; generation = 2; }
                if (delayed && i == 3) { sequence = 2; generation = 1; }
                if (delayed && i == 4) { status = 7; sequence = generation = 2; time = width = height = 0; }
                if (mode == "idle-storage")
                {
                    generation = 1;
                    if (i >= 3 && i <= 6)
                    {
                        status = 1;
                        sequence = 2;
                        time = width = height = 0;
                    }
                    if (i == 7) sequence = 3;
                    if (i == 8) { generation = 2; sequence = 4; width = 32; height = 16; }
                }
                if (mode == "idle-ocr")
                {
                    generation = i <= 3 ? 1 : 2;
                    if (i == 3 || i == 4)
                    {
                        status = i == 3 ? 1u : 7u;
                        sequence = 2;
                        time = width = height = 0;
                    }
                }
                output.Write(magic); output.Write(status);
                output.Write(width); output.Write(height);
                output.Write(generation); output.Write(sequence); output.Write(time);
                if (status == 0)
                {
                    var bytes = new byte[width * height * 4];
                    bytes[0] = bytes[bytes.Length - 1] = (byte)i;
                    if (i == 2 && mode == "pixels-eof") { output.Write(bytes, 0, bytes.Length - 1); return; }
                    output.Write(bytes);
                }
                output.Flush();
                if (i == 2 && (mode == "reset-eof" || mode == "geometry-eof")) return;
            }
        }
    }
}
