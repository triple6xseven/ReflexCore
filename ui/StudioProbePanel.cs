using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    StudioProbePanel mcpProbe;

    sealed class StudioProbePanel
    {
        readonly StudioWindow studio;
        readonly Window dialog;
        readonly Button allow, stop;
        readonly TextBlock permission, receipt;
        readonly DispatcherTimer countdown = new() { Interval = TimeSpan.FromSeconds(1) };
        StudioProbe probe;
        CancellationTokenSource lifetime;
        string generation;
        bool receiptShown;

        internal FrameworkElement View { get; }

        internal StudioProbePanel(StudioWindow studio, Window dialog)
        {
            this.studio = studio;
            this.dialog = dialog;
            var panel = new StackPanel { Margin = new Thickness(0, 12, 0, 0) };
            panel.Children.Add(Label("Studio connection test", 13));
            panel.Children.Add(new TextBlock {
                Text = "One local client, one test for 90 seconds. Updates this Studio indicator only.",
                TextWrapping = TextWrapping.Wrap, Foreground = Brush(studio.current.Sub),
                Margin = new Thickness(0, 4, 0, 4)
            });
            var buttons = new WrapPanel();
            allow = Command("Allow one connection test", Arm);
            stop = Command("Stop", () => Revoke());
            AutomationProperties.SetName(stop, "Stop Studio connection test");
            foreach (var button in new[] { allow, stop })
            {
                button.Padding = new Thickness(13, 6, 13, 6);
                button.Margin = new Thickness(0, 0, 7, 5);
                button.SetResourceReference(Control.TemplateProperty, "MaterialButtonTemplate");
                buttons.Children.Add(button);
            }
            panel.Children.Add(buttons);
            permission = new TextBlock { Text = "Not authorized.", TextWrapping = TextWrapping.Wrap,
                Foreground = Brush(studio.current.Sub) };
            AutomationProperties.SetName(permission, "Studio connection test permission");
            panel.Children.Add(permission);
            receipt = new TextBlock { Text = "No connection test executed.", TextWrapping = TextWrapping.Wrap,
                Foreground = Brush(studio.current.Text) };
            AutomationProperties.SetName(receipt, "Studio connection test receipt");
            panel.Children.Add(receipt);
            View = panel;

            countdown.Tick += (_, _) => Refresh();
            dialog.StateChanged += (_, _) => Refresh();
            dialog.IsVisibleChanged += (_, _) => Refresh();
            dialog.Activated += (_, _) => Refresh();
            UpdateButtons();
        }

        bool Eligible() => dialog.IsVisible && dialog.WindowState != WindowState.Minimized &&
            studio.IsVisible && studio.WindowState != WindowState.Minimized &&
            !string.IsNullOrEmpty(studio.projectRoot) &&
            File.Exists(Path.Combine(studio.projectRoot, "data", "settings", "mcp.enabled"));

        bool Available(StudioProbe expected, CancellationTokenSource owner, string instance)
        {
            if (probe != expected || lifetime != owner || expected.Expired || !Eligible()) return false;
            try { return studio.ActivityGeneration() == instance; }
            catch (Exception ex) when (BrowserCheckError(ex)) { return false; }
        }

        void UpdateButtons()
        {
            allow.IsEnabled = probe == null && Eligible();
            stop.IsEnabled = probe != null;
        }

        internal void Refresh()
        {
            if (probe != null)
            {
                if (probe.Expired) { Revoke("Permission expired."); return; }
                if (!Available(probe, lifetime, generation)) { Revoke(); return; }
                permission.Text = probe.Consumed
                    ? $"Receipt only: {probe.SecondsLeft}s remaining."
                    : $"One test allowed: {probe.SecondsLeft}s remaining.";
                if (probe.Consumed && !receiptShown) receipt.Text = "No connection test executed.";
            }
            UpdateButtons();
        }

        // The only effect of a remote probe is this local receipt label. The
        // grant is created by the local button, never by the MCP transport.
        void Arm()
        {
            if (probe != null || !Eligible()) return;
            try
            {
                string instance = studio.ActivityGeneration();
                var expected = new StudioProbe(() => {
                    receipt.Text = "Connection test acknowledged.";
                    receiptShown = true;
                });
                var owner = new CancellationTokenSource();
                probe = expected;
                lifetime = owner;
                generation = instance;
                receiptShown = false;
                receipt.Text = "Awaiting receipt.";
                countdown.Start();
                Refresh();
                if (lifetime == owner) _ = Listen(expected, owner, instance);
                else owner.Dispose();
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                Revoke("Connection test unavailable. Check MCP and the running Studio.");
            }
        }

        async Task Listen(StudioProbe expected, CancellationTokenSource owner, string instance)
        {
            bool failed = false;
            try
            {
                await ServeProbe(instance, () => Available(expected, owner, instance), line => {
                    string result = expected.Receive(line);
                    // Do not revoke a just-accepted receipt before it can return.
                    // Expiry and stop still close the listener immediately.
                    if (lifetime == owner)
                    {
                        if (result.StartsWith("unconfirmed ", StringComparison.Ordinal))
                        {
                            receiptShown = true;
                            receipt.Text = "Connection test outcome unconfirmed.";
                        }
                        else if (expected.Consumed && !receiptShown)
                            receipt.Text = "No connection test executed.";
                    }
                    return result;
                }, owner.Token);
            }
            catch (Exception ex) when (BrowserCheckError(ex) || ex is ObjectDisposedException)
            {
                failed = !owner.IsCancellationRequested;
            }
            finally
            {
                if (lifetime == owner)
                    Revoke(failed ? "Connection test unavailable. Check MCP and the running Studio." :
                        expected.Expired ? "Permission expired." : "Permission stopped.");
                owner.Dispose();
            }
        }

        internal void Revoke(string message = "Permission stopped.")
        {
            var previous = probe;
            probe = null;
            var owner = lifetime;
            lifetime = null;
            generation = null;
            countdown.Stop();
            previous?.Close();
            owner?.Cancel();
            permission.Text = message;
            if (!receiptShown) receipt.Text = "No connection test executed.";
            UpdateButtons();
        }
    }
}
