using System;
using System.Linq;

namespace ReflexCore.Studio;

// Presentation only. The owner and GX1 contract still decide what may run.
// A step is highlighted only while there is evidence for it.
internal sealed class PracticePresentation
{
    internal int Stage { get; private set; } = -1;
    internal string Status { get; private set; } = "Waiting for a request";
    internal string Comparison { get; private set; } = "";
    internal int Observed { get; private set; }
    internal int Total { get; private set; }
    int[] costs;

    internal void Begin(bool bridge, bool readOnly)
    {
        Stage = 0;
        Status = readOnly ? "Read only" : bridge ? "Bridge  ·  One local request" : "Studio  ·  One local request";
        costs = null;
        Comparison = "";
        Observed = Total = 0;
    }

    internal void Observe(GameXUpdate update)
    {
        var v = update.Numbers;
        switch (update.Kind)
        {
            case "onField": case "army": case "search": case "survey":
                Status = update.Text;
                break;
            case "approach":
                Stage = 1;
                Total = v[2] == 0 ? 0 : v[5];
                Status = v[2] == 0 ? update.Text : $"Private village  ·  {v[2]:N0} candidates";
                Comparison = update.Text;
                break;
            case "flight":
                Comparison = update.Text;
                break;
            case "push":
                Comparison = update.Text;
                Stage = 2;
                Status = update.Text;
                break;
            case "order": case "siege":
            case "escort": case "tracking": case "hero": case "aid": case "shortcut":
            case "vanguard": case "follow": case "guard":
                Stage = 2;
                Status = update.Text;
                break;
            case "label":
                Stage = 2;
                Status = update.Text;
                break;
            case "deployed":
                Stage = 2;
                Observed = v[0];
                Status = update.Text;
                break;
            case "response":
                Comparison = update.Text;
                break;
            case "monitor": case "pulse": case "meter": case "reinforced":
                if (update.Kind == "monitor") Stage = 3;
                Status = update.Text;
                break;
            case "routes":
                Stage = 1;
                costs = v;
                break;
            case "plan":
            case "ranked":
                Stage = 1;
                if (costs == null || v[0] < 1 || v[0] > costs.Length) break;
                int value = costs[v[0] - 1];
                int next = costs.Where((c, i) => i != v[0] - 1).Min();
                string source = update.Kind == "plan" ? "Local model" : "Rust";
                string margin = value == next ? "Tied for lowest cost" : value < next ?
                    $"{next - value} below the next route" : $"{value - next} above the lowest cost";
                Comparison = $"{source} chose {v[0]} {(v[0] == 1 ? "group" : "groups")}  ·  {margin}";
                break;
            case "executing":
                Stage = 2;
                Total = update.Exercise == 1 ? 59 : 26;
                break;
            case "applied":
            case "ended":
                Observed = v[0];
                if (update.Kind == "ended") Stage = 3;
                break;
            case "watching":
                Stage = 3;
                break;
        }
    }

    internal void End(bool stopped, bool finalScore, bool completed)
    {
        Stage = -1;
        Status = stopped ? "Stopped" : finalScore ? "Final screen confirmed" :
            completed ? "Request complete" : "No final confirmation";
    }
}
