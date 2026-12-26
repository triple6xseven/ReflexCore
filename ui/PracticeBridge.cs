using ReflexCore.Vision;
using System;
using System.IO;
using System.IO.Pipes;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // Use the existing current-user Studio channel and supervisor identity.
    // Keep the passive activity endpoint read-only, with independent opt-in.
    internal static Task ServePractice(string generation, Func<bool> enabled,
        Func<string, string> handle, CancellationToken stop) =>
        ServeStudioRequests("Practice", generation, "GXB1", 64, enabled, handle, stop);

    internal static Task ServeControl(string generation, Func<bool> enabled,
        Func<string, string> handle, CancellationToken stop) =>
        ServeStudioRequests("Window", generation, "SW1", 128, enabled, handle, stop);

    static async Task ServeStudioRequests(string channel, string generation, string version, int limitBytes,
        Func<bool> enabled, Func<string, string> handle, CancellationToken stop)
    {
        while (!stop.IsCancellationRequested && enabled())
        {
            using var pipe = OpenCurrentUserPipe("ReflexCore.Studio." + channel + "." + generation);
            using var close = stop.Register(pipe.Dispose);
            await pipe.WaitForConnectionAsync(stop);
            using var bound = new CancellationTokenSource(TimeSpan.FromSeconds(2));
            using var limit = bound.Token.Register(pipe.Dispose);
            try
            {
                var bytes = new byte[limitBytes];
                int used = 0;
                while (used < bytes.Length)
                {
                    int read = await pipe.ReadAsync(bytes, used, bytes.Length - used, bound.Token);
                    if (read == 0) break;
                    used += read;
                    if (bytes[used - 1] != '\n') continue;
                    if (stop.IsCancellationRequested || bound.IsCancellationRequested || !enabled()) break;
                    string result = handle(Encoding.ASCII.GetString(bytes, 0, used - 1));
                    var reply = Encoding.UTF8.GetBytes(version + " " + result);
                    await pipe.WriteAsync(reply, 0, reply.Length, bound.Token);
                    break;
                }
            }
            // Disconnect drops only the reply. The accepted operation belongs to Studio.
            catch (Exception ex) when (ex is IOException or ObjectDisposedException or OperationCanceledException) { }
        }
    }

    sealed partial class GameXView
    {
        readonly TextBlock permission = Detail("", 12);
        readonly DispatcherTimer countdown = new() { Interval = TimeSpan.FromSeconds(1) };
        Button allow;
        CancellationTokenSource channel;
        VisionWindowSource permittedWindow;
        string arguments;

        void AddBridge(WrapPanel bar)
        {
            allow = studio.LivingButton("Allow Bridge once", ArmOrCopy);
            allow.Margin = new Thickness(8, 0, 0, 5);
            bar.Children.Add(allow);
            AutomationProperties.SetName(permission, "One-time practice request");
            permission.SetBinding(AutomationProperties.HelpTextProperty, new System.Windows.Data.Binding("Text") { Source = permission });
            countdown.Tick += (_, _) =>
            {
                if (owner.Armed && (!Enabled() || owner.SecondsLeft == 0))
                {
                    owner.Revoke();
                    state.Text = "Permission expired. No attempt started.";
                }
                Buttons();
            };
            studio.PreviewKeyDown += (_, e) =>
            {
                if (owner.Armed && e.Key == Key.Escape) { Stop(); e.Handled = true; }
            };
            studio.Deactivated += (_, _) => owner.RequireReview();
            studio.Closed += (_, _) => { owner.Cancel(); channel?.Cancel(); countdown.Stop(); };
        }

        bool Enabled() => studio.active == GameXPage && studio.gameXInstalled && studio.fieldWatch == null &&
            !string.IsNullOrEmpty(studio.projectRoot) && File.Exists(Path.Combine(studio.projectRoot, "data", "settings", "mcp.enabled"));

        void UpdateGrant(bool free)
        {
            allow.Content = owner.Pending ? "Start request" : owner.Armed ? "Copy request" : "Allow Bridge once";
            allow.IsEnabled = owner.Armed || free && channel != null && exercise.SelectedIndex >= 0 && windows.SelectedItem != null;
            allow.ToolTip = owner.Pending ? "Confirm the pending request for one Rust-only practice on this window." :
                owner.Armed ? "Copy the arguments for submit_practice. Return to Studio to start the request." :
                "With MCP on, allow one Rust-only practice on this window for 90 seconds. Stop cancels.";
            permission.Visibility = owner.Armed ? Visibility.Visible : Visibility.Collapsed;
            if (owner.Armed)
                permission.Text = $"Bridge · Rust only · {owner.SecondsLeft}s left · Stop cancels\nsubmit_practice  {arguments}";
            else
            {
                countdown.Stop();
                permittedWindow = null;
                arguments = null;
                permission.Text = "";
            }
        }

        void ArmOrCopy()
        {
            try
            {
                if (channel == null || !Enabled() || scanning || activeRun != null || studio.control != null ||
                    windows.SelectedItem is not VisionWindowSource window || !ControlWindow.Current(window))
                    throw new InvalidOperationException();
                if (owner.Armed)
                {
                    if (owner.SecondsLeft == 0 || !studio.IsActive || !TargetMatches()) throw new InvalidOperationException();
                    if (owner.Pending)
                    {
                        Execute(owner.Confirm(ControlWindow.InputMark()));
                        return;
                    }
                    owner.RequireReview();
                    Clipboard.SetText(arguments);
                    state.Text = "Request copied. Send it through Bridge, then choose Start request here.";
                    return;
                }
                var id = owner.Arm(exercise.SelectedIndex, profile, ControlWindow.InputMark());
                permittedWindow = window;
                var choice = new[] { "auto", "1", "2" }[owner.Selection];
                arguments = $"{{\"request_id\":\"{id:N}\",\"exercise\":\"{choice}\"}}";
                state.Text = "Waiting for one local Bridge goal. Keep Studio in front and release the controls.";
                countdown.Start();
            }
            catch (Exception ex) when (BrowserCheckError(ex) || ex is System.Runtime.InteropServices.ExternalException)
            {
                owner.Revoke();
                state.Text = "Permission cancelled. Check MCP and refresh the practice window.";
            }
            Buttons();
        }

        internal void UpdateBridge()
        {
            if (!Enabled())
            {
                var previous = channel;
                channel = null;
                previous?.Cancel();
                if (owner.Armed) Stop();
            }
            else if (channel == null)
            {
                channel = new CancellationTokenSource();
                _ = Listen(channel);
            }
            Buttons();
        }

        async Task Listen(CancellationTokenSource listener)
        {
            try
            {
                string generation = studio.ActivityGeneration();
                await ServePractice(generation, () => channel == listener && Enabled() &&
                    studio.ActivityGeneration() == generation, HandleGoal, listener.Token);
            }
            catch (Exception ex) when (BrowserCheckError(ex)) { }
            finally
            {
                if (channel == listener)
                {
                    channel = null;
                    owner.Revoke();
                    Buttons();
                    state.Text = "Practice Bridge unavailable. Reopen this page to reconnect. Local controls still work.";
                }
                listener.Dispose();
            }
        }

        bool TargetMatches() => studio.IsVisible && !scanning && studio.WindowState != WindowState.Minimized &&
            owner.Selection == exercise.SelectedIndex && permittedWindow == windows.SelectedItem &&
            ControlWindow.Current(permittedWindow);

        string HandleGoal(string line)
        {
            try
            {
                bool wasArmed = owner.Armed;
                if (wasArmed && (!studio.IsActive || !owner.Unchanged(ControlWindow.InputMark()))) owner.RequireReview();
                string result = owner.Receive(line, TargetMatches, Execute);
                if (result == "pending_approval") state.Text = "Bridge request received. Choose Start request to play once, or Stop.";
                if (result == "stopping") state.Text = "Bridge requested Stop. Releasing control…";
                if (wasArmed && !owner.Armed && result != "accepted")
                    state.Text = result == "cancelled" ? "Permission cancelled." : "Permission no longer valid. Check the window.";
                return result;
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                owner.Revoke();
                state.Text = "Could not verify the local practice record. Check history before retrying.";
                return "unresolved";
            }
            finally { Buttons(); }
        }
    }
}
