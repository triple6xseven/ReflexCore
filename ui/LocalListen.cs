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
using System.Windows.Automation;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    void BuildLocalListen(StackPanel panel)
    {
        var connection = Heading("Not connected", 17);
        AutomationProperties.SetName(connection, "F9 connection status");
        AutomationProperties.SetLiveSetting(connection, AutomationLiveSetting.Polite);
        var badge = new Border
        {
            Child = connection, CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(1),
            Padding = new Thickness(12, 6, 12, 6), HorizontalAlignment = HorizontalAlignment.Left
        };
        badge.SetResourceReference(Border.BackgroundProperty, "Card");
        var guide = Detail("");
        void ShowConnection(string label, string tone = "PanelOutline")
        {
            if (connection.Text != label) connection.Text = label;
            guide.Visibility = label == "Not connected" ? Visibility.Visible : Visibility.Collapsed;
            badge.SetResourceReference(Border.BorderBrushProperty, tone);
            connection.SetResourceReference(TextBlock.ForegroundProperty, tone == "PanelOutline" ? "Sub" : tone);
        }
        ShowConnection("Not connected");
        Space(panel, badge, 10);
        var choice = new ComboBox { HorizontalAlignment = HorizontalAlignment.Left, MinWidth = 210 };
        choice.Items.Add("Studio local server");
        choice.Items.Add("My match (New Game)");
        choice.SelectedIndex = 0;
        AutomationProperties.SetName(choice, "Match to connect");
        Space(panel, choice, 6);
        void ShowGuide()
        {
            guide.Text = choice.SelectedIndex == 1
                ? "Open your local CS match, then click Connect. If your game needs a restart, Studio will ask first."
                : "Start the Studio server below and join it in CS. Then click Connect here.";
        }
        choice.SelectionChanged += (_, _) => ShowGuide();
        ShowGuide();
        Space(panel, guide, 6);
        var status = Detail("After Connected appears, press F9 in the game to play as your character. Press F9 again to play manually.");
        AutomationProperties.SetName(status, "F9 player status");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        Space(panel, status, 6);
        var row = new WrapPanel();
        Space(panel, row, 4);
        string client = "", map = "", revision = "", profile = "", session = "";
        string chosenImage = null;
        DateTime connected = DateTime.MinValue, restartDeadline = DateTime.MinValue;
        FileStream owner = null;
        Process selected = null;
        string studioSession = "", playerRequest = "", playerMode = "";
        DateTime playerDeadline = DateTime.MinValue;
        int studioUser = 0;
        bool serverModuleObserved = false, preparing = false, connectRequested = false;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        Button current = null, prepare = null, disconnect = null, restart = null;

        void Release(string message)
        {
            timer.Stop();
            connectRequested = false;
            restartDeadline = DateTime.MinValue;
            restart.Visibility = Visibility.Collapsed;
            if (owner != null)
            {
                try
                {
                    var lease = Path.Combine(profile, "pilot-lease.txt");
                    if (File.Exists(lease) && SmallListenFile(lease, 34) == session) File.Delete(lease);
                }
                catch (Exception ex) when (ex is IOException || ex is UnauthorizedAccessException)
                { message += " The game lease will expire automatically."; }
                owner.Dispose();
                owner = null;
            }
            selected?.Dispose();
            selected = null;
            studioSession = playerRequest = playerMode = "";
            studioUser = 0;
            serverModuleObserved = false;
            session = "";
            prepare.IsEnabled = current.IsEnabled = !preparing;
            disconnect.IsEnabled = false;
            choice.IsEnabled = !preparing;
            ShowConnection(preparing ? "Cancelling connection…" : "Not connected");
            status.ToolTip = null;
            status.Text = message;
        }

        void ChangeDedicatedLink(string mode, bool preserveBindings = false)
        {
            playerRequest = csLobby.RequestSelectedPlayer(selected, mode, studioUser, preserveBindings);
            playerMode = mode;
            playerDeadline = DateTime.UtcNow.AddSeconds(10);
            disconnect.IsEnabled = mode == "connected";
            ShowConnection(mode == "connected" ? "Connecting…" : "Disconnecting…", "Accent2");
            status.Text = mode == "connected" ? "Checking your player with the Studio server…" : "Waiting for the game to return your player to manual…";
        }

        void DisconnectDedicatedLink()
        {
            try { ChangeDedicatedLink("disconnected"); }
            catch (Exception ex) when (ex is IOException || ex is InvalidOperationException ||
                ex is Win32Exception || ex is UnauthorizedAccessException)
            { Release(ex.Message); }
        }

        void ReadDedicatedLink()
        {
            csLobby.Refresh();
            if (studioSession != csLobby.Identity)
            { Release("The Studio lobby connection is unavailable. Check the lobby and reconnect."); return; }
            if (playerRequest.Length != 0)
            {
                if (csLobby.PlayerReply("id") == playerRequest)
                {
                    if (csLobby.PlayerReply("state") == "restart_keys")
                    {
                        Release("F9 settings saved for player #" + csLobby.PlayerReply("userid") +
                            ". When ready, restart this CS client, rejoin the Studio server and select Connect Reflex to CS 1.6.");
                        return;
                    }
                    if (csLobby.PlayerReply("state") == "keys_unavailable")
                    {
                        Release("Studio could not verify or save the F9 binding for this client. Use Choose client and install keys… and reconnect.");
                        return;
                    }
                    if (csLobby.PlayerReply("state") != "sent")
                    {
                        Release("Studio could not verify this CS player on its server. Join the Studio server below, or select My match (New Game) above.");

                        return;
                    }
                    if (csLobby.FreshActorPacket && csLobby.PlayerReply("userid") == csLobby.Actor("host_userid") &&
                        int.TryParse(csLobby.PlayerReply("userid"), NumberStyles.None, CultureInfo.InvariantCulture,
                            out int acknowledgedUser) && acknowledgedUser > 0 &&
                        string.CompareOrdinal(csLobby.Actor("observed_utc"), csLobby.PlayerReply("written")) >= 0 &&
                        csLobby.Actor("pilot_link") == playerMode &&
                        (playerMode != "disconnected" || csLobby.Actor("pilot_mode") == "manual"))
                    {
                        if (playerMode == "disconnected") { Release("Disconnected. The game confirmed manual control on the Studio server."); return; }
                        studioUser = acknowledgedUser;
                        playerRequest = "";
                        disconnect.IsEnabled = true;
                    }
                }
                if (playerRequest.Length != 0)
                {
                    if (DateTime.UtcNow >= playerDeadline) Release("The Studio server did not confirm the requested player connection. Check its status and reconnect.");
                    return;
                }
            }
            if (!csLobby.FreshActorPacket)
            { Release("A current player receipt is unavailable. Reconnect after the game reports its player again."); return; }
            string user = studioUser.ToString(CultureInfo.InvariantCulture);
            if (studioUser <= 0 || csLobby.Actor("host_userid") != user ||
                csLobby.Actor("pilot_link") != "connected")
            { Release("The Studio server connection or player changed. Check the game and reconnect."); return; }

            var mode = csLobby.Actor("pilot_mode");
            var team = csLobby.Actor("host_team");
            string player = "Player #" + user + (team is "t" or "ct" ? " · " + team.ToUpperInvariant() : "");
            var address = csLobby.JoinAddress;
            string scope = player + " · Studio lobby" + (address.Length != 0 ? " " + address : "");
            var life = csLobby.Actor("host_life");
            bool assigned = csLobby.Actor("pilot_userid") == user && csLobby.Actor("pilot_life") == life &&
                uint.TryParse(life, NumberStyles.None, CultureInfo.InvariantCulture, out var playerLife) && playerLife > 0 &&
                team is "t" or "ct";
            if (mode is "active" or "pending")
            {
                if (!assigned)
                {
                    ShowConnection("Connected · Control unavailable", "Accent2");
                    status.Text = scope + ". Waiting for the game to confirm this player and life.";
                }
                else if (mode == "active" && uint.TryParse(csLobby.Actor("pilot_applied"), NumberStyles.None,
                    CultureInfo.InvariantCulture, out var applied) && applied > 0)
                {
                    ShowConnection("Connected · Autopilot active", "Accent");
                    status.Text = scope + ". Local game controller. Press F9 or move to return to manual control.";
                }
                else
                {
                    ShowConnection("Connected · Autopilot pending", "Accent2");
                    status.Text = scope + ". Waiting for the first game movement step. F9 cancels.";
                }
                return;
            }
            if (mode != "manual")
            {
                ShowConnection("Connected · Control unavailable", "Accent2");
                status.Text = scope + ". Current F9 mode is unavailable.";
                return;
            }
            ShowConnection("Connected · Manual", "Accent");
            var reason = csLobby.Actor("pilot_reason");
            string instruction = reason switch
            {
                "adapter_missing" => "Install the compatible server movement adapter.",
                "route_unavailable" => "The controller reported no usable F9 route.",
                "manual_input" => "Your input returned control to you.",
                _ => team is "t" or "ct" ? "Press F9 while alive to enable Autopilot." : "Choose T or CT to use F9."
            };
            status.Text = scope + ". " + instruction;
        }

        void Tick()
        {
            try
            {
                var stop = Path.Combine(projectRoot, "data", "bridge", "global-stop.signal");
                if (File.GetLastWriteTimeUtc(stop) >= connected)
                {
                    Release("Stopped by Studio. Manual control.");
                    return;
                }
                if (selected == null || selected.HasExited)
                {
                    bool reopen = restartDeadline != DateTime.MinValue && DateTime.UtcNow <= restartDeadline;
                    Release("Disconnected. Select Connect Reflex to CS 1.6 to open a prepared private match.");
                    if (reopen) ConnectClient(0, DateTime.MinValue);
                    return;
                }
                if (studioSession.Length != 0) { ReadDedicatedLink(); return; }
                if (restartDeadline != DateTime.MinValue)
                {
                    if (DateTime.UtcNow >= restartDeadline)
                        Release("The game is still open. Reconnect when you are ready.");
                    return;
                }
                restart.Visibility = Visibility.Collapsed;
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
                    string expectedHost = Path.Combine(profile, "amxmodx", "dlls", "amxmodx_mm.dll");
                    string next = "In New Game choose " + map + " and join T or CT.";
                    if (DateTime.UtcNow - connected >= TimeSpan.FromSeconds(4) &&
                        !LocalGameModules.Read(selected).Contains(expectedHost, StringComparer.OrdinalIgnoreCase))
                    {
                        next = "This CS process has not loaded the prepared server module. Use Restart CS with profile when you are ready to leave this match.";
                        restart.Visibility = Visibility.Visible;
                    }
                    ShowConnection(restart.Visibility == Visibility.Visible ? "Restart required" : "Waiting for local match", "Accent2");
                    status.Text = next;
                    return;
                }
                if (!serverModuleObserved)
                {
                    string expectedHost = Path.Combine(profile, "amxmodx", "dlls", "amxmodx_mm.dll");
                    string expectedMovement = Path.Combine(profile, "reflexcore_pilot_mm.dll");
                    selected.Refresh();
                    var loaded = LocalGameModules.Read(selected);
                    if (!loaded.Contains(expectedHost, StringComparer.OrdinalIgnoreCase) ||
                        !loaded.Contains(expectedMovement, StringComparer.OrdinalIgnoreCase))
                    {
                        ShowConnection("Waiting for local match", "Accent2");
                        status.Text = "Waiting for the prepared server module in the selected CS process.";
                        return;
                    }
                    serverModuleObserved = true;
                }
                ShowConnection("Connected", "Accent");
                if (!int.TryParse(Field("host_userid"), out int player) || player <= 0)
                {
                    status.Text = "Listen server connected. Join T or CT as the local host.";
                    return;
                }
                bool samePlayer = Field("host_userid") == Field("pilot_userid") &&
                    int.TryParse(Field("host_life"), out int life) && life > 0 && Field("host_life") == Field("pilot_life");
                string prefix = "Player #" + player + " · " + map + " · CS PID " + selected.Id;
                if (samePlayer && (Field("pilot_mode") == "pending" || Field("pilot_mode") == "active"))
                {
                    if (Field("pilot_mode") == "active" && int.TryParse(Field("pilot_applied"), out int applied) && applied > 0)
                    {
                        ShowConnection("Connected · Autopilot active", "Accent");
                        status.Text = "Autopilot active · " + prefix + " · Press F9 to return to manual.";
                    }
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

        void PrepareClient(string image, Process running)
        {
            DateTime requestedAt = DateTime.UtcNow;
            int expectedPid = running?.Id ?? 0;
            DateTime expectedStart = running?.StartTime.ToUniversalTime() ?? DateTime.MinValue;
            status.Text = "Preparing the local game profile and backing up the F9 binding…";
            preparing = connectRequested = true;
            ShowConnection("Connecting…", "Accent2");
            choice.IsEnabled = false;
            prepare.IsEnabled = current.IsEnabled = false;
            disconnect.IsEnabled = true;
            profile = "";
            var script = Path.Combine(projectRoot, "tools", "Prepare-CS16ListenProfile.ps1");
            var args = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File " +
                Cs16LobbySession.Quote(script) + " -ReportClient" +
                (image == null ? "" : " -Client " + Cs16LobbySession.Quote(image));
            RunLocalPlayCommand(Cs16LobbySession.PowerShell, args, TimeSpan.FromSeconds(45), result =>
            {
                preparing = false;
                if (!connectRequested)
                {
                    Release("Disconnected. No game connection was opened.");
                    return;
                }
                if (File.GetLastWriteTimeUtc(Path.Combine(projectRoot, "data", "bridge", "global-stop.signal")) >= requestedAt)
                {
                    Release("Stopped by Studio before connecting.");
                    return;
                }
                var fields = result.Output.Trim().Split(' ');
                if (result.ExitCode != 0 || fields.Length != 3 || !Regex.IsMatch(fields[0], "^[a-f0-9]{64}$") ||
                    (fields[1] != "de_dust2" && fields[1] != "de_reflex_dust2"))
                {
                    string detail = result.Output.Trim();
                    Release(detail.StartsWith("Profile unavailable.", StringComparison.Ordinal) && detail.Length <= 240
                        ? detail : "Profile unavailable. Check that the selected client and the qualified local lobby are installed.");
                    return;
                }
                try
                {
                    if (fields[2].Length > 16384) throw new IOException("Invalid game path in the prepared profile.");
                    client = new UTF8Encoding(false, true).GetString(Convert.FromBase64String(fields[2]));
                    if (string.IsNullOrEmpty(client) || !Path.IsPathRooted(client) || !File.Exists(client) ||
                        !string.Equals(Path.GetFileName(client), "hl.exe", StringComparison.OrdinalIgnoreCase) ||
                        (image != null && !string.Equals(image, client, StringComparison.OrdinalIgnoreCase)))
                        throw new IOException("The prepared profile does not match the selected game.");
                    CheckListenPath(client);
                }
                catch (Exception ex) when (ex is IOException || ex is ArgumentException || ex is FormatException || ex is UnauthorizedAccessException)
                { Release("The prepared client identity could not be verified. Choose the primary hl.exe again."); return; }
                status.ToolTip = client;
                revision = fields[0];
                map = fields[1];
                profile = Path.Combine(Path.GetDirectoryName(client), "cstrike", "addons", "reflexlisten", revision);
                ConnectClient(expectedPid, expectedStart);
            });
        }

        void Connect(string chosen)
        {
            var clients = Process.GetProcessesByName("hl").Concat(Process.GetProcessesByName("cstrike")).ToArray();
            try
            {
                var ordinary = clients.Where(IsOrdinaryCs).ToArray();
                var matches = ordinary.Where(p => chosen == null || string.Equals(
                    p.MainModule.FileName, chosen, StringComparison.OrdinalIgnoreCase)).ToArray();
                if (matches.Length > 1 || (ordinary.Length > 0 && matches.Length == 0))
                    throw new IOException("Choose the running primary hl.exe. For two games using the same installation, close the extra primary client first.");
                var running = matches.SingleOrDefault();

                if (choice.SelectedIndex == 0)
                {
                    if (!csLobby.Ready || running == null)
                        throw new IOException("Start the Studio server below, open CS and join that server before clicking Connect.");
                    choice.IsEnabled = false;
                    selected = running;
                    studioSession = csLobby.Identity;
                    connected = DateTime.UtcNow;
                    current.IsEnabled = prepare.IsEnabled = false;
                    ChangeDedicatedLink("connected");
                    timer.Start();
                    return;
                }
                if (running == null && chosen == null)
                    throw new IOException("Open your CS client, or click Choose CS client… and select hl.exe first.");
                PrepareClient(running?.MainModule.FileName ?? chosen, running);
            }
            catch (Exception ex) when (ex is IOException || ex is InvalidOperationException || ex is UnauthorizedAccessException || ex is Win32Exception || ex is ArgumentException)
            { Release(ex.Message); }
            finally { foreach (var process in clients) if (process != selected) process.Dispose(); }
        }
        current = LivingButton("Connect Reflex to CS 1.6", () => Connect(chosenImage), true);
        connectDevPlayer = (pid, created) =>
        {
            if (selected != null || preparing || !csLobby.Ready) return null;
            Process candidate = null;
            try
            {
                candidate = Process.GetProcessById(pid);
                if (candidate.HasExited || candidate.StartTime.ToUniversalTime().ToFileTimeUtc() != created ||
                    !IsOrdinaryCs(candidate)) return null;
                choice.SelectedIndex = 0;
                choice.IsEnabled = false;
                selected = candidate;
                studioSession = csLobby.Identity;
                connected = DateTime.UtcNow;
                current.IsEnabled = prepare.IsEnabled = false;
                ChangeDedicatedLink("connected", preserveBindings: true);
                timer.Start();
                string devOwner = studioSession;
                return () =>
                {
                    if (ReferenceEquals(selected, candidate) && playerMode == "connected" &&
                        studioSession == devOwner && csLobby.Identity == devOwner)
                        DisconnectDedicatedLink();
                };
            }
            catch (Exception ex) when (ex is IOException || ex is InvalidOperationException ||
                ex is ArgumentException || ex is Win32Exception || ex is UnauthorizedAccessException)
            { Release(ex.Message); return null; }
            finally { if (candidate != selected) candidate?.Dispose(); }
        };
        prepare = LivingButton("Choose CS client…", () =>
        {
            var picker = new OpenFileDialog { Filter = "GoldSrc client (hl.exe)|hl.exe", Title = "Choose your primary CS client" };
            if (picker.ShowDialog(this) != true) return;
            chosenImage = picker.FileName;
            status.Text = "Selected " + Path.GetDirectoryName(chosenImage) + ". Click Connect when ready.";
        });

        void ConnectClient(int expectedPid, DateTime expectedStart)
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
                    if (expectedPid == 0 ? ordinary.Length != 0 :
                        matches.Length != 1 || matches[0].Id != expectedPid || matches[0].StartTime.ToUniversalTime() != expectedStart)
                        throw new IOException("The primary game changed during setup. Click Connect to select the current client.");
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
                prepare.IsEnabled = current.IsEnabled = false;
                disconnect.IsEnabled = true;
                Tick();
                if (owner != null) timer.Start();
            }
            catch (Exception ex) when (ex is IOException || ex is Win32Exception || ex is InvalidOperationException || ex is UnauthorizedAccessException)
            { Release(ex.Message); }
        }
        disconnect = LivingButton("Disconnect Reflex", () =>
        {
            if (studioSession.Length != 0) DisconnectDedicatedLink();
            else Release(preparing ? "Disconnecting. Finishing the current file check. No game connection will be opened."
                : "Disconnected. The local game checks for manual release every half second.");
        });
        restart = LivingButton("Restart CS with profile…", () =>
        {
            if (selected == null || restartDeadline != DateTime.MinValue) return;
            var target = selected;
            var answer = MessageBox.Show(this, "Close CS (PID " + target.Id + ") and open a private " + map +
                " match with F9 enabled? Your current match will end. Confirm Quit in CS if prompted.",
                "Restart your CS client", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No);
            if (answer != MessageBoxResult.Yes || selected != target || restart.Visibility != Visibility.Visible) return;
            try
            {
                if (target.HasExited || !target.CloseMainWindow())
                {
                    Release("CS could not accept a normal close request. Close the game yourself and click Connect.");
                    return;
                }
                restartDeadline = DateTime.UtcNow.AddSeconds(30);
                ShowConnection("Restarting CS…", "Accent2");
                restart.Visibility = Visibility.Collapsed;
                status.Text = "Waiting for CS to close. Confirm Quit in the game if prompted. Disconnect cancels the relaunch.";
            }
            catch (Exception ex) when (ex is InvalidOperationException || ex is Win32Exception)
            { Release(ex.Message); }
        });
        restart.Visibility = Visibility.Collapsed;
        disconnect.IsEnabled = false;
        foreach (var button in new[] { current, disconnect, restart, prepare })
        { button.Margin = new Thickness(0, 0, 8, 4); row.Children.Add(button); }
        Space(panel, Detail("Disconnect releases your player and leaves CS running. Learning and teammate orders have their own controls."), 4);
        Closed += (_, _) => Release("Studio closed.");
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
