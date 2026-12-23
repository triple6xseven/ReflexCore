using System;
using System.Collections.Generic;
using System.IO;
using ReflexCore.Bridge;

namespace ReflexCore.Studio;

static class WidgetSettings
{
    internal static readonly string Folder = Environment.GetEnvironmentVariable("REFLEXCORE_COMPANION_DIRECTORY") ?? Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ReflexCore", "companion3d");

    internal static Dictionary<string, object> Defaults() => new()
    {
        ["model"] = "", ["mode"] = "taskbar", ["x"] = -1, ["y"] = -1, ["zoom"] = 1.0,
        ["edition"] = "nocturne", ["midnight_stockings"] = false, ["sit_style"] = "swing", ["intensity"] = 1.0, ["magic"] = true, ["window_magnet_enabled"] = true, ["window_magnet"] = 1.0, ["msaa"] = 2,
        ["custom_outfit"] = "lunar", ["custom_hair"] = "lunar", ["custom_head"] = "lunar", ["custom_stockings"] = false,
        ["legwear_den"] = 40, ["legwear_color"] = "dark", ["custom_legwear_den"] = 40, ["custom_legwear_color"] = "dark",
        ["physics"] = true, ["gravity"] = 900, ["walk_speed"] = 58, ["hair"] = true,
        ["stockings"] = true, ["animate"] = true, ["bubble"] = true, ["bubble_style"] = "glass",
        ["top"] = true, ["fullscreen_overlay"] = false, ["clickthrough"] = false, ["fps"] = 30, ["poll_ms"] = 450, ["app_start"] = false,
        ["windows_notifications"] = false, ["classic_opacity"] = 0.94, ["classic_host"] = true, ["classic_gpu"] = true,
        ["classic_gpu_names"] = true, ["classic_ollama"] = true, ["classic_clickthrough"] = false
    };

    internal static Dictionary<string, object> Read(string path)
    {
        try { return WidgetPreferences.ReadStored(path); }
        catch (IOException) { return new Dictionary<string, object>(); }
        catch (UnauthorizedAccessException) { return new Dictionary<string, object>(); }
        catch (ArgumentException) { return new Dictionary<string, object>(); }
    }

    internal static Dictionary<string, object> Load()
    {
        var defaults = Defaults();
        var saved = Read(Path.Combine(Folder, "settings.json"));
        if (!saved.ContainsKey("classic_clickthrough"))
        {
            var legacy = new FileInfo(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "ReflexCore", "companion", "classic-v1.txt"));
            try
            {
                if (legacy.Exists && legacy.Length < 128)
                    defaults["classic_clickthrough"] = File.ReadAllText(legacy.FullName).StartsWith("1,", StringComparison.Ordinal);
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
        foreach (var pair in saved)
            if (defaults.ContainsKey(pair.Key)) defaults[pair.Key] = pair.Value;
        return defaults;
    }

    internal static string String(IDictionary<string, object> values, string key, string fallback = "") =>
        values.TryGetValue(key, out var value) && value is string text && text.Length <= 1024 ? text : fallback;

    internal static bool Bool(IDictionary<string, object> values, string key, bool fallback = false) =>
        values.TryGetValue(key, out var value) && value is bool flag ? flag : fallback;

    internal static double Number(IDictionary<string, object> values, string key, double fallback)
    {
        if (!values.TryGetValue(key, out var value)) return fallback;
        double result;
        switch (value)
        {
            case int integer: result = integer; break;
            case long large: result = large; break;
            case uint unsigned: result = unsigned; break;
            case double floating: result = floating; break;
            case decimal precise: result = (double)precise; break;
            default: return fallback;
        }
        return Double.IsNaN(result) || Double.IsInfinity(result) ? fallback : result;
    }

    internal static void Save(IDictionary<string, object> values, IEnumerable<string> changed, string filename = "settings.json")
    {
        WidgetPreferences.Merge(Path.Combine(Folder, filename), merged =>
        {
            foreach (string key in changed) merged[key] = values[key];
        });
    }

    internal static void Write(string path, string value, bool replace = true) => WidgetPreferences.Write(path, value, replace);
}
