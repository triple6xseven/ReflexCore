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
    Func<int, long, bool> connectDevPlayer;
    Action disconnectDevPlayer;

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

        var integration = Group("CS 1.6 Integration", "\uE7FC");
        var integrationState = Heading("Checking integration…", 16);
        var integrationDetail = Detail("");
        Space(integration, integrationState, 6);
        Space(integration, integrationDetail, 8);
        var integrationActions = new WrapPanel();
        Space(integration, integrationActions, 2);
        var download = Add(integrationActions, "Download Integration", () =>
            Process.Start(new ProcessStartInfo("https://github.com/triple6xseven/ReflexCore/releases")
                { UseShellExecute = true }));
        var install = Add(integrationActions, "Open Integration Setup…", () =>
        {
            var picker = new OpenFileDialog
            {
                Title = "Open the downloaded ReflexCore CS 1.6 Integration Setup",
                Filter = "ReflexCore Integration Setup|ReflexCore-CS16-Integration-Setup-win-x64.exe",
                CheckFileExists = true
            };
            if (picker.ShowDialog(this) != true) return;
            if (!String.Equals(Path.GetFileName(picker.FileName), "ReflexCore-CS16-Integration-Setup-win-x64.exe",
                StringComparison.OrdinalIgnoreCase)) return;
            try { Process.Start(new ProcessStartInfo(picker.FileName) { UseShellExecute = true }); }
            catch (Exception ex) when (ex is IOException || ex is Win32Exception ||
                ex is InvalidOperationException || ex is UnauthorizedAccessException)
            { integrationDetail.Text = "Could not open Setup. " + ex.Message; }
        });
        Button checkIntegration = null;
        void CheckIntegration()
        {
            if (!checkIntegration.IsEnabled) return;
            checkIntegration.IsEnabled = false;
            integrationState.Text = "Checking integration…";
            var script = Path.Combine(projectRoot, "tools", "Get-CS16IntegrationStatus.ps1");
            RunLocalPlayCommand(Cs16LobbySession.PowerShell,
                "-NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File " + Cs16LobbySession.Quote(script),
                TimeSpan.FromSeconds(18), result =>
                {
                    var fields = result.Object();
                    var status = fields.TryGetValue("state", out var stateValue) ? stateValue as string : null;
                    integrationState.Text = status == "verified" ? "Integration installed · files verified" :
                        status == "legacy" ? "Prepared local server" : status == "repair" ? "Integration needs repair" :
                        status == "missing" ? "Integration missing" : "Integration check unavailable";
                    integrationDetail.Text = fields.TryGetValue("detail", out var detailValue)
                        ? detailValue as string ?? "" : "Run the matching Integration Setup and check again.";
                    download.Visibility = status == "verified" ? Visibility.Collapsed : Visibility.Visible;
                    install.Content = status == "repair" || status == "verified" ? "Repair Integration…" : "Open Integration Setup…";
                    checkIntegration.IsEnabled = true;
                });
        }
        checkIntegration = Add(integrationActions, "Check integration", CheckIntegration);
        integration.Loaded += (_, _) => CheckIntegration();

        BuildLocalListen(Group("Connect CS 1.6 · Player control", "\uE7FC"));
        var play = Group("Studio local server", "\uE7FC");
        var state = Heading("Server stopped", 17);
        var notice = Detail("Start a private Dust II lobby. Press H in the game to order your teammate.");
        AutomationProperties.SetLiveSetting(state, AutomationLiveSetting.Polite);
        Space(play, state, 10);
        Space(play, notice, 4);
        var commandFeedback = Detail("");
        Space(play, commandFeedback, 3);
        var rows = new WrapPanel();
        var access = new ComboBox { HorizontalAlignment = HorizontalAlignment.Left, MinWidth = 245 };
        access.Items.Add("Private on this PC");
        access.Items.Add("Show in LAN browser");
        access.SelectedIndex = 0;
        AutomationProperties.SetName(access, "Lobby visibility");
        Space(play, access, 8);
        var accessHint = Detail("");
        void RefreshAccessHint(bool lan)
        {
            if (lan)
                accessHint.Text = "Refresh Find Servers → LAN in CS. If the lobby is missing, use Join Studio server or Copy server address for Favorites.";
            else if (csLobby.JoinAddress.Length > 0)
                accessHint.Text = "Private servers stay off the LAN list. Use Join Studio server or Copy server address for Favorites.";
            else
                accessHint.Text = !csLobby.Active && csLobby.State != "failed" && access.SelectedIndex == 1
                    ? "Other players on your private network can join. Start only on a trusted network." : "";
        }
        access.SelectionChanged += (_, _) => RefreshAccessHint(csLobby.HasLanEndpoint);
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
            csLobby.Start(projectRoot, access.SelectedIndex == 1, devTest);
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
        var retryPrivate = Add(rows, "Start privately on this PC", () => PlayAction(() =>
        {
            access.SelectedIndex = 0;
            StartSelectedServer();
        }));
        var networkSettings = Add(rows, "Windows network settings", () => PlayAction(() =>
            Process.Start(new ProcessStartInfo("ms-settings:network-status") { UseShellExecute = true })));
        string copySession = "";
        var copyAddress = Add(rows, "Copy server address", () => PlayAction(() =>
        {
            csLobby.Refresh();
            var address = csLobby.JoinAddress;
            if (address.Length == 0) throw new InvalidOperationException("No current server address. Wait for Server running and try again.");
            Clipboard.SetText(address);
            copySession = "";
            commandFeedback.Text = "Copied " + address + ". In CS, open Find Servers → Favorites → Add a server. Paste, save and connect.";
        }));
        copyAddress.ToolTip = "Copy the address for the game’s Favorites list.";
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
            RequestJoin(csLobby.JoinOffer.Length > 0 ? "confirm" : "primary")));
        join.ToolTip = "Join with the ordinary game client. An open game stays in its current match until you choose to leave.";
        var spectator = Add(clients, "Launch Sandboxie spectator", () => PlayAction(() => RequestJoin("spectator")));
        var devLayout = new Cs16DevWindowLayout();
        var devStatus = Detail("");
        Func<int, long, bool> attachDevVision = null;
        Func<int, long, DevVisionPresentation> readDevVision = null;
        Action stopDevVision = null;
        DateTime devDeadline = DateTime.MinValue, devPreviewDeadline = DateTime.MinValue, nextLayoutSave = DateTime.MinValue;
        int devCameraPid = 0;
        long devCameraCreated = 0;
        string devSession = "";
        bool devRequested = false, devStreamOpened = false, devPlayerRequested = false;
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
                access.SelectedIndex = 0;
                StartSelectedServer(devTest: true);
            }
            devSession = csLobby.WorkerSession;
            devRequested = devStreamOpened = devPlayerRequested = false;
            devCameraPid = 0;
            devCameraCreated = 0;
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
            if (devPlayerRequested) disconnectDevPlayer?.Invoke();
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
        Space(play, devStatus, 3);
        var layoutActions = new WrapPanel();
        Space(play, layoutActions, 3);
        Add(layoutActions, "Save layout", () => PlayAction(devLayout.Remember));
        Add(layoutActions, "Restore layout", () => PlayAction(devLayout.Restore));
        Add(layoutActions, "Reset layout", () => PlayAction(devLayout.Reset));
        void CopyLiveCommand()
        {
            var command = csLobby.JoinCommand;
            if (command.Length == 0) throw new InvalidOperationException("The server has not confirmed a usable address yet. Try again when it is running.");
            Clipboard.SetText(command);
            commandFeedback.Text = "Copied " + csLobby.Server("endpoint") + ". Paste the command in the CS console.";
        }
        Add(clients, "Copy join command", () => PlayAction(() =>
        {
            csLobby.Refresh();
            if (csLobby.Ready) { CopyLiveCommand(); return; }
            if (!csLobby.Active)
            {
                bool usePrivate = csLobby.PrivateRetryAvailable || access.SelectedIndex == 0;
                string visibility = usePrivate ? "a private server on this PC" : "a server on the trusted LAN";
                if (MessageBox.Show(this, "There is no running Studio server. Start " + visibility + " and copy its join command when ready?",
                    "Copy join command", MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) return;
                if (usePrivate) access.SelectedIndex = 0;
                StartSelectedServer();
            }
            if (csLobby.State == "starting")
            {
                copySession = csLobby.WorkerSession;
                commandFeedback.Text = "Waiting to copy this server’s verified address…";
            }
            else commandFeedback.Text = "No current join address. Wait for Server running and try again.";
        }));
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
            copyAddress.Visibility = csLobby.JoinAddress.Length != 0 ? Visibility.Visible : Visibility.Collapsed;
            retryPrivate.Visibility = csLobby.PrivateRetryAvailable && access.SelectedIndex == 1 ? Visibility.Visible : Visibility.Collapsed;
            networkSettings.Visibility = csLobby.LanNetworkSettingsAvailable && access.SelectedIndex == 1 ? Visibility.Visible : Visibility.Collapsed;
            var lan = csLobby.HasLanEndpoint;
            RefreshAccessHint(lan);
            access.IsEnabled = !csLobby.Active;
            join.IsEnabled = csLobby.Ready && !csLobby.RestartingClient;
            join.Content = csLobby.RestartingClient ? "Waiting for CS to restart…" : csLobby.JoinOffer == "restart" ?
                "Restart CS and join" : csLobby.JoinOffer.Length > 0 ? "Leave current match and join" : "Join Studio server";
            AutomationProperties.SetName(join, (string)join.Content);
            spectator.IsEnabled = csLobby.Ready && !csLobby.RestartingClient && devSession.Length == 0;
            dev.IsEnabled = devSession.Length == 0;
            stopDev.IsEnabled = devSession.Length != 0 && !devWaitingToStop;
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
                    int.TryParse(csLobby.DevCamera("pid"), out var cameraPid);
                    long.TryParse(csLobby.DevCamera("created"), out var cameraCreated);
                    bool cameraKnown = cameraPid > 0 && cameraCreated > 0;
                    if (cameraKnown && (devCameraPid != cameraPid || devCameraCreated != cameraCreated))
                    {
                        if (devStreamOpened) stopDevVision?.Invoke();
                        devStreamOpened = false;
                        devCameraPid = cameraPid;
                        devCameraCreated = cameraCreated;
                        devPreviewDeadline = DateTime.UtcNow.AddSeconds(15);
                    }
                    if (!devStreamOpened && cameraKnown && DateTime.UtcNow < devPreviewDeadline)
                        devStreamOpened = attachDevVision?.Invoke(cameraPid, cameraCreated) == true;
                    int.TryParse(csLobby.DevCamera("player_pid"), out var playerPid);
                    long.TryParse(csLobby.DevCamera("player_created"), out var playerCreated);
                    bool playerKnown = playerPid > 0 && playerCreated > 0 && csLobby.FreshActorPacket &&
                        csLobby.Actor("host_team") is "t" or "ct";
                    if (!devPlayerRequested && playerKnown)
                    {
                        var player = Array.Find(VisionFrameSession.Enumerate(), item => item.Pid == playerPid &&
                            item.CreationFileTime == playerCreated);
                        if (player != null)
                        {
                            devLayout.Track("player", player);
                            if (csLobby.Actor("pilot_link") != "connected")
                                devPlayerRequested = connectDevPlayer?.Invoke(playerPid, playerCreated) == true;
                        }
                    }
                    bool playerConnected = playerKnown && csLobby.Actor("pilot_link") == "connected";
                    const string playerReady = "Player control connected. Use your existing F9 binding in CS.";
                    if (devStreamOpened)
                    {
                        var presentation = cameraKnown ? readDevVision(cameraPid, cameraCreated) : DevVisionPresentation.Unavailable;
                        string preview = presentation switch
                        {
                            DevVisionPresentation.Presented => "ReflexVision is watching ReflexCore.",
                            DevVisionPresentation.Conflicting => "ReflexVision preview does not match the current spectator. Check the stream.",
                            _ => "ReflexVision preview unavailable. Restore its windows or restart Dev test."
                        };
                        devStatus.Text = playerConnected ? preview + " " + playerReady : preview;
                    }
                    else
                    {
                        string status = csLobby.DevCamera("detail");
                        if (cameraKnown)
                            status = DateTime.UtcNow < devPreviewDeadline
                                ? "The spectator camera is ready. Opening ReflexVision."
                                : "ReflexVision could not open the verified spectator window. Check Vision or restart Dev test.";
                        else if (status.Length == 0)
                            status = "Waiting for the ordinary client. Use Join Studio server if needed, then choose T or CT.";
                        devStatus.Text = playerConnected ? status + " " + playerReady : status;
                    }
                }
                else if (devStreamOpened) devStatus.Text = "Waiting for current server and spectator status.";
            }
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
            if (copySession.Length > 0 && (csLobby.WorkerSession != copySession || csLobby.State != "starting"))
            {
                bool ready = csLobby.Ready && csLobby.WorkerSession == copySession;
                copySession = "";
                if (ready) PlayAction(CopyLiveCommand);
                else commandFeedback.Text = "No join command copied. This server did not become ready.";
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
                ? (lan ? "LAN server" : "Studio lobby") + "  ·  " + csLobby.Server("endpoint") + "\n" + csLobby.Detail
                : csLobby.Detail;
            bool live = csLobby.FreshActorPacket;
            var goal = live ? csLobby.Actor("goal") : "";
            if (goal.Length > 0)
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
        fixture.Children.Add(Detail("Shared Control is separate from teammate play. Physical input pauses it. Press F12 or Ctrl+Alt+P to stop."));
        var fixtureButtons = new WrapPanel { Margin = new Thickness(0, 8, 0, 0) };
        Add(fixtureButtons, "Open Shared Control tools", () => Tool("lab"));
        Add(fixtureButtons, "Open advanced plant fixture", () => Tool("practice"));
        fixture.Children.Add(fixtureButtons);
        advanced.Content = fixture;
        Space(diagnostics, advanced, 12);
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

    string StudioPlayerStatus()
    {
        if (!csLobby.Ready) return "";
        if (!csLobby.FreshActorPacket) return "Waiting for the game module";
        string mode = csLobby.Actor("pilot_mode");
        string user = csLobby.Actor("host_userid");
        string life = csLobby.Actor("host_life");
        string reason = csLobby.Actor("pilot_reason");
        if (mode.Length == 0) return "Update the server module for F9 player control.";
        if (csLobby.Actor("pilot_link") == "disconnected" && mode == "manual")
            return "Manual  ·  F9 disconnected for this Studio server";
        if (reason == "adapter_missing") return "Manual  ·  Install the compatible server movement adapter.";
        if (mode == "active" || mode == "pending")
        {
            if (user.Length == 0 || user == "0" || user != csLobby.Actor("pilot_userid") ||
                life.Length == 0 || life != csLobby.Actor("pilot_life"))
                return "Waiting for the game to confirm this player and life.";
            if (mode != "active" || !int.TryParse(csLobby.Actor("pilot_applied"), out int applied) || applied <= 0)
                return "Autopilot requested  ·  Waiting for the first game movement step.";
            return "Autopilot active  ·  player #" + user + "  ·  F9 to release";
        }
        return user == "" || user == "0" ? "Waiting for a local player" :
            "Manual  ·  player #" + user + "  ·  " + Display(csLobby.Actor("host_team")) +
            (reason == "manual" || (reason == "studio_disconnected" && csLobby.Actor("pilot_link") == "connected") ? "" : "  ·  " + Display(reason));
    }

    static string Display(string value) => value.Length == 0 ? "Unknown" : value.Replace('_', ' ').Replace('-', ' ');
}
