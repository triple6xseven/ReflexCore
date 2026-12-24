using System;
using System.Collections.Generic;
using ReflexCore.Bridge;

public static class ResourceCountersFixture
{
    const string A = "luid_0x00000000_0x00000001";
    const string B = "luid_0x00000000_0x00000002";
    const string Unknown = "luid_0x00000000_0x00000003";
    static void Check(bool condition, string message) { if (!condition) throw new Exception(message); }
    static Dictionary<string,object> Row(string name, params object[] fields)
    {
        var row = new Dictionary<string,object> { { "Name", name } };
        for (int i=0;i<fields.Length;i+=2) row.Add((string)fields[i],fields[i+1]);
        return row;
    }
    static Dictionary<string,ResourceCounters.GpuReading> Devices()
    {
        return new Dictionary<string,ResourceCounters.GpuReading>(StringComparer.OrdinalIgnoreCase) {
            { A,new ResourceCounters.GpuReading { Name="A",TotalBytes=1000 } },
            { B,new ResourceCounters.GpuReading { Name="B",TotalBytes=2000 } }
        };
    }
    static ResourceCounters.GpuReading[] Sample(bool memory, bool missingEngine, out int memoryCalls, out int engineCalls)
    {
        var devices=Devices(); int mem=0, eng=0;
        ResourceCounters.GpuSamples.ReadWindowsCounters<Dictionary<string,object>>(devices,memory,
            (counter,columns,emit)=> {
                if (counter=="GPUAdapterMemory") {
                    ++mem; Check(columns=="Name,DedicatedUsage,SharedUsage","memory columns");
                    emit(Row(A+"_phys_0","DedicatedUsage",10UL,"SharedUsage",20UL));
                    emit(Row(A+"_phys_1","DedicatedUsage",30UL,"SharedUsage",40UL));
                    emit(Row(B+"_phys_0","DedicatedUsage",0UL,"SharedUsage",0UL));
                    emit(Row(Unknown+"_phys_0")); // unknown row must not read numeric fields
                } else {
                    ++eng; Check(counter=="GPUEngine" && columns=="Name,UtilizationPercentage","engine columns");
                    if (missingEngine) return;
                    emit(Row("pid_1_"+A+"_phys_0_eng_0","UtilizationPercentage",30UL));
                    emit(Row("pid_2_"+A.ToUpperInvariant()+"_phys_0_eng_0","UtilizationPercentage",45UL));
                    emit(Row(A+"_phys_0_eng_1","UtilizationPercentage",60UL));
                    emit(Row(B+"_phys_0_eng_0","UtilizationPercentage",0UL));
                    emit(Row(Unknown+"_phys_0_eng_0"));
                    emit(Row("unrecognized"));
                }
            },(row,column)=>row[column]);
        memoryCalls=mem;engineCalls=eng;
        return new[] {devices[A],devices[B]};
    }
    public static void Run()
    {
        int memory,engine;
        var full=Sample(true,false,out memory,out engine);
        Check(memory==1 && engine==1,"full sampling requests both providers");
        Check(full[0].UsedBytes==40 && full[0].SharedBytes==60 && full[0].TotalBytes==1000,"full memory aggregation");
        Check(full[1].UsedBytes==0 && full[1].SharedBytes==0,"known zero memory");
        Check(full[0].UtilizationPercent==75 && full[1].UtilizationPercent==0,"per-engine sum then maximum");
        var light=Sample(false,false,out memory,out engine);
        Check(memory==0 && engine==1,"utilization requests no memory provider");
        Check(!light[0].UsedBytes.HasValue && !light[0].SharedBytes.HasValue,"omitted memory is not zero");
        Check(ResourceCounters.GpuSamples.Busiest(light)==ResourceCounters.GpuSamples.Busiest(full),"utilization parity");
        var capped=Devices();
        ResourceCounters.GpuSamples.ReadWindowsCounters<Dictionary<string,object>>(capped,false,
            (counter,columns,emit)=> {
                Check(counter=="GPUEngine","clamp fixture requested memory");
                emit(Row(B+"_phys_0_eng_0","UtilizationPercentage",80UL));
                emit(Row("pid_2_"+B+"_phys_0_eng_0","UtilizationPercentage",50UL));
                emit(Row(A+"_phys_0_eng_0","UtilizationPercentage",70UL));
            },(row,column)=>row[column]);
        double? display=ResourceCounters.GpuSamples.Busiest(new[] {capped[A],capped[B]});
        Check(display==100 && capped[B].UtilizationPercent==100,"clamp and maximum across adapters");
        var unavailable=Sample(false,true,out memory,out engine);
        Check(!ResourceCounters.GpuSamples.Busiest(unavailable).HasValue && memory==0 && engine==1,"missing utilization is unknown");
        int fallback=0;
        var chosen=ResourceCounters.GpuSamples.WithFallback(unavailable,false,mode=>{++fallback;return null;});
        Check(fallback==0 && Object.ReferenceEquals(chosen,unavailable),"DXGI without utilization must not invoke fallback");
        chosen=ResourceCounters.GpuSamples.WithFallback(unavailable,true,mode=>{++fallback;return null;});
        Check(fallback==0 && Object.ReferenceEquals(chosen,unavailable),"full DXGI keeps null utilization too");
        var empty=new ResourceCounters.GpuReading[0];
        chosen=ResourceCounters.GpuSamples.WithFallback(empty,false,mode=>{Check(!mode,"light fallback intent");++fallback;return new ResourceCounters.GpuReading {UtilizationPercent=0};});
        Check(fallback==1 && chosen.Length==1 && chosen[0].Name=="NVIDIA" && ResourceCounters.GpuSamples.Busiest(chosen)==0,"known zero fallback");
        chosen=ResourceCounters.GpuSamples.WithFallback(empty,true,mode=>{Check(mode,"full fallback intent");return new ResourceCounters.GpuReading {TotalBytes=42};});
        Check(chosen.Length==1 && chosen[0].TotalBytes==42 && !ResourceCounters.GpuSamples.Busiest(chosen).HasValue,"full memory-only fallback preserved");
        chosen=ResourceCounters.GpuSamples.WithFallback(empty,true,mode=>new ResourceCounters.GpuReading {UtilizationPercent=42,TotalBytes=100,UsedBytes=60});
        Check(chosen.Length==1 && chosen[0].TotalBytes==100 && chosen[0].UsedBytes==60 && ResourceCounters.GpuSamples.Busiest(chosen)==42,"full combined fallback");
        chosen=ResourceCounters.GpuSamples.WithFallback(empty,false,mode=>new ResourceCounters.GpuReading {UtilizationPercent=42});
        Check(ResourceCounters.GpuSamples.Busiest(chosen)==42,"light positive fallback");
        chosen=ResourceCounters.GpuSamples.WithFallback(empty,false,mode=>new ResourceCounters.GpuReading {TotalBytes=100});
        Check(chosen.Length==0 && !ResourceCounters.GpuSamples.Busiest(chosen).HasValue,"light memory-only fallback has no utilization");
        chosen=ResourceCounters.GpuSamples.WithFallback(empty,false,mode=>new ResourceCounters.GpuReading());
        Check(chosen.Length==0 && !ResourceCounters.GpuSamples.Busiest(chosen).HasValue,"absent light fallback");
        chosen=ResourceCounters.GpuSamples.WithFallback(empty,false,mode=>null);
        Check(chosen.Length==0,"absent provider");
        Console.WriteLine("ResourceCountersFixture: PASS (full WMI 2 queries; light 1; fallback and null/zero parity)");
    }
}
