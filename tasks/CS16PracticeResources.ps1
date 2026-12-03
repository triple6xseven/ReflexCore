# Resource admission and reporting shared by owned approach fixtures.
function Write-PracticeReceipt([string]$Path, $Value) {
    $temporary = $Path + '.pending-' + [guid]::NewGuid().ToString('N')
    try {
        $json = ConvertTo-Json -InputObject $Value -Depth 9
        [IO.File]::WriteAllText($temporary, $json, [Text.UTF8Encoding]::new($false))
        if ([IO.File]::Exists($Path)) { [IO.File]::Replace($temporary, $Path, [NullString]::Value) }
        else { [IO.File]::Move($temporary, $Path) }
    } finally { [IO.File]::Delete($temporary) }
}

# Use the same Windows counters as neural_runtime::local_resource_headroom.
# Compile the interop once while initializing the fixture, before starting HLDS.
if(-not ('ReflexCore.PracticeHeadroom' -as [type])){
    Add-Type -TypeDefinition @"
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

namespace ReflexCore {
    public static class PracticeHeadroom {
        [StructLayout(LayoutKind.Sequential)]
        private struct PerformanceInformation {
            public uint Size;
            public UIntPtr CommitTotal, CommitLimit, CommitPeak, PhysicalTotal, PhysicalAvailable;
            public UIntPtr SystemCache, KernelTotal, KernelPaged, KernelNonpaged, PageSize;
            public uint HandleCount, ProcessCount, ThreadCount;
        }

        [DllImport("psapi.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool GetPerformanceInfo(out PerformanceInformation data, uint size);

        public static long[] ReadMiB() {
            PerformanceInformation data;
            if (!GetPerformanceInfo(out data, (uint)Marshal.SizeOf(typeof(PerformanceInformation)))) {
                throw new Win32Exception(Marshal.GetLastWin32Error());
            }
            ulong committed = data.CommitTotal.ToUInt64();
            ulong limit = data.CommitLimit.ToUInt64();
            ulong pageBytes = data.PageSize.ToUInt64();
            if (pageBytes == 0 || data.PhysicalTotal.ToUInt64() == 0) {
                throw new InvalidOperationException("Invalid Windows memory counters.");
            }
            return new long[] {
                checked((long)(data.PhysicalAvailable.ToUInt64() * pageBytes / 1048576)),
                checked((long)((limit >= committed ? limit - committed : 0) * pageBytes / 1048576))
            };
        }
    }
}
"@
}
function Get-PracticeHeadroom {
    $available, $commit = [ReflexCore.PracticeHeadroom]::ReadMiB()
    [pscustomobject]@{available_mib=$available; commit_free_mib=$commit}
}

function Get-PracticeResourceSample([string]$Phase, [Diagnostics.Stopwatch]$Clock, [int[]]$OwnedIds = @()) {
    $memory = Get-PracticeHeadroom
    $groups = @(Get-Process -ErrorAction SilentlyContinue | Group-Object ProcessName | ForEach-Object {
        [pscustomobject]@{
            process = $_.Name
            count = $_.Count
            private_mib = [math]::Round(($_.Group.PrivateMemorySize64 | Measure-Object -Sum).Sum / 1MB, 2)
            working_mib = [math]::Round(($_.Group.WorkingSet64 | Measure-Object -Sum).Sum / 1MB, 2)
        }
    })
    $owned = @()
    if ($OwnedIds.Count -gt 0) {
        $owned = @(Get-Process -Id $OwnedIds -ErrorAction SilentlyContinue | ForEach-Object {
            [pscustomobject]@{
                process = $_.ProcessName
                private_mib = [math]::Round($_.PrivateMemorySize64 / 1MB, 2)
                working_mib = [math]::Round($_.WorkingSet64 / 1MB, 2)
                cpu_s = [math]::Round($_.TotalProcessorTime.TotalSeconds, 3)
            }
        })
    }
    [pscustomobject]@{
        phase = $Phase
        elapsed_s = [math]::Round($Clock.Elapsed.TotalSeconds, 3)
        available_mib = $memory.available_mib
        commit_free_mib = $memory.commit_free_mib
        top_private = @($groups | Sort-Object private_mib -Descending | Select-Object -First 8)
        relevant = @($groups | Where-Object process -Match '^(cargo|rustc|link|cl|amxxpc|ollama.*|llama.*|hlds|hl|cstrike|reflex.*|codex|ChatGPT|robocopy)$' | Sort-Object process)
        owned = $owned
    }
}

function Assert-PracticeAdmission($Sample, [switch]$Preflight) {
    # The steady-state hard floors match the learning contract.
    $ram = if ($Preflight) { 2048 } else { 1536 }
    $commit = if ($Preflight) { 2560 } else { 2048 }
    if ($Sample.available_mib -lt $ram -or $Sample.commit_free_mib -lt $commit) {
        throw "Resource admission refused in $($Sample.phase): available RAM $($Sample.available_mib)/$ram MiB, commit headroom $($Sample.commit_free_mib)/$commit MiB."
    }
    $overlap = @($Sample.relevant | Where-Object process -Match '^(cargo|rustc|link|cl|hl|cstrike|ollama_llama_server|llama-server|reflex-vision-capture)$')
    if ($overlap.Count) {
        throw ('Owned practice deferred for active work: ' + ($overlap.process -join ', '))
    }
}
