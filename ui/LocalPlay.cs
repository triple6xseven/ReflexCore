using Microsoft.Win32;
using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    readonly Cs16LobbySession csLobby = new();
    Action refreshCs16Learning;
    Func<int, long, Action> connectDevPlayer;

    void BuildLocalPlay()
    {
        var page = new StackPanel { Margin = new Thickness(18, 12, 18, 16) };

        StackPanel Group(string title, string icon)
        {
            var section = StatusPanel(title, icon);
            Space(page, LivingCard(section), 10);
            return section;
        }
        Button Add(WrapPanel row, string label, Action callback, bool primary = false)
        {
            var button = LivingButton(label, callback, primary);
            button.Margin = new Thickness(0, 0, 8, 6);
            row.Children.Add(button);
            return button;
        }
        void Tool(string id) => Dispatch(() => actions.GameTool(id));

        BuildLocalListen(Group("Autoplay · F9 player control", "\uE7FC"));
        var play = Group("Studio local server", "\uE7FC");
        var state = Heading("Server stopped", 17);
        var notice = Detail("Start a private Dust II lobby. Press H in the game to order your teammate.");
        AutomationProperties.SetLiveSetting(state, AutomationLiveSetting.Polite);
        Space(play, state, 10);
        Space(play, notice, 4);
        var commandFeedback = Detail("");
        AutomationProperties.SetLiveSetting(commandFeedback, AutomationLiveSetting.Polite);
        csLobby.ReadPrivateCopyProfile(projectRoot);
        Space(play, commandFeedback, 3);
        var rows = new WrapPanel();
        var preset = new ComboBox { HorizontalAlignment = HorizontalAlignment.Left, MinWidth = 245 };
        preset.Items.Add("One Reflex teammate");
        preset.Items.Add("Reflex vs Reflex · 1v1");
        preset.Items.Add("Reflex vs Reflex · 2v2");
        preset.Items.Add("Custom Reflex teams");
        preset.SelectedIndex = 0;
        AutomationProperties.SetName(preset, "Play preset");
        Space(play, preset, 8);
        var teamsPath = Path.Combine(projectRoot, "data", "settings", "cs16-reflex-teams.json");
        var savedTeams = WidgetSettings.Read(teamsPath);
        var teams = new WrapPanel { Visibility = Visibility.Collapsed };
        ComboBox TeamSize(string team, string key)
        {
            var label = new Label { Content = team, VerticalAlignment = VerticalAlignment.Center };
            var count = new ComboBox { MinWidth = 60, Margin = new Thickness(0, 0, 12, 0) };
            count.Items.Add(1);
            count.Items.Add(2);
            count.SelectedIndex = WidgetSettings.Number(savedTeams, key, 1) == 2 ? 1 : 0;
            label.Target = count;
            AutomationProperties.SetName(count, team + " Reflex count");
            teams.Children.Add(label);
            teams.Children.Add(count);
            return count;
        }
        var teamT = TeamSize("T", "t");
        var teamCT = TeamSize("CT", "ct");
        void SaveTeams(object sender, SelectionChangedEventArgs args) => PlayAction(() =>
            WidgetSettings.Write(teamsPath, FormattableString.Invariant($"{{\"t\":{teamT.SelectedIndex + 1},\"ct\":{teamCT.SelectedIndex + 1}}}")));
        teamT.SelectionChanged += SaveTeams;
        teamCT.SelectionChanged += SaveTeams;
        Space(play, teams, 5);
        var access = new ComboBox { HorizontalAlignment = HorizontalAlignment.Left, MinWidth = 245 };
        access.Items.Add("Private on this PC");
        access.Items.Add("Show in LAN browser");
        access.Items.Add("Private on this PC (isolated)");
        var privateServerPreference = Path.Combine(projectRoot, "data", "settings", "cs16-private-server.json");
        int SavedPrivateProfile() => WidgetSettings.Bool(WidgetSettings.Read(privateServerPreference), "isolated") ? 2 : 0;
        access.SelectedIndex = SavedPrivateProfile();
        AutomationProperties.SetName(access, "Lobby visibility");
        Space(play, access, 8);
        var accessHint = Detail("");
        void RefreshAccessHint(bool lan)
        {
            if (lan)
                accessHint.Text = "Refresh Find Servers → LAN in CS. If the lobby is missing, use Join Studio server or Copy server address for Favorites.";
            else if (csLobby.JoinAddress.Length > 0)
                accessHint.Text = "Private servers stay off the LAN list. Use Join Studio server or Copy server address for Favorites.";
            else if (!csLobby.Active && access.SelectedIndex == 2)
                accessHint.Text = "Uses Sandboxie Plus to isolate the private server's Steam provider. The ordinary client stays outside.";
            else
                accessHint.Text = !csLobby.Active && csLobby.State != "failed" && access.SelectedIndex == 1
                    ? "Other players on your private network can join. Start only on a trusted network." : "";
        }
        access.SelectionChanged += (_, _) =>
        {
            RefreshAccessHint(csLobby.HasLanEndpoint);
            if (access.SelectedIndex is 0 or 2)
                PlayAction(() => WidgetSettings.Write(privateServerPreference,
                    access.SelectedIndex == 2 ? "{\"isolated\":true}" : "{\"isolated\":false}"));
        };
        RefreshAccessHint(csLobby.HasLanEndpoint);
        Space(play, accessHint, 2);
        Space(play, rows, 10);

        void PlayAction(Action callback)
        {
            try { callback(); }
            catch (Exception ex) when (ex is IOException || ex is Win32Exception ||
                ex is InvalidOperationException || ex is UnauthorizedAccessException || ex is ExternalException)
            {
                commandFeedback.Text = ex.Message;
            }
        }
        Button startServer = null;
        Button stopServer = null;
        void RefreshServerActions()
        {
            startServer.IsEnabled = !csLobby.Active;
            preset.IsEnabled = !csLobby.Active;
            teams.IsEnabled = !csLobby.Active;
            teams.Visibility = preset.SelectedIndex == 3 ? Visibility.Visible : Visibility.Collapsed;
            access.IsEnabled = !csLobby.Active && preset.SelectedIndex == 0;
            string startLabel = preset.SelectedIndex > 0 ? "Start private Reflex match" : "Start local teammate";
            startServer.Content = startLabel;
            AutomationProperties.SetName(startServer, startLabel);
            stopServer.IsEnabled = csLobby.Active && (csLobby.State == "starting" ||
                csLobby.State == "unresponsive" || csLobby.Ready);
            var stopLabel = csLobby.State == "starting" ? "Cancel startup" : "Stop local server";
            stopServer.Content = stopLabel;
            AutomationProperties.SetName(stopServer, stopLabel);
        }

        void StartSelectedServer(bool devTest = false)
        {
            if (csLobby.Active) return;
            commandFeedback.Text = "";
            int selected = devTest ? 0 : preset.SelectedIndex;
            int requestedT = selected == 3 ? teamT.SelectedIndex + 1 : selected;
            int requestedCT = selected == 3 ? teamCT.SelectedIndex + 1 : selected;
            bool advertise = access.SelectedIndex == 1;
            bool isolate = access.SelectedIndex == 2 || (advertise && SavedPrivateProfile() == 2);
            csLobby.Start(projectRoot, advertise, devTest, isolate, requestedT, requestedCT);
            state.Text = "Server starting…";
            notice.Text = csLobby.Detail;
            RefreshServerActions();
        }

        startServer = Add(rows, "Start local teammate", () => PlayAction(() => StartSelectedServer()), true);
        stopServer = Add(rows, "Stop local server", () => PlayAction(() =>
        {
            if (!stopServer.IsEnabled) return;
            csLobby.Stop();
            state.Text = "Server stopping…";
            notice.Text = csLobby.Detail;
            RefreshServerActions();
        }));
        preset.SelectionChanged += (_, _) =>
        {
            if (preset.SelectedIndex > 0 && access.SelectedIndex == 1) access.SelectedIndex = SavedPrivateProfile();
            RefreshServerActions();
        };
        var retryPrivate = Add(rows, "Start privately on this PC", () => PlayAction(() =>
        {
            access.SelectedIndex = SavedPrivateProfile();
            StartSelectedServer();
        }));
        var networkSettings = Add(rows, "Windows network settings", () => PlayAction(() =>
            Process.Start(new ProcessStartInfo("ms-settings:network-status") { UseShellExecute = true })));
        bool CopyConfiguredEndpoint(bool asCommand)
        {
            bool lan = access.SelectedIndex == 1;
            var address = csLobby.ConfiguredCopyAddress(lan);
            if (address.Length == 0)
            {
                commandFeedback.Text = lan ? "No LAN address is configured." : "No valid private lobby address is configured.";
                return false;
            }
            var data = new System.Windows.Forms.DataObject();
            data.SetData(System.Windows.Forms.DataFormats.UnicodeText, asCommand ? "connect " + address : address);
            try
            {
                System.Windows.Forms.Clipboard.SetDataObject(data, true, 0, 0);
                commandFeedback.Text = "Copied.";
                return true;
            }
            catch (ExternalException)
            {
                commandFeedback.Text = "Clipboard is busy. Try copying again.";
                return false;
            }
        }
        var copyAddress = Add(rows, "Copy server address", () => CopyConfiguredEndpoint(false));
        copyAddress.ToolTip = "Copy the selected address for the game’s Favorites list.";
        var clients = new WrapPanel();
        Space(play, clients, 8);
        var joinFeedback = Detail("");
        AutomationProperties.SetLiveSetting(joinFeedback, AutomationLiveSetting.Polite);
        string lastJoinDetail = "";
        double lastJoinRevision = 0;
        void RequestJoin(string kind)
        {
            csLobby.Request("join", kind);
            lastJoinDetail = csLobby.JoinDetail;
            lastJoinRevision = csLobby.JoinRevision;
            if (csLobby.ReportsJoinDetail)
                joinFeedback.Text = kind == "spectator" ? "Requesting the spectator client…" : "Requesting the game client…";
        }
        var join = Add(clients, "Join Studio server", () => PlayAction(() =>
        {
            if (csLobby.OwnerMatch)
            {
                if (csLobby.JoinAddress.Length > 0 && CopyConfiguredEndpoint(true))
                    joinFeedback.Text = "Paste the command into the CS console and select T or CT.";
                return;
            }
            RequestJoin(csLobby.JoinOffer.Length > 0 ? "confirm" : "primary");
        }));
        join.ToolTip = "Join with the ordinary game client. An open game stays in its current match until you choose to leave.";
        var watch = Add(clients, "Watch match", () => PlayAction(() =>
        {
            if (csLobby.OwnerMatch && csLobby.Ready && csLobby.JoinAddress.Length > 0 && CopyConfiguredEndpoint(true))
                joinFeedback.Text = "Paste the command into the CS console, then select Spectate.";
        }));
        watch.Visibility = Visibility.Collapsed;
        var spectator = Add(clients, "Launch Sandboxie spectator", () => PlayAction(() => RequestJoin("spectator")));
        var devLayout = new Cs16DevWindowLayout();
        var devStatus = Detail("");
        Func<int, long, bool> attachDevVision = null;
        Func<int, long, DevVisionPresentation> readDevVision = null;
        Action stopDevVision = null;
        DateTime devDeadline = DateTime.MinValue, devPreviewDeadline = DateTime.MinValue, nextLayoutSave = DateTime.MinValue;
        int devCameraPid = 0;
        long devCameraCreated = 0;
        string devCameraActor = "";
        string devSession = "";
        bool devRequested = false, devStreamOpened = false;
        Action releaseDevPlayer = null;
        bool devOwnsServer = false, devWaitingToStop = false;
        var dev = Add(rows, "Start Dev test", () => PlayAction(() =>
        {
            if (csLobby.HasLanEndpoint || (csLobby.Active && !csLobby.Ready))
            {
                devStatus.Text = "Wait for a private server, or stop the LAN server before starting Dev test.";
                return;
            }
            devOwnsServer = !csLobby.Active;
            if (devOwnsServer)
            {
                if (access.SelectedIndex == 1) access.SelectedIndex = SavedPrivateProfile();
                StartSelectedServer(devTest: true);
            }
            devSession = csLobby.WorkerSession;
            devRequested = devStreamOpened = false;
            releaseDevPlayer = null;
            devCameraPid = 0;
            devCameraCreated = 0;
            devCameraActor = "";
            devPreviewDeadline = DateTime.MinValue;
            using var studio = Process.GetCurrentProcess();
            devLayout.Track("studio", new System.Windows.Interop.WindowInteropHelper(this).Handle, studio.Id,
                studio.StartTime.ToUniversalTime().ToFileTimeUtc());
            devStatus.Text = "Preparing the private server and the Sandboxie camera.";
        }), true);
        dev.ToolTip = "Open the Sandboxie spectator and ReflexVision, then connect player control for the ordinary client in this match.";
        var stopDev = Add(rows, "Stop Dev test", () => PlayAction(() =>
        {
            if (devSession.Length == 0 || devWaitingToStop) return;
            stopDevVision?.Invoke();
            devLayout.Remember();
            releaseDevPlayer?.Invoke();
            releaseDevPlayer = null;
            if (csLobby.WorkerSession != devSession)
            {
                devStatus.Text = "The Dev test session ended. Capture stopped.";
                devSession = "";
                return;
            }
            if (csLobby.Ready)
            {
                csLobby.Request("dev-stop", "stop");
                devWaitingToStop = true;
                devDeadline = DateTime.UtcNow.AddSeconds(6);
                devStatus.Text = "Stopping the Dev test capture and requesting owned game windows to close.";
                return;
            }
            if (devOwnsServer && csLobby.Active) csLobby.Stop();
            devSession = "";
        }));
        var reopenDevPreview = Add(rows, "Reopen Dev preview", () => PlayAction(() =>
        {
            csLobby.Refresh();
            if (devSession.Length == 0 || devWaitingToStop || devSession != csLobby.Identity ||
                !csLobby.TryGetDevCamera(out var cameraPid, out var cameraCreated))
            {
                devStatus.Text = "Waiting for a verified ReflexCore spectator camera.";
                return;
            }
            if (devCameraActor == csLobby.Actor("teammate_userid") &&
                readDevVision(cameraPid, cameraCreated) == DevVisionPresentation.Presented) return;
            stopDevVision();
            devStreamOpened = false;
            devPreviewDeadline = DateTime.UtcNow.AddSeconds(15);
        }));
        reopenDevPreview.Visibility = Visibility.Collapsed;
        var retryDevCamera = Add(rows, "Retry spectator camera", () => PlayAction(() =>
        {
            csLobby.Refresh();
            var actor = csLobby.DevCamera("retry_actor");
            if (devSession.Length != 0 && !devWaitingToStop && devSession == csLobby.Identity &&
                actor.Length != 0 && actor == csLobby.Actor("teammate_userid"))
                csLobby.Request("dev-camera", actor);
        }));
        retryDevCamera.Visibility = Visibility.Collapsed;
        reopenDevPreview.ToolTip = "Reopen the verified spectator preview while keeping the current game and player connection.";
        Space(play, devStatus, 3);
        var layoutActions = new WrapPanel();
        Space(play, layoutActions, 3);
        Add(layoutActions, "Save layout", () => PlayAction(devLayout.Remember));
        Add(layoutActions, "Restore layout", () => PlayAction(devLayout.Restore));
        Add(layoutActions, "Reset layout", () => PlayAction(devLayout.Reset));
        Add(clients, "Copy join command", () => CopyConfiguredEndpoint(true));
        Button configureSpectator = null;
        configureSpectator = Add(clients, "Choose spectator client…", () => PlayAction(() =>
        {
            var picker = new OpenFileDialog
            {
                Title = "Choose the local Counter-Strike spectator client",
                Filter = "GoldSrc client (hl.exe)|hl.exe",
                CheckFileExists = true
            };
            if (picker.ShowDialog(this) != true) return;
            var script = Path.Combine(projectRoot, "tools", "ReflexCore-CS16Lobby.ps1");
            var arguments = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File " +
                Cs16LobbySession.Quote(script) + " -SelectSpectator -Client " + Cs16LobbySession.Quote(picker.FileName);
            configureSpectator.IsEnabled = false;
            RunLocalPlayCommand(Cs16LobbySession.PowerShell, arguments, TimeSpan.FromSeconds(15), result =>
            {
                configureSpectator.IsEnabled = true;
                if (result.ExitCode != 0)
                {
                    commandFeedback.Text = "Spectator selection failed. Choose an existing Windows x86 CS 1.6 installation outside the Steam library.";
                    return;
                }
                commandFeedback.Text = "Spectator client selected. Studio checks the map before launch.";
                if (devSession.Length != 0 && !devWaitingToStop && csLobby.Ready && csLobby.WorkerSession == devSession)
                    csLobby.Request("dev-start", "start");
            });
        }));
        configureSpectator.ToolTip = "Only needed when the ordinary client cannot also run as a Sandboxie spectator.";
        Button configureClient = null;
        configureClient = Add(clients, "Choose client and install keys…", () => PlayAction(() =>
        {
            var picker = new OpenFileDialog
            {
                Title = "Choose the Counter-Strike client",
                Filter = "GoldSrc client (hl.exe)|hl.exe",
                CheckFileExists = true
            };
            if (picker.ShowDialog(this) != true) return;
            var script = Path.Combine(projectRoot, "tools", "ReflexCore-CS16Lobby.ps1");
            var arguments = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File " +
                Cs16LobbySession.Quote(script) + " -InstallKeys -Client " + Cs16LobbySession.Quote(picker.FileName);
            configureClient.IsEnabled = false;
            RunLocalPlayCommand(Cs16LobbySession.PowerShell, arguments, TimeSpan.FromSeconds(15), result =>
            {
                configureClient.IsEnabled = true;
                commandFeedback.Text = result.ExitCode == 0 ? "Keys saved. Restart the client once to load H, J, F8 and F9." :
                    "Could not install keys. Choose hl.exe next to its cstrike folder.";
            });
        }));

        Space(play, joinFeedback, 3);
        var actor = Detail("");
        Space(play, actor, 10);
        var commands = new WrapPanel();
        Space(play, commands, 8);
        foreach (var order in new[] { "Follow", "Hold / Cover", "Regroup", "Play Objective" })
        {
            var code = order == "Hold / Cover" ? "hold" : order == "Play Objective" ? "objective" : order.ToLowerInvariant();
            Add(commands, order, () => PlayAction(() => csLobby.Request("goal", code)));
        }
        var profiles = new WrapPanel();
        Space(play, profiles, 4);
        Add(profiles, "Aim profile: Normal", () => PlayAction(() => csLobby.Request("aim", "normal")));
        Add(profiles, "Aim profile: Precision", () => PlayAction(() => csLobby.Request("aim", "precision")));

        var lastRound = "";
        var lastRunning = false;
        void Refresh()
        {
            PlayAction(csLobby.Refresh);
            var round = csLobby.Actor("round");
            if (lastRunning != csLobby.Ready || (csLobby.Ready && lastRound != round))
            {
                lastRunning = csLobby.Ready;
                lastRound = round;
                refreshCs16Learning?.Invoke();
            }
            RefreshServerActions();
            retryPrivate.Visibility = csLobby.PrivateRetryAvailable && access.SelectedIndex == 1 ? Visibility.Visible : Visibility.Collapsed;
            networkSettings.Visibility = csLobby.LanNetworkSettingsAvailable && access.SelectedIndex == 1 ? Visibility.Visible : Visibility.Collapsed;
            var lan = csLobby.HasLanEndpoint;
            RefreshAccessHint(lan);
            join.IsEnabled = csLobby.Ready && !csLobby.RestartingClient;
            join.Content = csLobby.RestartingClient ? "Waiting for CS to restart…" : csLobby.JoinOffer == "restart" ?
                "Restart CS and join" : csLobby.JoinOffer.Length > 0 ? "Leave current match and join" :
                csLobby.OwnerMatch ? "Join Reflex match" : "Join Studio server";
            AutomationProperties.SetName(join, (string)join.Content);
            watch.Visibility = csLobby.OwnerMatch ? Visibility.Visible : Visibility.Collapsed;
            watch.IsEnabled = csLobby.OwnerMatch && csLobby.Ready;
            spectator.IsEnabled = csLobby.Ready && !csLobby.OwnerMatch && !csLobby.RestartingClient && devSession.Length == 0;
            dev.IsEnabled = devSession.Length == 0 && preset.SelectedIndex == 0 && !csLobby.OwnerMatch;
            stopDev.IsEnabled = devSession.Length != 0 && !devWaitingToStop;
            bool canReopenDevPreview = false;
            if (devSession.Length != 0)
            {
                if (devWaitingToStop)
                {
                    var stopped = csLobby.DevStop;
                    if (stopped.Length != 0 || DateTime.UtcNow >= devDeadline || csLobby.WorkerSession != devSession)
                    {
                        if (devOwnsServer && csLobby.WorkerSession == devSession) csLobby.Stop();
                        devWaitingToStop = false;
                        devStatus.Text = stopped.Length != 0 ? stopped : "Capture stopped. Game window closure could not be verified.";
                        devSession = "";
                    }
                }
                else if (csLobby.WorkerSession != devSession)
                {
                    stopDevVision?.Invoke();
                    devStatus.Text = "The Dev test server ended. " + csLobby.Detail;
                    devSession = "";
                }
                else if (csLobby.Ready)
                {
                    if (!devRequested)
                    {
                        csLobby.Request("dev-start", "start");
                        devRequested = true;
                    }
                    bool cameraKnown = csLobby.TryGetDevCamera(out var cameraPid, out var cameraCreated);
                    string cameraActor = csLobby.Actor("teammate_userid");
                    if (cameraKnown && (devCameraPid != cameraPid || devCameraCreated != cameraCreated ||
                        devCameraActor != cameraActor))
                    {
                        if (devStreamOpened) stopDevVision?.Invoke();
                        devStreamOpened = false;
                        devCameraPid = cameraPid;
                        devCameraCreated = cameraCreated;
                        devCameraActor = cameraActor;
                        devPreviewDeadline = DateTime.UtcNow.AddSeconds(15);
                    }
                    if (!devStreamOpened && cameraKnown && DateTime.UtcNow < devPreviewDeadline)
                        devStreamOpened = attachDevVision?.Invoke(cameraPid, cameraCreated) == true;
                    int.TryParse(csLobby.DevCamera("player_pid"), out var playerPid);
                    long.TryParse(csLobby.DevCamera("player_created"), out var playerCreated);
                    bool playerKnown = playerPid > 0 && playerCreated > 0 && csLobby.FreshActorPacket &&
                        csLobby.Actor("host_team") is "t" or "ct";
                    if (releaseDevPlayer == null && playerKnown)
                    {
                        var player = Array.Find(VisionFrameSession.Enumerate(), item => item.Pid == playerPid &&
                            item.CreationFileTime == playerCreated);
                        if (player != null)
                        {
                            devLayout.Track("player", player);
                            if (csLobby.Actor("pilot_link") != "connected")
                                releaseDevPlayer = connectDevPlayer?.Invoke(playerPid, playerCreated);
                        }
                    }
                    bool playerConnected = playerKnown && csLobby.Actor("pilot_link") == "connected";
                    const string playerReady = "Player control connected. Use your existing F9 binding in CS.";
                    if (devStreamOpened)
                    {
                        var presentation = cameraKnown ? readDevVision(cameraPid, cameraCreated) : DevVisionPresentation.Unavailable;
                        canReopenDevPreview = cameraKnown && presentation != DevVisionPresentation.Presented;
                        string preview = presentation switch
                        {
                            DevVisionPresentation.Presented => "ReflexVision is watching ReflexCore.",
                            DevVisionPresentation.Conflicting => "The preview does not match the current spectator. Use Reopen Dev preview.",
                            _ => cameraKnown ? "Preview unavailable. Restore its windows or use Reopen Dev preview."
                                : "Waiting for a verified ReflexCore spectator camera."
                        };
                        devStatus.Text = playerConnected ? preview + " " + playerReady : preview;
                    }
                    else
                    {
                        string status = csLobby.DevCamera("detail");
                        if (cameraKnown)
                        {
                            canReopenDevPreview = DateTime.UtcNow >= devPreviewDeadline;
                            status = canReopenDevPreview
                                ? "Could not open the spectator preview. Close any other Vision preview, then use Reopen Dev preview."
                                : "The spectator camera is ready. Opening ReflexVision.";
                        }
                        else if (status.Length == 0)
                            status = "Waiting for the ordinary client. Use Join Studio server if needed, then choose T or CT.";
                        devStatus.Text = playerConnected ? status + " " + playerReady : status;
                    }
                }
                else if (devStreamOpened) devStatus.Text = "Waiting for current server and spectator status.";
            }
            reopenDevPreview.Visibility = canReopenDevPreview ? Visibility.Visible : Visibility.Collapsed;
            retryDevCamera.Visibility = devSession.Length != 0 && !devWaitingToStop && devSession == csLobby.Identity &&
                csLobby.DevCamera("retry_actor").Length != 0 ? Visibility.Visible : Visibility.Collapsed;
            if (DateTime.UtcNow >= nextLayoutSave)
            {
                devLayout.Remember();
                nextLayoutSave = DateTime.UtcNow.AddSeconds(2);
            }
            var joinDetail = csLobby.JoinDetail;
            var joinRevision = csLobby.JoinRevision;
            if (!csLobby.Ready || joinDetail != lastJoinDetail || joinRevision != lastJoinRevision)
            {
                lastJoinDetail = joinDetail;
                lastJoinRevision = joinRevision;
                joinFeedback.Text = joinDetail;
            }
            commands.IsEnabled = profiles.IsEnabled = csLobby.Ready &&
                (csLobby.Actor("team") == "t" || csLobby.Actor("team") == "ct");
            state.Text = csLobby.State switch
            {
                "starting" => "Server starting…",
                "running" => "Server running",
                "stopping" => "Server stopping…",
                "unresponsive" => "Server status delayed",
                "failed" => "Server unavailable",
                _ => "Server stopped"
            };
            notice.Text = csLobby.Ready
                ? (lan ? "LAN server" : csLobby.OwnerMatch ? "Private Reflex match" : "Studio lobby") + "  ·  " + csLobby.Server("endpoint") + "\n" + csLobby.Detail
                : csLobby.Detail;
            bool live = csLobby.FreshActorPacket;
            var goal = live ? csLobby.Actor("goal") : "";
            if (csLobby.OwnerMatch)
                actor.Text = csLobby.OwnerMatchRoster;
            else if (goal.Length > 0)
            {
                var camera = csLobby.Actor("camera");
                actor.Text = "Team " + Display(csLobby.Actor("team")) + "  ·  Round " + Display(csLobby.Actor("round")) +
                    "  ·  Bomb " + Display(csLobby.Actor("bomb")) +
                    "\nGoal " + Display(goal) +
                    "  ·  " + Display(csLobby.Actor("reason")) + "  ·  Active aim profile: " +
                    (csLobby.Actor("aim") == "precision" ? "Precision" : csLobby.Actor("aim") == "normal" ? "Normal" : "Unavailable") +
                    (camera.Length == 0 ? "" : "  ·  Camera " + Display(camera)) +
                    "\nLast verified event  " + Display(csLobby.Actor("last"));
            }
            else actor.Text = csLobby.Ready ? "Join T or CT for live teammate status." :
                "Teammate status appears after the lobby starts and a player joins a team.";
            var hash = csLobby.Server("plugin_sha256");
            actor.ToolTip = hash.Length == 64 ? "Lobby startup plugin SHA-256 " + hash : null;
        }

        BuildPlayLearning(Group("Learning", "\uE81C"));
        attachDevVision = BuildPlayVision(Group("Vision", "\uE890"), devLayout, out stopDevVision, out readDevVision);
        var diagnostics = Group("Diagnostics & Replays", "\uE9D9");
        BuildPlayReplays(diagnostics);
        var advanced = new Expander { Header = "Advanced fixtures and Shared Control" };
        var fixture = new StackPanel { Margin = new Thickness(8) };
        var permission = Detail("Only for private practice with consenting participants. Keep F9 in Manual. Physical input pauses Shared Control. Press F12 or Ctrl+Alt+P to stop.");
        fixture.Children.Add(permission);
        var fixtureButtons = new WrapPanel { Margin = new Thickness(0, 8, 0, 0) };
        Add(fixtureButtons, "Open Shared Control tools", () =>
        {
            string target = csLobby.PracticeBinding();
            if (target.Length == 0)
            {
                permission.Text = "Join the private Studio server, choose a team and connect your player. Leave F9 in Manual. Shared Control requires consent from everyone present.";
                return;
            }
            permission.Text = "Only the selected private player is eligible. A different player, session or life requires reopening the tool. Press F12 or Ctrl+Alt+P to stop.";
            Tool("lab:" + target);
        });
        Add(fixtureButtons, "Open advanced plant fixture", () => Tool("practice"));
        fixture.Children.Add(fixtureButtons);
        advanced.Content = fixture;
        Space(diagnostics, advanced, 12);
        BuildOwnerServers(Group("Servers", "\uE968"));
        Space(page, LivingCard(BuildPlayIntegration()), 10);
        var poll = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromMilliseconds(400) };
        poll.Tick += (_, _) => Refresh();
        localPlay.IsVisibleChanged += (_, _) =>
        {
            poll.IsEnabled = localPlay.IsVisible || devSession.Length != 0;
            if (poll.IsEnabled) Refresh();
        };
        Closed += (_, _) => { poll.Stop(); devLayout.Remember(); csLobby.Dispose(); };
        ConfigureScroll(localPlay, page);
        Refresh();
        poll.IsEnabled = localPlay.IsVisible;
    }

    static string Display(string value) => value.Length == 0 ? "Unknown" : value.Replace('_', ' ').Replace('-', ' ');
}
