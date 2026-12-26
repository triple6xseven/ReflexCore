using System;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32;

internal static class ShellRegistration
{
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string UninstallKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall";

    private static string Key(InstallRecord record) { return "ReflexCore." + record.Id; }
    private static string Launcher(string root) { return Path.Combine(root, "ReflexCore.exe"); }
    private static string Uninstaller(string root) { return Path.Combine(root, "ReflexCore-Uninstall.exe"); }
    private static string StartCommand(string root)
    {
        return InstallPath.Quote(Path.Combine(Environment.SystemDirectory, "wscript.exe")) + " //B " +
            InstallPath.Quote(Path.Combine(root, @"tools\Start-ReflexCore-TrayHidden.vbs"));
    }

    private static string ShortPath(Environment.SpecialFolder folder, InstallRecord record)
    {
        return Path.Combine(Environment.GetFolderPath(folder), "ReflexCore (" + record.Id.Substring(0, 8) + ").lnk");
    }

    private static void UseShortcut(string file, Action<dynamic> action)
    {
        object shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        object link = null;
        try
        {
            link = ((dynamic)shell).CreateShortcut(file);
            action(link);
        }
        finally
        {
            if (link != null) Marshal.FinalReleaseComObject(link);
            Marshal.FinalReleaseComObject(shell);
        }
    }

    private static bool OwnsLink(string root, string file)
    {
        if (!InstallPath.Exists(file)) return false;
        if ((File.GetAttributes(file) & FileAttributes.ReparsePoint) != 0) return false;
        bool owned = false;
        UseShortcut(file, link => owned = String.Equals((string)link.TargetPath, Launcher(root), StringComparison.OrdinalIgnoreCase));
        return owned;
    }

    private static void SetLink(string root, Environment.SpecialFolder folder, InstallRecord record, bool enable)
    {
        string file = ShortPath(folder, record);
        if (InstallPath.Exists(file) && !OwnsLink(root, file))
        {
            if (enable) throw new IOException("An unrelated shortcut already uses this installer's shortcut name.");
            return;
        }
        if (!enable)
        {
            File.Delete(file);
            return;
        }
        UseShortcut(file, link =>
        {
            link.TargetPath = Launcher(root);
            link.WorkingDirectory = root;
            link.IconLocation = Launcher(root) + ",0";
            link.Save();
        });
        ReflexCore.Studio.StudioTaskbar.RegisterShortcut(file);
    }

    internal static void Validate(string root, InstallRecord record)
    {
        foreach (var folder in new[] { Environment.SpecialFolder.DesktopDirectory, Environment.SpecialFolder.Programs })
        {
            // The Desktop itself may be redirected. An existing shortcut must still resolve to this launcher.
            string file = ShortPath(folder, record);
            if (File.Exists(file))
            {
                if ((File.GetAttributes(file) & FileAttributes.ReparsePoint) != 0)
                    throw new IOException("An installation shortcut is a linked file.");
                bool owned = false;
                UseShortcut(file, link => owned = String.Equals((string)link.TargetPath, Launcher(root), StringComparison.OrdinalIgnoreCase));
                if (!owned) throw new IOException("An unrelated shortcut already uses this installer's shortcut name.");
            }
        }
        using (var run = Registry.CurrentUser.OpenSubKey(RunKey))
        {
            var command = run == null ? null : run.GetValue(Key(record)) as string;
            if (command != null && command != StartCommand(root))
                throw new IOException("An unrelated startup entry uses this installation identifier.");
        }
        using (var entry = Registry.CurrentUser.OpenSubKey(UninstallKey + "\\" + Key(record)))
        {
            if (entry != null && !String.Equals(entry.GetValue("InstallLocation") as string, root, StringComparison.OrdinalIgnoreCase))
                throw new IOException("An unrelated uninstall entry uses this installation identifier.");
        }
    }

    internal static void Apply(string root, InstallRecord record)
    {
        Validate(root, record);
        SetLink(root, Environment.SpecialFolder.DesktopDirectory, record, record.Desktop);
        SetLink(root, Environment.SpecialFolder.Programs, record, record.StartMenu);
        using (var run = Registry.CurrentUser.CreateSubKey(RunKey))
        {
            if (record.Startup) run.SetValue(Key(record), StartCommand(root));
            else if (String.Equals(run.GetValue(Key(record)) as string, StartCommand(root), StringComparison.Ordinal))
                run.DeleteValue(Key(record), false);
        }
        using (var entry = Registry.CurrentUser.CreateSubKey(UninstallKey + "\\" + Key(record)))
        {
            entry.SetValue("InstallLocation", root);
            entry.SetValue("DisplayName", "ReflexCore");
            entry.SetValue("DisplayVersion", record.Version);
            entry.SetValue("Publisher", "ReflexCore contributors");
            entry.SetValue("DisplayIcon", Launcher(root));
            entry.SetValue("UninstallString", InstallPath.Quote(Uninstaller(root)));
            entry.SetValue("NoModify", 1);
            entry.SetValue("NoRepair", 1);
        }
    }

    internal static void Clear(string root, InstallRecord record)
    {
        SetLink(root, Environment.SpecialFolder.DesktopDirectory, record, false);
        SetLink(root, Environment.SpecialFolder.Programs, record, false);
        using (var run = Registry.CurrentUser.OpenSubKey(RunKey, true))
            if (run != null && String.Equals(run.GetValue(Key(record)) as string, StartCommand(root), StringComparison.Ordinal))
                run.DeleteValue(Key(record), false);
        using (var parent = Registry.CurrentUser.OpenSubKey(UninstallKey, true))
        {
            if (parent == null) return;
            bool owned;
            using (var entry = parent.OpenSubKey(Key(record)))
                owned = entry != null && String.Equals(entry.GetValue("InstallLocation") as string, root, StringComparison.OrdinalIgnoreCase);
            if (owned) parent.DeleteSubKey(Key(record), false);
        }
    }
}
