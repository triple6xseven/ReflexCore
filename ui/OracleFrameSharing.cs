using System;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Threading;
using ReflexCore.Vision;
using Grant = ReflexCore.Studio.OracleObservationGrant;
using Wire = ReflexCore.Bridge.OracleObservationProtocol;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class OracleView
    {
        bool manualPreview;
        Border frameCard;
        TextBlock frameHint;
        TextBox frameCode;
        Button allowFrame;
        Grant frameGrant;
        CancellationTokenSource frameOwner;
        readonly DispatcherTimer frameExpiry = new() { Interval = TimeSpan.FromSeconds(1) };

        bool ManualFrame => manualPreview && session != null && displayed != null && picture.Source != null &&
            scanSource == null && trial == null && provider == null && studio.control == null;

        // The observation and shared-button grants are mutually exclusive.
        // Reuse the same toolbar position. Keep the preview at its normal size.
        void ShareCurrent()
        {
            if (session == null) { ReviewButtons(); return; }
            if (frameCard.Visibility == Visibility.Visible) { CloseFrameSharing(); return; }
            if (!ManualFrame) return;
            if (!studio.McpOn()) { Note("Enable MCP to share frame info."); return; }
            frameCard.Visibility = Visibility.Visible;
            studio.PreviewKeyDown += FrameEscape;
            frameHint.Text = "Paste the connection_instance from Codex’s get_connection_evidence. " +
                "This connection can read the preview size, frame number and age once. No image, text or controls.";
            frameCode.Focus();
        }

        void AddFrameCard(Grid surface)
        {
            var body = new StackPanel { Margin = new Thickness(14) };
            body.Children.Add(Heading("Share frame info with Codex", 15));
            frameHint = Detail("", 13);
            Space(body, frameHint, 6);
            frameCode = new TextBox { Padding = new Thickness(7, 5, 7, 5), IsUndoEnabled = false, MaxLength = 64,
                Background = Brush(studio.current.Card), Foreground = Brush(studio.current.Text) };
            AutomationProperties.SetName(frameCode, "Codex connection ID");
            frameCode.TextChanged += (_, _) => allowFrame.IsEnabled = ValidConnection(out _);
            Space(body, frameCode, 9);
            var actions = new WrapPanel();
            allowFrame = studio.LivingButton("Allow once", AllowFrame, true);
            allowFrame.IsEnabled = false;
            actions.Children.Add(allowFrame);
            var close = studio.LivingButton("Close and revoke", () => CloseFrameSharing());
            close.Margin = new Thickness(8, 0, 0, 0);
            actions.Children.Add(close);
            Space(body, actions, 9);
            frameCard = studio.LivingCard(new ScrollViewer { Content = body, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
            frameCard.MaxWidth = 454;
            frameCard.VerticalAlignment = VerticalAlignment.Center;
            frameCard.Visibility = Visibility.Collapsed;
            surface.Children.Add(frameCard);
            frameExpiry.Tick += (_, _) => {
                if (frameGrant?.Available != true || !FrameAllowed()) CloseFrameSharing("Frame permission ended.");
            };
        }

        bool ValidConnection(out Guid id) => Guid.TryParseExact(frameCode.Text, "N", out id) &&
            id != Guid.Empty && frameCode.Text == id.ToString("N") && frameOwner == null;

        bool FrameAllowed() => ManualFrame && studio.active == OraclePage && studio.IsVisible &&
            studio.WindowState != WindowState.Minimized && studio.mcpProbe == null && picture.IsVisible &&
            studio.McpOn() && !ControlWindow.Escape && !GlobalStop(started);

        Grant.Candidate CurrentFrame()
        {
            if (!FrameAllowed() || windows.SelectedItem is not VisionWindowSource source ||
                !preview.Source.SameWindow(source) || !ObservationWindows.Measure(source.Window, source.Pid, out var size))
                return default;
            return new Grant.Candidate(source, session, displayed, size.Width, size.Height);
        }

        bool VerifyFrame(Grant.Candidate item)
        {
            var current = CurrentFrame();
            return current.Source != null && current.Source.SameWindow(item.Source) &&
                ReferenceEquals(current.Session, item.Session) && ReferenceEquals(current.Frame, item.Frame) &&
                item.ClientWidth == current.ClientWidth && item.ClientHeight == current.ClientHeight &&
                session.IsCurrentFrame(item.Frame, FreshMs);
        }

        void AllowFrame()
        {
            if (!ValidConnection(out var client) || !frameCard.IsVisible) return;
            try
            {
                string generation = studio.ActivityGeneration();
                if (!Grant.TryIssue(client, CurrentFrame(), VerifyFrame, out var grant))
                {
                    frameHint.Text = "No fresh preview. Check MCP and restore the selected window.";
                    return;
                }
                var owner = frameOwner = new CancellationTokenSource();
                frameGrant = grant;
                frameCode.IsReadOnly = true;
                AutomationProperties.SetName(frameCode, "One-time frame ticket");
                frameCode.Text = grant.Ticket.ToString("N");
                frameCode.Focus();
                frameCode.SelectAll();
                allowFrame.Visibility = Visibility.Collapsed;
                frameHint.Text = "Copy this ticket to the same Codex connection. It expires in 30 seconds. Esc revokes access.";
                frameExpiry.Start();
                _ = ListenFrame(grant, owner, generation);
            }
            catch (Exception ex) when (BrowserCheckError(ex)) { CloseFrameSharing("Frame sharing unavailable."); }
        }

        async Task ListenFrame(Grant grant, CancellationTokenSource owner, string generation)
        {
            string note = "Frame permission ended.";
            try
            {
                await ServeObservation(generation, () => owner == frameOwner && grant.Available &&
                    FrameAllowed() && generation == studio.ActivityGeneration(), line => {
                        if (!Wire.TryParseRequest(line, out var request)) return Wire.UnavailablePayload;
                        if (!grant.TryRead(request.Connection, request.Ticket, CurrentFrame(), VerifyFrame, out var payload))
                            return Wire.UnavailablePayload;
                        note = "Frame ticket used.";
                        return payload;
                    }, owner.Token);
            }
            catch (Exception ex) when (BrowserCheckError(ex)) { note = "Frame sharing unavailable."; }
            finally
            {
                if (owner == frameOwner) CloseFrameSharing(note);
                owner.Dispose();
            }
        }

        void FrameEscape(object sender, KeyEventArgs e)
        {
            if (e.Key == Key.Escape) { CloseFrameSharing(); e.Handled = true; }
        }

        internal void CloseFrameSharing(string note = null)
        {
            if (frameCard?.Visibility != Visibility.Visible) return;
            studio.PreviewKeyDown -= FrameEscape;
            frameExpiry.Stop();
            frameGrant?.Revoke();
            frameGrant = null;
            var owner = frameOwner;
            frameOwner = null;
            frameCard.Visibility = Visibility.Collapsed;
            frameCode.Clear();
            frameCode.IsReadOnly = false;
            AutomationProperties.SetName(frameCode, "Codex connection ID");
            allowFrame.Visibility = Visibility.Visible;
            owner?.Cancel();
            if (note != null) Note(note);
        }
    }
}
