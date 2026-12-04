using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    Expander BuildLocalListen(StackPanel panel)
    {
        var area = new StackPanel();
        var disclosure = new Expander { Header = "My match · New Game", Content = area };
        Space(panel, disclosure, 8);
        var status = Detail("Use F9 for your own player in a private Dust II match. Choose Start local teammate for a separate teammate and Learning.");
        Space(area, status, 6);
        var row = new WrapPanel();
        Space(area, row, 4);
        string client = "", map = "", revision = "", profile = "", session = "";
        DateTime connected = DateTime.MinValue;
        FileStream owner = null;
        Process selected = null;
        bool serverModuleObserved = false;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        Button current = null, prepare = null, launch = null, disconnect = null;
        var savedClient = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ReflexCore", "cs16-lobby-client.txt");

        void Release(string message)
        {
            timer.Stop();
            if (owner != null)
            {
                try
                {
                    var lease = Path.Combine(profile, "pilot-lease.txt");
                    if (File.Exists(lease) && SmallListenFile(lease, 34) == session) File.Delete(lease);
                }
                catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException) { }
                owner.Dispose();
                owner = null;
            }
            selected?.Dispose();
            selected = null;
            serverModuleObserved = false;
            session = "";
            prepare.IsEnabled = current.IsEnabled = true;
            launch.IsEnabled = profile.Length != 0;
            disconnect.IsEnabled = false;
            status.Text = message;
        }

        void Tick()
        {
            try
            {
                if (selected == null || selected.HasExited)
                {
                    Release("The selected game has closed.");
                    return;
                }
                var stop = Path.Combine(projectRoot, "data", "bridge", "global-stop.signal");
                if (File.GetLastWriteTimeUtc(stop) >= connected)
                {
                    Release("Stopped by Studio. Manual control.");
                    return;
                }
                var lease = Path.Combine(profile, "pilot-lease.txt");
                CheckListenPath(lease);
                if (SmallListenFile(lease, 34) != session) throw new IOException("The listen session changed. Reconnect from Studio.");
                File.SetLastWriteTimeUtc(lease, DateTime.UtcNow);
                string path = Path.Combine(profile, "pilot-status.txt");
                var age = DateTime.UtcNow - File.GetLastWriteTimeUtc(path);
                var packet = new Dictionary<string, string>(StringComparer.Ordinal);
                if (age >= TimeSpan.Zero && age <= TimeSpan.FromSeconds(3))
                {
                    foreach (var line in SmallListenFile(path, 1024).Split('\n'))
                    {
                        var fields = line.TrimEnd('\r').Split('=');
                        if (fields.Length != 2 || packet.ContainsKey(fields[0])) continue;
                        packet.Add(fields[0], fields[1]);
                    }
                }
                string Field(string key) => packet.TryGetValue(key, out var value) ? value : "";
                if (Field("schema") != "reflexcore.cs16.listen-pilot.v1" || Field("session") != session)
                {
                    serverModuleObserved = false;
                    status.Text = "Waiting for the local server. In New Game choose " + map +
                        ". If CS was already open without this profile, close it and use Launch or reconnect.";
                    return;
                }
                if (!serverModuleObserved)
                {
                    string expectedHost = Path.Combine(profile, "amxmodx", "dlls", "amxmodx_mm.dll");
                    string expectedMovement = Path.Combine(profile, "reflexcore_pilot_mm.dll");
                    selected.Refresh();
                    var loaded = LocalGameModules.Read(selected);
                    if (!loaded.Contains(expectedHost, StringComparer.OrdinalIgnoreCase) ||
                        (File.Exists(expectedMovement) && !loaded.Contains(expectedMovement, StringComparer.OrdinalIgnoreCase)))
                    {
                        status.Text = "Waiting for the prepared server module in the selected CS process.";
                        return;
                    }
                    serverModuleObserved = true;
                }
                if (!int.TryParse(Field("host_userid"), out int player) || player <= 0)
                {
                    status.Text = "Listen server connected. Join T or CT as the local host.";
                    return;
                }
                bool samePlayer = Field("host_userid") == Field("pilot_userid") &&
                    int.TryParse(Field("host_life"), out int life) && life > 0 && Field("host_life") == Field("pilot_life");
                string prefix = "Player #" + player + " · " + map;
                if (samePlayer && (Field("pilot_mode") == "pending" || Field("pilot_mode") == "active"))
                {
                    if (Field("pilot_mode") == "active" && int.TryParse(Field("pilot_applied"), out int applied) && applied > 0)
                        status.Text = "Autopilot active · " + prefix + " · Press F9 to return to manual.";
                    else
                        status.Text = "Autopilot requested · " + prefix + " · Waiting for the game movement step. F9 cancels.";
                    return;
                }
                string code = Field("pilot_reason");
                string reason = code == "f9" ? "Released with F9" :
                    Regex.IsMatch(code, "^[a-z_]{1,32}$") ? code.Replace('_', ' ') : "unknown";
                status.Text = "Manual · " + prefix + " · " + (Field("pilot_reason") == "adapter_missing"
                    ? "Install a Studio build with the compatible movement adapter, then prepare this profile again."
                    : reason + ". Press F9 while alive to take over.");
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException || ex is InvalidOperationException || ex is Win32Exception)
            { Release(ex.Message); }
        }
        timer.Tick += (_, _) => Tick();

        void PrepareClient(string path)
        {
            string image = Path.GetFullPath(path);
            CheckListenPath(image);
            if (!File.Exists(image) || !Path.GetFileName(image).Equals("hl.exe", StringComparison.OrdinalIgnoreCase))
                throw new IOException("Choose the primary CS installation with Prepare my client…");
            status.Text = "Preparing " + image + "…";
            prepare.IsEnabled = current.IsEnabled = launch.IsEnabled = false;
            profile = "";
            var script = Path.Combine(projectRoot, "tools", "Prepare-CS16ListenProfile.ps1");
            var args = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File " +
                Cs16LobbySession.Quote(script) + " -Client " + Cs16LobbySession.Quote(image);
            RunLocalPlayCommand(Cs16LobbySession.PowerShell, args, TimeSpan.FromSeconds(45), result =>
            {
                prepare.IsEnabled = current.IsEnabled = true;
                var fields = result.Output.Trim().Split(' ');
                if (result.ExitCode != 0 || fields.Length != 2 || !Regex.IsMatch(fields[0], "^[a-f0-9]{64}$") ||
                    (fields[1] != "de_dust2" && fields[1] != "de_reflex_dust2"))
                {
                    string detail = result.Output.Trim();
                    status.Text = detail.StartsWith("Profile unavailable.", StringComparison.Ordinal) && detail.Length <= 240
                        ? detail : "Profile unavailable. Check that the selected client and the qualified local lobby are installed.";
                    return;
                }
                client = image;
                revision = fields[0];
                map = fields[1];
                profile = Path.Combine(Path.GetDirectoryName(client), "cstrike", "addons", "reflexlisten", revision);
                launch.IsEnabled = true;
                status.Text = "Ready. " + image + " · Launch or reconnect opens private " + map +
                    " when CS is closed. An open client stays in its current match. A client started without the profile needs one restart.";
            });
        }
        current = LivingButton("Use current CS client", () =>
        {
            try
            {
                var all = Process.GetProcessesByName("hl").Concat(Process.GetProcessesByName("cstrike")).ToArray();
                string path;
                try
                {
                    var ordinary = all.Where(IsOrdinaryCs).ToArray();
                    if (ordinary.Length > 1) throw new IOException("Multiple ordinary games are open. Use Prepare my client… to choose one.");
                    path = ordinary.SingleOrDefault()?.MainModule.FileName;
                }
                finally { foreach (var process in all) process.Dispose(); }
                if (string.IsNullOrEmpty(path))
                    path = WidgetSettings.String(WidgetSettings.Read(Path.Combine(projectRoot, "data", "settings", "cs16-practice.json")), "client_exe");
                if (string.IsNullOrEmpty(path) && File.Exists(savedClient)) path = SmallListenFile(savedClient, 4096).Trim();
                if (string.IsNullOrEmpty(path)) throw new IOException("Open your CS client or select it with Prepare my client…");
                PrepareClient(path);
            }
            catch (Exception ex) when (ex is IOException || ex is InvalidOperationException || ex is UnauthorizedAccessException || ex is Win32Exception || ex is ArgumentException)
            { status.Text = ex.Message; }
        });
        prepare = LivingButton("Prepare my client…", () =>
        {
            var picker = new OpenFileDialog { Filter = "GoldSrc client (hl.exe)|hl.exe", Title = "Choose your primary CS client" };
            try
            {
                if (File.Exists(savedClient)) picker.FileName = SmallListenFile(savedClient, 4096).Trim();
                if (picker.ShowDialog(this) == true) PrepareClient(picker.FileName);
            }
            catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException || ex is ArgumentException)
            { status.Text = ex.Message; }
        });
        launch = LivingButton("Launch or reconnect", () =>
        {
            try
            {
                // Reconnect only to a single ordinary process from the exact selected image.
                // An already running, unprepared game stays in its current match.
                var all = Process.GetProcessesByName("hl").Concat(Process.GetProcessesByName("cstrike")).ToArray();
                try
                {
                    var ordinary = all.Where(IsOrdinaryCs).ToArray();
                    var matches = ordinary.Where(p => string.Equals(p.MainModule.FileName, client, StringComparison.OrdinalIgnoreCase)).ToArray();
                    if (ordinary.Length != 0 && matches.Length != 1)
                        throw new IOException("Select the running primary hl.exe. Close extra primary clients before reconnecting.");
                    CheckListenPath(profile);
                    string lockPath = Path.Combine(profile, "pilot-owner.lock");
                    CheckListenPath(lockPath);
                    owner = File.Open(lockPath, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None);
                    session = Guid.NewGuid().ToString("N");
                    connected = DateTime.UtcNow;
                    string lease = Path.Combine(profile, "pilot-lease.txt");
                    CheckListenPath(lease);
                    WidgetSettings.Write(lease, session);
                    if (matches.Length == 1) selected = matches[0];
                    else
                    {
                        BackupListenKeys(client);
                        string rel = "addons/reflexlisten/" + revision;
                        string args = "-game cstrike -insecure -nomaster -dll " + rel + "/metamod/dlls/metamod.dll" +
                            " +localinfo mm_pluginsfile " + rel + "/meta.ini +localinfo amxx_cfg " + rel + "/core.ini" +
                            " +localinfo rc_listen_profile " + revision + " +ip 127.0.0.1 +sv_lan 1 +exec reflexcore_lobby.cfg" +
                            " +maxplayers 10 +map " + map;
                        selected = Process.Start(new ProcessStartInfo(client, args)
                        { UseShellExecute = false, WorkingDirectory = Path.GetDirectoryName(client) });
                    }
                }
                finally { foreach (var process in all) if (process != selected) process.Dispose(); }
                prepare.IsEnabled = current.IsEnabled = launch.IsEnabled = false;
                disconnect.IsEnabled = true;
                Tick();
                if (owner != null) timer.Start();
            }
            catch (Exception ex) when (ex is IOException || ex is Win32Exception || ex is InvalidOperationException || ex is UnauthorizedAccessException)
            { Release(ex.Message); }
        });
        disconnect = LivingButton("Disconnect profile", () => Release("Studio disconnected. The server checks for release every half second."));
        launch.IsEnabled = disconnect.IsEnabled = false;
        foreach (var button in new[] { current, prepare, launch, disconnect })
        { button.Margin = new Thickness(0, 0, 8, 4); row.Children.Add(button); }
        Closed += (_, _) => Release("Studio closed.");
        return disclosure;
    }

    static bool IsOrdinaryCs(Process process) =>
        !process.MainWindowTitle.StartsWith("[#]", StringComparison.Ordinal) &&
        !LocalGameModules.Read(process).Any(path => Path.GetFileName(path).Equals("SbieDll.dll", StringComparison.OrdinalIgnoreCase));

    static string SmallListenFile(string path, int maxBytes)
    {
        CheckListenPath(path);
        using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        if (stream.Length > maxBytes) throw new IOException("Invalid listen profile file size.");
        var bytes = new byte[maxBytes + 1];
        int count = 0, read;
        while (count < bytes.Length && (read = stream.Read(bytes, count, bytes.Length - count)) != 0) count += read;
        if (count > maxBytes) throw new IOException("Invalid listen profile file size.");
        return Encoding.UTF8.GetString(bytes, 0, count);
    }

    static void BackupListenKeys(string client)
    {
        string game = Path.Combine(Path.GetDirectoryName(client), "cstrike");
        string backup = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "ReflexCore", "backups", "cs16-listen-bindings");
        foreach (var name in new[] { "config.cfg", "userconfig.cfg" })
        {
            string source = Path.Combine(game, name);
            CheckListenPath(source);
            if (!File.Exists(source)) continue;
            using var input = File.OpenRead(source);
            if (input.Length > 1024 * 1024) throw new IOException("Client configuration is too large to back up.");
            using var sha = System.Security.Cryptography.SHA256.Create();
            byte[] expected = sha.ComputeHash(input);
            string digest = BitConverter.ToString(expected).Replace("-", "").ToLowerInvariant();
            string destination = Path.Combine(backup, digest, name);
            CheckListenPath(destination);
            Directory.CreateDirectory(Path.GetDirectoryName(destination));
            if (File.Exists(destination))
            {
                using var saved = File.OpenRead(destination);
                if (!sha.ComputeHash(saved).SequenceEqual(expected))
                    throw new IOException("The saved client configuration differs. Restore the backup before using the profile.");
            }
            else
            {
                input.Position = 0;
                string staging = destination + "." + Guid.NewGuid().ToString("N") + ".tmp";
                try
                {
                    using (var output = new FileStream(staging, FileMode.CreateNew, FileAccess.Write, FileShare.None)) input.CopyTo(output);
                    File.Move(staging, destination);
                }
                finally { if (File.Exists(staging)) File.Delete(staging); }
            }
        }
    }

    static void CheckListenPath(string path)
    {
        for (string p = Path.GetFullPath(path); p != null; p = Path.GetDirectoryName(p))
            if ((File.Exists(p) || Directory.Exists(p)) && (File.GetAttributes(p) & FileAttributes.ReparsePoint) != 0)
                throw new IOException("Select an ordinary local game folder without links.");
    }
}
