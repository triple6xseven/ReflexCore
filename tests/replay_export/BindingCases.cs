using System;
using System.Collections;
using System.Diagnostics;
using System.Drawing;
using System.Reflection;

// Windows PowerShell 5.1 Add-Type entry point. Exercise the real Studio types
// using synthetic observations. No provider, window or input device is used.
public sealed class ReplayExportBindingCases
{
    const BindingFlags Members = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance;
    readonly Type observation, source, take, step, op, state;
    readonly Rectangle client = new Rectangle(-320, 100, 640, 320);
    readonly Rectangle button = new Rectangle(24, 132, 90, 32);
    int checks;

    ReplayExportBindingCases(Assembly studio)
    {
        observation = studio.GetType("ReflexCore.Studio.ReplayExportObservation", true);
        source = studio.GetType("ReflexCore.Vision.VisionWindowSource", true);
        take = studio.GetType("ReflexCore.Studio.ReplayTake", true);
        step = studio.GetType("ReflexCore.Studio.ReplayStep", true);
        op = studio.GetType("ReflexCore.Studio.ReplayOp", true);
        state = studio.GetType("ReflexCore.Studio.ReplayExportState", true);
    }

    static object Make(Type type, params object[] args)
    {
        return Activator.CreateInstance(type, Members, null, args, null);
    }

    object Seen(int pid = 4321, int hwnd = 42, long birth = 5, int generation = 1,
        Rectangle? area = null, Rectangle? window = null, uint dpi = 96, int surface = 7,
        int rootId = 12, int actionId = 13, int stateId = 14, long? start = null)
    {
        var bound = Make(source, pid, new IntPtr(hwnd), birth, "");
        return Make(observation, bound, generation, window ?? client, dpi, area ?? button, surface,
            new[] { rootId }, new[] { actionId }, new[] { stateId }, start ?? Stopwatch.GetTimestamp());
    }

    void Check(bool passed, string name)
    {
        if (!passed) throw new InvalidOperationException("Export binding regression: " + name);
        ++checks;
    }

    bool Same(object preview, object fresh)
    {
        return (bool)observation.GetMethod("SameTarget", Members).Invoke(preview, new[] { fresh });
    }

    bool Demonstrates(object seen, params object[] samples)
    {
        var recorded = Make(take);
        take.GetProperty("Width").SetValue(recorded, client.Width);
        take.GetProperty("Height").SetValue(recorded, client.Height);
        var steps = (IList)take.GetProperty("Steps").GetValue(recorded);
        foreach (var sample in samples) steps.Add(sample);
        return (bool)observation.GetMethod("MatchesDemonstration", Members).Invoke(seen, new[] { recorded });
    }

    object Sample(string kind, int x, int surface = 7)
    {
        var sample = Make(step);
        step.GetProperty("Op").SetValue(sample, Enum.Parse(op, kind));
        step.GetProperty("X").SetValue(sample, x);
        step.GetProperty("Y").SetValue(sample, button.Top + 4);
        step.GetProperty("Surface").SetValue(sample, surface);
        return sample;
    }

    public static int Run(Assembly studio)
    {
        var cases = new ReplayExportBindingCases(studio);
        cases.Verify();
        return cases.checks;
    }

    void Verify()
    {
        object first = Seen(), fresh = Seen();
        Check(Same(first, fresh), "same target on a new reading");
        Check(!Same(first, first) && !Same(fresh, first), "duplicate and reordered readings");
        Check(!Same(first, Seen(start: Stopwatch.GetTimestamp() - Stopwatch.Frequency)), "expired observation");
        Check(!Same(first, Seen(pid: 4322)), "process replaced");
        Check(!Same(first, Seen(hwnd: 43)), "window replaced");
        Check(!Same(first, Seen(birth: 6)), "PID reused");
        Check(!Same(first, Seen(generation: 2)), "binding revoked");
        Check(!Same(first, Seen(dpi: 144)), "DPI changed");
        Check(!Same(first, Seen(window: new Rectangle(-319, 100, 640, 320))), "window moved");
        Check(!Same(first, Seen(window: new Rectangle(-320, 100, 641, 320))), "client resized");
        Check(!Same(first, Seen(rootId: 99)), "provider root replaced");
        Check(!Same(first, Seen(actionId: 99)), "button replaced");
        Check(!Same(first, Seen(stateId: 99)), "report indicator replaced");
        Check(!Same(first, Seen(surface: 3)), "native surface changed");
        var swapped = new Rectangle(126, button.Y, button.Width, button.Height);
        object moved = Seen(area: swapped);
        Check(!Same(first, moved) && Same(moved, Seen(area: swapped)), "new preview required after swap");

        var down = Sample("Press", 30);
        var up = Sample("Release", 31);
        Check(Demonstrates(first, down, up), "demonstrated Export");
        Check(Demonstrates(first, down, Sample("Move", 31), up), "incidental in-button motion");
        Check(!Demonstrates(moved, down, up), "old position now points to Preview");
        Check(!Demonstrates(first, down, Sample("Move", 120), up), "drag outside button");
        Check(!Demonstrates(first, down, Sample("Release", 30, 8)), "release on other surface");
        Check(!Demonstrates(first, down, up, down, up), "second action");
        Check(!Demonstrates(first, Sample("Wheel", 30), up), "wheel action");
        Check(!Demonstrates(first, down), "incomplete action");
        foreach (string result in new[] { "Unknown", "Ambiguous", "Refused" })
        {
            object denied = Make(observation, Enum.Parse(state, result), "fixture");
            Check(!Same(first, denied) && !Same(denied, Seen()) && !Demonstrates(denied, down, up), result);
        }
    }
}
