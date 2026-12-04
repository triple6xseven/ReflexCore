using Microsoft.Win32;
using System;
using System.ComponentModel;
using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    readonly Cs16LobbySession csLobby = new();
    Action refreshCs16Learning;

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
        access.SelectionChanged += (_, _) => accessHint.Text = access.SelectedIndex == 1
            ? "Other players on your private network can join. Start only on a trusted network." : "";
        Space(play, accessHint, 2);
        Space(play, rows, 10);

        void PlayAction(Action callback)
        {
            try { callback(); }
            catch (Exception ex) when (ex is IOException || ex is Win32Exception ||
                ex is InvalidOperationException || ex is UnauthorizedAccessException)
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

        void StartSelectedServer()
        {
            if (csLobby.Active) return;
            commandFeedback.Text = "";
            csLobby.Start(projectRoot, access.SelectedIndex == 1);
            state.Text = "Server starting…";
            notice.Text = csLobby.Detail;
            RefreshServerActions();
        }

        startServer = Add(rows, "Start local teammate", () => PlayAction(StartSelectedServer), true);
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
        var clients = new WrapPanel();
        Space(play, clients, 8);
        var join = Add(clients, "Join Studio server", () => PlayAction(() =>
        {
            csLobby.Request("join", csLobby.HasJoinOffer ? "confirm" : "primary");
            commandFeedback.Text = "";
        }));
        join.ToolTip = "Connect the ordinary game client to this Studio server. Moving an open Steam game requires confirmation.";
        var spectator = Add(clients, "Launch Sandboxie spectator", () => PlayAction(() => csLobby.Request("join", "spectator")));
        var copy = Add(clients, "Copy join command", () => PlayAction(() =>
        {
            if (csLobby.Port < 1 || csLobby.Port > 65535) return;
            var endpoint = csLobby.Server("endpoint");
            if (endpoint.Length == 0) return;
            Clipboard.SetText("exec reflexcore-lobby.cfg; connect " + endpoint);
            commandFeedback.Text = "Paste the command into the console of your open Counter-Strike client.";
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

        var pilot = Heading("", 16);
        AutomationProperties.SetLiveSetting(pilot, AutomationLiveSetting.Polite);
        Space(play, pilot, 4);
        Space(play, Detail("F9  ·  Play as me / return to manual     H  ·  Teammate orders     J  ·  Practice bots"), 6);
        var linkRow = new WrapPanel();
        Space(play, linkRow, 4);
        string requestedLink = null;
        DateTime requestedAt = DateTime.MinValue;
        var link = Add(linkRow, "Disconnect Reflex from my player", () => PlayAction(() =>
        {
            var mode = csLobby.Actor("pilot_link") == "connected" ? "disconnected" : "connected";
            csLobby.Request("pilot-link", mode);
            requestedLink = mode;
            requestedAt = DateTime.UtcNow;
        }));
        link.ToolTip = "Enable or release F9 for your player on this Studio server. Your game, teammate and Learning keep running.";
        var linkStatus = Detail("");
        AutomationProperties.SetLiveSetting(linkStatus, AutomationLiveSetting.Polite);
        Space(play, linkStatus, 2);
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
            access.IsEnabled = !csLobby.Active;
            join.IsEnabled = csLobby.Ready;
            join.Content = csLobby.HasJoinOffer ? "Leave current match and join" : "Join Studio server";
            AutomationProperties.SetName(join, (string)join.Content);
            spectator.IsEnabled = copy.IsEnabled = csLobby.Ready;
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
            notice.Text = csLobby.Ready ? "Studio lobby  ·  " + csLobby.Server("endpoint") + "\n" + csLobby.Detail : csLobby.Detail;
            bool live = csLobby.FreshActorPacket;
            var acknowledgedLink = live ? csLobby.Actor("pilot_link") : "";
            bool knownLink = acknowledgedLink == "connected" || acknowledgedLink == "disconnected";
            if (!csLobby.Ready || (requestedLink == acknowledgedLink &&
                (requestedLink != "disconnected" || csLobby.Actor("pilot_mode") == "manual"))) requestedLink = null;
            bool pendingLink = requestedLink != null && DateTime.UtcNow - requestedAt < TimeSpan.FromSeconds(5);
            link.IsEnabled = knownLink && !pendingLink;
            linkRow.Visibility = csLobby.Ready && knownLink ? Visibility.Visible : Visibility.Collapsed;
            link.Content = acknowledgedLink == "connected" ? "Disconnect Reflex from my player" : "Reconnect Reflex to my player";
            AutomationProperties.SetName(link, (string)link.Content);
            linkStatus.Text = pendingLink ? "Waiting for the game to acknowledge the player connection…" :
                requestedLink != null ? "The game has not confirmed the player connection. Check the match and retry." : "";
            pilot.Text = StudioPlayerStatus();
            var goal = live ? csLobby.Actor("goal") : "";
            if (goal.Length > 0)
            {
                var camera = csLobby.Actor("camera");
                actor.Text = "Team " + Display(csLobby.Actor("team")) + "  ·  Round " + Display(csLobby.Actor("round")) +
                    "  ·  Bomb " + Display(csLobby.Actor("bomb")) + "\nGoal " + Display(goal) +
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

        BuildLocalListen(Group("My player · F9 control", "\uE7FC"));
        BuildPlayLearning(Group("Learning", "\uE81C"));
        BuildPlayVision(Group("Vision", "\uE890"));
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
        localPlay.IsVisibleChanged += (_, _) => { poll.IsEnabled = localPlay.IsVisible; if (poll.IsEnabled) Refresh(); };
        Closed += (_, _) => { poll.Stop(); csLobby.Dispose(); };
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
            (reason == "manual" ? "" : "  ·  " + Display(reason));
    }

    static string Display(string value) => value.Length == 0 ? "Unknown" : value.Replace('_', ' ').Replace('-', ' ');
}
