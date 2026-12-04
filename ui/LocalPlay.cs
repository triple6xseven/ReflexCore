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
            stopServer.IsEnabled = csLobby.Active && (csLobby.State == "starting" || csLobby.Ready);
            var stopLabel = csLobby.State == "starting" ? "Cancel startup" : "Stop local server";
            stopServer.Content = stopLabel;
            AutomationProperties.SetName(stopServer, stopLabel);
        }

        startServer = Add(rows, "Start local teammate", () => PlayAction(() =>
        {
            if (csLobby.Active) return;
            commandFeedback.Text = "";
            csLobby.Start(projectRoot);
            state.Text = "Server starting…";
            notice.Text = csLobby.Detail;
            RefreshServerActions();
        }), true);
        stopServer = Add(rows, "Stop local server", () => PlayAction(() =>
        {
            if (!stopServer.IsEnabled) return;
            csLobby.Stop();
            state.Text = "Server stopping…";
            notice.Text = csLobby.Detail;
            RefreshServerActions();
        }));
        var clients = new WrapPanel();
        Space(play, clients, 8);
        var join = Add(clients, "Launch and join local game", () => PlayAction(() => csLobby.Request("join", "primary")));
        var spectator = Add(clients, "Launch Sandboxie spectator", () => PlayAction(() => csLobby.Request("join", "spectator")));
        var copy = Add(clients, "Copy join command", () => PlayAction(() =>
        {
            if (csLobby.Port < 1 || csLobby.Port > 65535) return;
            Clipboard.SetText("exec reflexcore-lobby.cfg; connect 127.0.0.1:" + csLobby.Port);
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
                commandFeedback.Text = result.ExitCode == 0 ? "Keys installed. Use H for teammate orders and F9 to enable Learning in the private lobby." :
                    "Could not install keys. Choose hl.exe next to its cstrike folder.";
            });
        }));

        var actor = Detail("Join a team. H opens teammate orders. F9 enables the teammate and Learning.");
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
            join.IsEnabled = spectator.IsEnabled = copy.IsEnabled = csLobby.Ready;
            commands.IsEnabled = profiles.IsEnabled = csLobby.Ready &&
                (csLobby.Actor("team") == "t" || csLobby.Actor("team") == "ct");
            state.Text = csLobby.State switch
            {
                "starting" => "Server starting…",
                "running" => "Server running",
                "stopping" => "Server stopping…",
                "failed" => "Server unavailable",
                _ => "Server stopped"
            };
            notice.Text = csLobby.Detail;
            var goal = csLobby.Actor("goal");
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

    static string Display(string value) => value.Length == 0 ? "Unknown" : value.Replace('_', ' ').Replace('-', ' ');
}
