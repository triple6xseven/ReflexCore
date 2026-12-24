using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Globalization;
using System.Collections.Generic;
using System.Management;

namespace ReflexCore.Bridge
{
    // Host counters use the same Windows APIs as the diagnostics panel and zxcLagLab.
    // NVIDIA sampling loads only the library supplied by the installed driver.
    public sealed class ResourceCounters : IDisposable
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct MemoryStatus
        {
            public uint Length, Load;
            public ulong Total, Available, PageTotal, PageFree, VirtualTotal, VirtualFree, ExtendedFree;
        }

        public sealed class MemoryReading
        {
            public ulong UsedBytes { get; internal set; }
            public ulong TotalBytes { get; internal set; }
        }

        public sealed class GpuReading
        {
            public string Name { get; internal set; }
            public uint? UtilizationPercent { get; internal set; }
            public ulong? UsedBytes { get; internal set; }
            public ulong? TotalBytes { get; internal set; }
            public ulong? SharedBytes { get; internal set; }
        }

        [DllImport("kernel32.dll")]
        private static extern bool GetSystemTimes(out ulong idle, out ulong kernel, out ulong user);
        [DllImport("kernel32.dll")]
        private static extern bool GlobalMemoryStatusEx(ref MemoryStatus status);
        [DllImport("kernel32.dll")]
        private static extern ushort GetActiveProcessorGroupCount();

        private ulong previousIdle, previousTotal;
        private NvmlReader gpu;
        private WindowsGpuReader adapters;
        public bool CpuIsProcessorGroup { get; private set; }

        public ResourceCounters()
        {
            CpuIsProcessorGroup = GetActiveProcessorGroupCount() > 1;
        }

        public double? ReadCpuPercent()
        {
            ulong idle, kernel, user;
            if (!GetSystemTimes(out idle, out kernel, out user)) return null;
            ulong total = kernel + user;
            double? cpu = null;
            if (previousTotal != 0 && total > previousTotal && idle >= previousIdle)
            {
                double busy = 1.0 - (double)(idle - previousIdle) / (total - previousTotal);
                cpu = 100 * Math.Min(1, Math.Max(0, busy));
            }
            previousIdle = idle;
            previousTotal = total;
            return cpu;
        }

        public MemoryReading ReadMemory()
        {
            var status = new MemoryStatus { Length = (uint)Marshal.SizeOf(typeof(MemoryStatus)) };
            if (!GlobalMemoryStatusEx(ref status) || status.Total == 0 || status.Available > status.Total) return null;
            return new MemoryReading { UsedBytes = status.Total - status.Available, TotalBytes = status.Total };
        }

        // Call GPU reads and Dispose serially on a worker thread. NVML refers to adapter 0.
        public GpuReading ReadGpu()
        {
            return ReadGpu(true);
        }

        private GpuReading ReadGpu(bool includeMemory)
        {
            if (gpu == null) gpu = new NvmlReader();
            return gpu.Read(includeMemory);
        }

        public GpuReading[] ReadAdapters()
        {
            return ReadAdapters(true);
        }

        // The Studio footer needs utilization only, not a second WMI query
        // for dedicated/shared VRAM. Keep full sampling for the Tray.
        public uint? ReadBusiestAdapterPercent()
        {
            return GpuSamples.Busiest(ReadAdapters(false));
        }

        private GpuReading[] ReadAdapters(bool includeMemory)
        {
            if (adapters == null) adapters = new WindowsGpuReader();
            return GpuSamples.WithFallback(adapters.Read(includeMemory), includeMemory, ReadGpu);
        }

        internal static class GpuSamples
        {
            private static readonly Regex Instance = new Regex(
                @"(luid_0x[0-9a-f]{8}_0x[0-9a-f]{8})_phys_[0-9]+(?:_eng_[0-9]+)?",
                RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

            internal static GpuReading[] WithFallback(GpuReading[] readings, bool includeMemory,
                Func<bool,GpuReading> readFallback)
            {
                if (readings.Length != 0) return readings;
                var fallback = readFallback(includeMemory);
                if (fallback == null || (!fallback.UtilizationPercent.HasValue &&
                    (!includeMemory || !fallback.TotalBytes.HasValue))) return readings;
                fallback.Name = "NVIDIA";
                return new[] {fallback};
            }

            internal static uint? Busiest(GpuReading[] readings)
            {
                uint? maximum = null;
                foreach (var adapter in readings)
                {
                    if (adapter.UtilizationPercent.HasValue &&
                        (!maximum.HasValue || adapter.UtilizationPercent.Value > maximum.Value))
                        maximum = adapter.UtilizationPercent;
                }
                return maximum;
            }

            internal static void ReadWindowsCounters<T>(Dictionary<string,GpuReading> result, bool includeMemory,
                Action<string,string,Action<T>> query, Func<T,string,object> field)
            {
                if (includeMemory) query("GPUAdapterMemory","Name,DedicatedUsage,SharedUsage",row =>
                {
                    Match match=Instance.Match((string)field(row,"Name"));
                    GpuReading adapter;
                    if (!match.Success || !result.TryGetValue(match.Groups[1].Value,out adapter)) return;
                    adapter.UsedBytes=(adapter.UsedBytes??0)+Convert.ToUInt64(field(row,"DedicatedUsage"));
                    adapter.SharedBytes=(adapter.SharedBytes??0)+Convert.ToUInt64(field(row,"SharedUsage"));
                });
                // The busiest physical engine represents adapter utilization. Processes on
                // the same engine contribute to that engine's utilization, not other engines.
                var engines=new Dictionary<string,ulong>(StringComparer.OrdinalIgnoreCase);
                query("GPUEngine","Name,UtilizationPercentage",row =>
                {
                    Match match=Instance.Match((string)field(row,"Name"));
                    if (!match.Success || !result.ContainsKey(match.Groups[1].Value)) return;
                    ulong busy;
                    engines.TryGetValue(match.Value,out busy);
                    engines[match.Value]=Math.Min(100UL,busy+Convert.ToUInt64(field(row,"UtilizationPercentage")));
                });
                foreach (var engine in engines)
                {
                    var adapter=result[Instance.Match(engine.Key).Groups[1].Value];
                    adapter.UtilizationPercent=Math.Max(adapter.UtilizationPercent??0,(uint)engine.Value);
                }
            }
        }

        private sealed class WindowsGpuReader
        {
            [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
            private struct AdapterDescription
            {
                [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string Name;
                public uint Vendor, Device, Subsystem, Revision;
                public UIntPtr DedicatedVideo, DedicatedSystem, SharedSystem;
                public uint LuidLow, LuidHigh, Flags;
            }
            [DllImport("dxgi.dll")]
            private static extern int CreateDXGIFactory1(ref Guid iid, out IntPtr factory);
            [UnmanagedFunctionPointer(CallingConvention.StdCall)]
            private delegate int EnumAdapter(IntPtr factory, uint index, out IntPtr adapter);
            [UnmanagedFunctionPointer(CallingConvention.StdCall)]
            private delegate int DescribeAdapter(IntPtr adapter, out AdapterDescription description);

            private readonly Dictionary<string,AdapterDescription> devices =
                new Dictionary<string,AdapterDescription>(StringComparer.OrdinalIgnoreCase);
            private static T Method<T>(IntPtr instance, int slot) where T : class
            {
                IntPtr pointer = Marshal.ReadIntPtr(Marshal.ReadIntPtr(instance),slot * IntPtr.Size);
                return Marshal.GetDelegateForFunctionPointer(pointer,typeof(T)) as T;
            }

            internal WindowsGpuReader()
            {
                var iid = new Guid("770aae78-f26f-4dba-a829-253c83d1b387");
                IntPtr factory;
                if (CreateDXGIFactory1(ref iid,out factory) < 0) return;
                try
                {
                    var enumerate = Method<EnumAdapter>(factory,12);
                    for (uint index=0; index<32; index++)
                    {
                        IntPtr adapter;
                        if (enumerate(factory,index,out adapter)<0) break;
                        try
                        {
                            AdapterDescription value;
                            if (Method<DescribeAdapter>(adapter,10)(adapter,out value)<0 || (value.Flags&2)!=0) continue;
                            string key=String.Format(CultureInfo.InvariantCulture,"luid_0x{0:X8}_0x{1:X8}",value.LuidHigh,value.LuidLow);
                            devices[key]=value;
                        }
                        finally { Marshal.Release(adapter); }
                    }
                }
                finally { Marshal.Release(factory); }
            }

            internal GpuReading[] Read(bool includeMemory)
            {
                var result = new Dictionary<string,GpuReading>(StringComparer.OrdinalIgnoreCase);
                foreach (var device in devices)
                {
                    var info=device.Value;
                    string name=info.Name.Replace("GeForce ","").Replace("(TM)","").Replace(" Graphics","").Replace("  "," ").Trim();
                    if (name.Length>23) name=name.Substring(0,23);
                    result.Add(device.Key,new GpuReading {Name=name,TotalBytes=info.DedicatedVideo.ToUInt64()});
                }
                if (result.Count==0) return new GpuReading[0];
                GpuSamples.ReadWindowsCounters<ManagementBaseObject>(result,includeMemory,Query,
                    (row,column)=>row[column]);
                var readings=new GpuReading[result.Count];
                result.Values.CopyTo(readings,0);
                Array.Sort(readings,(a,b)=>Nullable.Compare(b.TotalBytes,a.TotalBytes));
                return readings;
            }

            private static void Query(string counter,string columns,Action<ManagementBaseObject> handle)
            {
                try
                {
                    using (var query=new ManagementObjectSearcher("SELECT "+columns+
                        " FROM Win32_PerfFormattedData_GPUPerformanceCounters_"+counter))
                    using (var rows=query.Get())
                    {
                        foreach (ManagementBaseObject row in rows)
                            using (row) { handle(row); }
                    }
                }
                catch (ManagementException) { }
                catch (COMException) { }
                catch (UnauthorizedAccessException) { }
            }
        }

        public void Dispose()
        {
            if (gpu != null) gpu.Dispose();
        }

        private sealed class NvmlReader : IDisposable
        {
            [StructLayout(LayoutKind.Sequential)]
            private struct Utilization
            {
                public uint Gpu, Memory;
            }
            [StructLayout(LayoutKind.Sequential)]
            private struct Memory
            {
                public ulong Total, Free, Used;
            }
            [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
            private delegate int Simple();
            [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
            private delegate int GetDevice(uint index, out IntPtr device);
            [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
            private delegate int GetUtilization(IntPtr device, out Utilization value);
            [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
            private delegate int GetMemory(IntPtr device, out Memory value);
            [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
            private static extern IntPtr LoadLibraryExW(string path, IntPtr reserved, uint flags);
            [DllImport("kernel32.dll", CharSet = CharSet.Ansi, ExactSpelling = true)]
            private static extern IntPtr GetProcAddress(IntPtr module, string name);
            [DllImport("kernel32.dll")]
            private static extern bool FreeLibrary(IntPtr module);

            private const uint SearchDllDirectory = 0x100;
            private const uint SearchSystem32 = 0x800;
            private IntPtr module, device;
            private Simple shutdown;
            private GetUtilization utilization;
            private GetMemory memory;
            private bool initialized;

            internal NvmlReader()
            {
                try
                {
                    var paths = new[] {
                        Path.Combine(Environment.SystemDirectory, "nvml.dll"),
                        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "NVIDIA Corporation", "NVSMI", "nvml.dll")
                    };
                    foreach (string path in paths)
                    {
                        if (!Path.IsPathRooted(path) || !File.Exists(path)) continue;
                        module = LoadLibraryExW(path, IntPtr.Zero, SearchDllDirectory | SearchSystem32);
                        if (module != IntPtr.Zero) break;
                    }
                    if (module == IntPtr.Zero) return;

                    var init = Export<Simple>("nvmlInit_v2");
                    shutdown = Export<Simple>("nvmlShutdown");
                    var handle = Export<GetDevice>("nvmlDeviceGetHandleByIndex_v2");
                    utilization = Export<GetUtilization>("nvmlDeviceGetUtilizationRates");
                    memory = Export<GetMemory>("nvmlDeviceGetMemoryInfo");
                    if (init == null || shutdown == null || handle == null || (utilization == null && memory == null)) return;
                    initialized = init() == 0;
                    if (initialized && handle(0, out device) != 0) device = IntPtr.Zero;
                }
                finally
                {
                    if (device == IntPtr.Zero) Dispose();
                }
            }

            private T Export<T>(string name) where T : class
            {
                IntPtr address = GetProcAddress(module, name);
                return address == IntPtr.Zero ? null : Marshal.GetDelegateForFunctionPointer(address, typeof(T)) as T;
            }

            internal GpuReading Read(bool includeMemory)
            {
                var reading = new GpuReading();
                if (device == IntPtr.Zero) return reading;
                Utilization busy;
                if (utilization != null && utilization(device, out busy) == 0 && busy.Gpu <= 100)
                    reading.UtilizationPercent = busy.Gpu;
                Memory ram;
                if (includeMemory && memory != null && memory(device, out ram) == 0 && ram.Total > 0 && ram.Used <= ram.Total)
                {
                    reading.TotalBytes = ram.Total;
                    reading.UsedBytes = ram.Used;
                }
                return reading;
            }

            public void Dispose()
            {
                if (initialized) shutdown();
                if (module != IntPtr.Zero) FreeLibrary(module);
                initialized = false;
                module = IntPtr.Zero;
                device = IntPtr.Zero;
            }
        }
    }

}
