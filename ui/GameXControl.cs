using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class GameXView
    {
        readonly Sw includeBattles = new(false) { Content = "Include battles", Margin = new Thickness(10, 0, 10, 0) };
        readonly TextBlock codexState = Detail("", 12);
        Button codex;
        bool reloaded;

        void AddCodexControl(StackPanel container)
        {
            var row = new WrapPanel { Margin = new Thickness(0, 2, 0, 4) };
            codex = studio.LivingButton("Allow Codex tests · 15 min", ToggleControl);
            codex.ToolTip = "One local MCP client can scan, plan, find or open practice, show Live view and reload an idle game. Stop or Esc revokes access.";
            includeBattles.ToolTip = "Also allow private fights using the selected window, exercise and engine. One fight per command.";
            AutomationProperties.SetHelpText(codex, (string)codex.ToolTip);
            AutomationProperties.SetName(includeBattles, "Include battles");
            row.Children.Add(codex);
            row.Children.Add(includeBattles);
            row.Children.Add(codexState);
            container.Children.Add(row);
        }

        void SetControlButtons(bool free)
        {
            if (codex == null) return;
            bool shared = studio.control?.Game == true;
            codex.IsEnabled = shared || free && Enabled() && profile != null &&
                windows.SelectedItem != null && exercise.SelectedIndex >= 0 && !pendingObservation;
            includeBattles.IsEnabled = !shared && codex.IsEnabled;
            if (!shared)
            {
                codex.Content = "Allow Codex tests · 15 min";
                codexState.Text = !Enabled() ? "Enable MCP to connect." :
                    windows.SelectedItem == null ? "Select a window for Codex." : "One window · Stop or Esc ends access";
            }
        }

        void RefreshControl()
        {
            if (studio.control?.Game != true)
            {
                includeBattles.Put(false);
                Buttons();
                return;
            }
            codex.Content = "Disconnect Codex";
            int left = studio.control.Seconds;
            codexState.Text = (includeBattles.On ? "Tests and battles" : "Tests only") +
                $"  ·  {left / 60}:{left % 60:00}  ·  Stop or Esc ends access";
        }

        void ToggleControl()
        {
            if (studio.control?.Game == true) { studio.EndControl(); return; }
            if (!codex.IsEnabled || !Enabled() || windows.SelectedItem is not VisionWindowSource source) return;
            int choice = exercise.SelectedIndex;
            string expected = profile;
            bool attack = includeBattles.On;
            bool rapid = experimental.On;
            int mode = engine.SelectedIndex;
            bool Valid() => Enabled() && !scanning && !owner.Armed && profile == expected &&
                windows.SelectedItem == source && exercise.SelectedIndex == choice && mode == engine.SelectedIndex &&
                rapid == experimental.On && attack == includeBattles.On && ControlWindow.Current(source);
            var allowed = new Dictionary<string, GameXAction>
            {
                ["scan_only"] = GameXAction.Check, ["plan_only"] = GameXAction.Plan,
                ["find_practice"] = GameXAction.Find, ["open_practice"] = GameXAction.Open
            };
            if (reload.IsEnabled) allowed.Add("reload_game", GameXAction.Reload);
            if (attack)
            {
                allowed.Add("play_practice", GameXAction.Play);
                if (goblins.IsEnabled) allowed.Add("random_goblins", GameXAction.Goblins);
                if (random.IsEnabled) allowed.Add("random_village", GameXAction.Random);
                if (here.IsEnabled) allowed.Add("fight_here", GameXAction.Here);
            }

            void Dispatch(string key, Guid ticket)
            {
                var bridge = studio.control;
                try
                {
                    if (owner.Active != null || !bridge.Executing(ticket) || !Valid()) throw new InvalidOperationException();
                    if (key == "live_view")
                    {
                        ShowLive();
                        if (display?.IsVisible != true) throw new InvalidOperationException();
                        bridge.Finish(ticket, "done", "live_visible");
                        return;
                    }
                    var action = allowed[key];
                    if (action is not (GameXAction.Check or GameXAction.Plan) &&
                        !studio.IsActive && display?.IsActive != true && !ControlWindow.Foreground(source))
                    {
                        bridge.Finish(ticket, "blocked", "check_target");
                        return;
                    }
                    bool fixedTarget = action is GameXAction.Random or GameXAction.Goblins or GameXAction.Here or GameXAction.Reload;
                    uint mark = action is GameXAction.Check or GameXAction.Plan ? 0 : ControlWindow.InputMark();
                    reloaded = false;
                    Execute(owner.BeginControl(ticket, action, fixedTarget ? 0 : choice, expected, mark));
                }
                catch (Exception ex) when (BrowserCheckError(ex))
                {
                    bridge.Finish(ticket, "blocked", "check_target");
                }
            }

            try
            {
                var buttons = allowed.Keys.Concat(new[] { "live_view" }).ToArray();
                studio.BeginControl(new StudioControl("game", buttons, Dispatch, owner.Cancel), Valid, RefreshControl);
                Buttons();
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                state.Text = "Cannot share control. Check MCP and refresh the selected window.";
            }
        }

        void ReportControlStep(StudioControl channel, Guid id, GameXUpdate update)
        {
            if (update.Kind == "resumed") reloaded = true;
            string step = update.Kind switch
            {
                "phase" => "checking",
                "reconnect" => "reconnecting",
                "resumed" => "checking_home",
                "search" or "navigation" or "scroll" => "navigating",
                "approach" or "thinking" or "ranked" => "planning",
                "executing" or "order" or "deployed" => "deploying",
                "monitor" or "watching" or "meter" => "observing",
                _ => null
            };
            if (step != null) channel.Update(id, step);
        }

        void CompleteControl(StudioControl channel, Guid id, GameXAction action, bool stopped, int issue,
            int[] scored, PracticeRecord reading)
        {
            if (stopped || issue == 5) { channel.Finish(id, "stopped", "check_target"); return; }
            if (issue != 0) { channel.Finish(id, "blocked", FormattableString.Invariant($"gx_{issue:00}")); return; }
            if (reading?.Kind == PracticeRecord.Evidence.Final) scored = new[] { reading.Stars, reading.Damage };
            if (scored?.Length == 2)
            {
                channel.Finish(id, "done", FormattableString.Invariant($"final_{scored[0]}_{scored[1]}"));
                return;
            }
            var detail = action switch
            {
                GameXAction.Reload => reloaded ? "home_restored" : "already_home",
                GameXAction.Plan => "plan_ready",
                GameXAction.Find or GameXAction.Open or GameXAction.Check => lastScreen switch
                {
                    "field" => "field", "target" => "target", "practice" => "practice", "tabs" => "tabs",
                    "village" => "home", "armyReady" => "army", _ => "checked"
                },
                _ => null
            };
            channel.Finish(id, detail == null ? "unconfirmed" : "done", detail ?? "no_final");
        }
    }
}
