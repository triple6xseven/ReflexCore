using ReflexCore.Vision;
using System;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class OracleView
    {
        Button share;
        CancellationTokenSource provider;
        bool sharing => studio.control?.Game == false;

        void AddSharedButtons(WrapPanel bar)
        {
            share = studio.LivingButton("Share buttons…", ReviewButtons);
            share.Margin = new Thickness(0, 0, 10, 0);
            share.ToolTip = "Choose individual Windows buttons for one local Codex client. Observation stays separate.";
            AutomationProperties.SetHelpText(share, (string)share.ToolTip);
            bar.Children.Add(share);
        }

        void ShowSharing()
        {
            if (sharing)
            {
                int left = studio.control.Seconds;
                share.Content = "Disconnect Codex";
                state.Text = $"{studio.control.Status}  ·  {left / 60}:{left % 60:00}  ·  Esc stops control";
            }
            else
            {
                share.Content = "Share buttons…";
                state.Text = "Button sharing off";
            }
            UpdateButtons();
        }

        ControlButton[] Choose(ControlButton[] available)
        {
            var dialog = new Window { Owner = studio, Title = "Share selected buttons", ShowInTaskbar = false,
                WindowStartupLocation = WindowStartupLocation.CenterOwner, Width = 480, Height = 470,
                MinWidth = 390, MinHeight = 340, Background = Brush(studio.current.Bg), Foreground = Brush(studio.current.Text) };
            dialog.Resources.MergedDictionaries.Add(studio.Resources);
            var panel = new DockPanel { Margin = new Thickness(18) };
            var intro = Detail("Choose up to eight buttons for one local MCP client. Codex will see these labels and can press the buttons repeatedly for 15 minutes. Share only actions you trust. Esc ends access.", 13);
            intro.TextWrapping = TextWrapping.Wrap;
            DockPanel.SetDock(intro, Dock.Top);
            panel.Children.Add(intro);
            var actions = new WrapPanel { Margin = new Thickness(0, 12, 0, 0) };
            var allow = studio.LivingButton("Share for 15 min", () => dialog.DialogResult = true, true);
            allow.IsEnabled = false;
            actions.Children.Add(allow);
            var cancel = studio.LivingButton("Cancel", () => dialog.DialogResult = false);
            cancel.IsCancel = true;
            cancel.Margin = new Thickness(10, 0, 0, 0);
            actions.Children.Add(cancel);
            DockPanel.SetDock(actions, Dock.Bottom);
            panel.Children.Add(actions);
            var list = new StackPanel();
            var checks = available.Select(item => new CheckBox { Content = new TextBlock { Text = item.Name },
                Foreground = dialog.Foreground, Margin = new Thickness(0, 7, 0, 7) }).ToArray();
            foreach (var check in checks)
            {
                check.Click += (_, _) => allow.IsEnabled = checks.Count(b => b.IsChecked == true) is >= 1 and <= 8;
                list.Children.Add(check);
            }
            panel.Children.Add(new ScrollViewer { Content = list, Margin = new Thickness(0, 12, 0, 0),
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
            dialog.Content = panel;
            return dialog.ShowDialog() == true ? available.Where((_, i) => checks[i].IsChecked == true).ToArray() : null;
        }

        // Wait off the UI thread, including when a third-party provider blocks.
        // Keep the single-provider slot occupied until that call actually returns.
        async Task<T> Provider<T>(Func<CancellationToken, T> call)
        {
            if (provider != null) throw new InvalidOperationException();
            var pending = provider = new CancellationTokenSource(TimeSpan.FromSeconds(5));
            UpdateButtons();
            var work = Task.Run(() => call(pending.Token));
            async Task Release()
            {
                try { await work; }
                catch (Exception ex) when (ControlButton.ProviderFailure(ex)) { }
                finally
                {
                    provider = null;
                    pending.Dispose();
                    UpdateButtons();
                }
            }
            _ = Release();
            if (await Task.WhenAny(work, Task.Delay(5200)) != work) throw new TimeoutException();
            return await work;
        }

        async void ReviewButtons()
        {
            if (sharing) { studio.EndControl(); return; }
            if (!studio.McpOn()) { state.Text = "Enable MCP to share buttons."; return; }
            if (session != null || windows.SelectedItem is not VisionWindowSource source) return;
            bool Valid() => studio.active == OraclePage && windows.SelectedItem == source &&
                session == null && ControlWindow.Current(source);
            try
            {
                if (!Valid()) throw new InvalidOperationException();
                state.Text = "Looking for Windows buttons…";
                var available = await Provider(token => ControlButton.Discover(source, token));
                if (!Valid()) return;
                state.Text = available.Length == 0 ? "No unique accessible buttons found." : "Button sharing off";
                if (available.Length == 0 || Choose(available) is not { Length: >= 1 and <= 8 } offered) return;
                string[] choices = offered.Select((b, i) => $"b{i + 1}=" +
                    Convert.ToBase64String(Encoding.UTF8.GetBytes(b.Name))).ToArray();
                var access = new StudioControl("desktop", choices, (key, ticket) =>
                    PressButton(ticket, source, offered[key[1] - '1']), () => provider?.Cancel());
                studio.BeginControl(access, Valid, ShowSharing);
            }
            catch (Exception ex) when (ControlButton.ProviderFailure(ex))
            {
                state.Text = "Buttons unavailable. Choose a visible main window and check MCP.";
            }
        }

        async void PressButton(Guid ticket, VisionWindowSource source, ControlButton button)
        {
            var access = studio.control;
            try
            {
                uint mark = ControlWindow.InputMark();
                if (provider != null || !ControlWindow.Foreground(source) && !studio.IsActive ||
                    !await ControlWindow.Focus(source, mark, studio.controlPipe.Token) ||
                    studio.control != access || !access.Executing(ticket) || !studio.ControlAvailable())
                    throw new InvalidOperationException();
                var status = await Provider(token => button.Press(source, mark, token));
                if (status is "effect_unknown" or "button_changed") access.Finish(ticket, "invoked", status);
                else access.Finish(ticket, status == "blocked" ? "blocked" : "unconfirmed", "check_target");
            }
            catch (Exception ex) when (ControlButton.ProviderFailure(ex))
            {
                access.Finish(ticket, "unconfirmed", "check_target");
            }
        }
    }
}
