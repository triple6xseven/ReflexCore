using System;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;

internal static class ReflexCoreLauncher
{
    [STAThread]
    private static void Main()
    {
        try
        {
            string root = AppDomain.CurrentDomain.BaseDirectory;
            string studio = Path.Combine(root, "ui", "bin", "Release", "net48", "ReflexCore.StudioHost.exe");
            if (File.Exists(studio))
            {
                using (Process.Start(new ProcessStartInfo(studio, "\"" + root.TrimEnd(Path.DirectorySeparatorChar) + "\"")
                    { WorkingDirectory = root, UseShellExecute = false })) { }
                return;
            }
            string entry = Path.Combine(root, "tools", "ReflexCore-ControlCenter.ps1");
            if (!File.Exists(entry))
                throw new FileNotFoundException("ReflexCore Studio could not be found.");
            string shell = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe");
            Process.Start(new ProcessStartInfo
            {
                FileName = shell,
                Arguments = "-NoProfile -STA -ExecutionPolicy Bypass -File \"" + entry + "\"",
                WorkingDirectory = root,
                UseShellExecute = false,
                CreateNoWindow = true
            });
        }
        catch (Exception error)
        {
            MessageBox.Show(error.Message, "ReflexCore", MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
    }
}
