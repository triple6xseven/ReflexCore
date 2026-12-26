using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.IO;
using System.Linq;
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
        readonly Expander focus = new() { Header = "Find a field" };
        readonly ComboBox goal = new() { ItemsSource = OracleFieldReview.Goals, SelectedIndex = 0 };
        readonly TextBlock offer = Detail("", 12);
        readonly TextBlock suggestion = Detail("", 12);
        Button reviewFields, ask, cancel;
        OracleFieldReview reviewed;
        readonly OracleFieldReview.PresentationGate presentation = new();
        CancellationTokenSource pendingModel;
        string ModelState => pendingModel == null ? "Local model idle" :
            pendingModel.IsCancellationRequested ? "Closing local request" : "Local model requested";
        int choice = -1;
        string proposal, withdrawal;
        bool highlighted;

        void AddFocus(StackPanel parent)
        {
            var body = new StackPanel();
            focus.Content = body;
            AutomationProperties.SetName(focus, "Find a field");
            AutomationProperties.SetName(goal, "Field goal");
            AutomationProperties.SetAutomationId(offer, "Reviewed fields");
            AutomationProperties.SetAutomationId(suggestion, "Local field proposal");
            reviewFields = studio.LivingButton("Review fields", Review);
            ask = studio.LivingButton("Ask local model", Ask, true);
            cancel = studio.LivingButton("Cancel proposal", () => Withdraw("Cancelled. Review fresh fields to ask again."));
            Space(body, Detail("Find a label beside a number. Review the labels first. Local Ollama receives the goal, labels and units only. No clicks or typing.", 12), 4);
            Space(body, goal, 6);
            Space(body, reviewFields, 5);
            Space(body, offer, 5);
            Space(body, ask, 4);
            Space(body, cancel, 4);
            suggestion.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            Space(body, suggestion, 5);
            Space(parent, focus, 6);
            focus.Collapsed += (_, _) => Withdraw();
            goal.SelectionChanged += (_, _) => Withdraw();
            FocusButtons();
        }

        void FocusButtons()
        {
            bool busy = pendingModel != null;
            reviewFields.IsEnabled = !busy;
            reviewFields.Visibility = busy ? Visibility.Collapsed : Visibility.Visible;
            ask.Visibility = reviewed != null && !busy && reviewed.Submitted == 0 ? Visibility.Visible : Visibility.Collapsed;
            ask.IsEnabled = reviewed != null && !busy && reviewed.Submitted == 0 && PresentationCurrent();
            cancel.Visibility = busy && !pendingModel.IsCancellationRequested ? Visibility.Visible : Visibility.Collapsed;
            goal.IsEnabled = !busy;
        }

        void Withdraw(string reason = "")
        {
            if (reviewed?.Submitted > 0 && pendingModel != null && !pendingModel.IsCancellationRequested)
                studio.logs.Record(OperationalEvent.FieldWithdrawn, id);
            if (pendingModel != null && !pendingModel.IsCancellationRequested)
            {
                withdrawal = string.IsNullOrEmpty(reason) ? "Request closed. Review fresh fields." : reason;
                pendingModel.Cancel();
            }
            reviewed = null;
            presentation.Reset();
            highlighted = false;
            proposal = null;
            choice = -1;
            offer.Text = "";
            suggestion.Text = reason;
            if (pendingModel != null) suggestion.Text = "Request withdrawn. Waiting for the local provider to finish.";
            PaintChoice(null);
            FocusButtons();
        }

        bool PaintChoice(WindowTextReader.Word selected)
        {
            bool found = false;
            for (int i = 0; i < boxes.Children.Count && i < shown.Count; i++)
            {
                if (boxes.Children[i] is not Border b) continue;
                bool picked = shown[i] == selected;
                found |= picked;
                bool old = AutomationProperties.GetAutomationId(b) == "Proposed field";
                if (old == picked) continue;
                b.SetResourceReference(Border.BorderBrushProperty, picked ? "Accent" : "Accent2");
                b.BorderThickness = new Thickness(picked ? 4 : 2);
                AutomationProperties.SetAutomationId(b, picked ? "Proposed field" : "");
            }
            return found;
        }

        bool CanReview() =>
            focus.IsExpanded && inspect.IsChecked == true && counters.IsChecked != true &&
            displayed != null && drawn != null && drawn == reader?.Evidence &&
            drawn.IsFresh(FreshMs) && displayed.IsFresh(FreshMs) &&
            session?.CanPresent(drawn) == true && session.CanPresent(displayed);

        bool PresentationCurrent() => reviewed != null && presentation.Current(reader, drawn, displayed);

        void ObserveFieldPresentation(VisionFrameInfo support, VisionFrameInfo live, byte[] pixels)
        {
            if (reviewed != null) presentation.Observe(reader, support, live, pixels);
        }

        bool CheckReview(out OracleFieldReview.Pair[] items)
        {
            items = null;
            if (reviewed == null) return false;
            if (CanReview())
            {
                items = OracleFieldReview.Collect(reader.Result, shown);
                if (reviewed.Same(id, reader, drawn, goal.SelectedIndex, items)) return true;
            }
            Withdraw("The reading changed. Review fresh fields.");
            return false;
        }

        void Review()
        {
            if (pendingModel != null) return;
            Withdraw();
            if (!CanReview() || goal.SelectedIndex < 0)
            {
                suggestion.Text = "Wait for a live reading and choose a goal.";
                return;
            }
            var items = OracleFieldReview.Collect(reader.Result, shown);
            if (items.Length == 0)
            {
                suggestion.Text = "Need 1–6 distinct English labels with numbers to the right, repeated in two clear readings.";
                return;
            }
            string model;
            try { model = OracleFieldReview.LocalModel(studio.projectRoot); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or ArgumentException or InvalidOperationException)
            { model = null; }
            if (model == null)
            {
                suggestion.Text = "Check your local model in Models.";
                return;
            }
            reviewed = new OracleFieldReview(id, reader, drawn, goal.SelectedIndex, items, model);
            // No borrowed pixels are available at the review click. If the
            // displayed frame already advanced, require a fresh OCR receipt
            // at or after that unclassified frame before enabling Ask.
            presentation.Observe(reader, drawn, displayed, null);
            offer.Text = "Focused · Ollama · " + model + "\n" + string.Join("\n", items.Select((p, i) => $"{i + 1}. {p.Text} · {p.Unit}"));
            FocusButtons();
            if (!PresentationCurrent()) suggestion.Text = "Waiting for a current full-frame reading.";
        }

        void ShowFocus()
        {
            if (!CheckReview(out var now)) return;
            FocusButtons();
            // The old rectangles may still be visible on a newer frame even
            // when the complete field list is no longer corroborated.
            if (!PresentationCurrent())
            {
                PaintChoice(null);
                if (choice < 0 && proposal != null)
                    suggestion.Text = proposal + "\nCurrent view not yet corroborated.";
                else if (choice >= 0 || reviewed.Submitted == 0)
                    suggestion.Text = "Waiting for a current full-frame reading.";
                return;
            }
            if (choice < 0)
            {
                if (reviewed.Submitted == 0) suggestion.Text = "";
                else if (proposal != null) suggestion.Text = proposal;
                return;
            }
            if (drawn.Sequence <= reviewed.Submitted)
            {
                suggestion.Text = "Waiting for a newer observation.";
                return;
            }
            if (!PaintChoice(now[choice].Value))
            {
                Withdraw("The value is no longer visible. Review fresh fields.");
                return;
            }
            if (!highlighted) studio.logs.Record(OperationalEvent.FieldHighlighted, id);
            highlighted = true;
            suggestion.Text = proposal;
        }

        async void Ask()
        {
            if (pendingModel != null || !CheckReview(out _) || reviewed.Submitted != 0 ||
                !PresentationCurrent()) return;
            var approved = reviewed;
            var sourceId = id;
            withdrawal = null;
            var owner = pendingModel = new CancellationTokenSource();
            string root = studio.projectRoot;
            var token = owner.Token;
            FocusButtons();
            suggestion.Text = "Asking local model…";
            try
            {
                if (!session.IsCurrentFrame(displayed, FreshMs) || !PresentationCurrent() ||
                    OracleFieldReview.LocalModel(root) != approved.Model)
                {
                    Withdraw("Source or model changed. Review again.");
                    return;
                }
                string body = approved.Request(drawn);
                var elapsed = System.Diagnostics.Stopwatch.StartNew();
                studio.logs.Record(OperationalEvent.FieldRequested, sourceId);
                string output = await Task.Run(() => NativeRequest.Run(root, NativeRequest.Route.ReviewedFields,
                    body, token, null, out _), token);
                if (token.IsCancellationRequested || reviewed != approved || !CheckReview(out _)) return;
                if (!session.IsCurrentFrame(displayed, FreshMs))
                {
                    Withdraw("Preview changed. Review fresh fields.");
                    return;
                }
                choice = approved.Read(output, out proposal);
                studio.logs.Record(choice >= 0 ? OperationalEvent.FieldProposed : OperationalEvent.FieldWithheld,
                    sourceId, elapsed.ElapsedMilliseconds);
                ShowFocus();
            }
            catch (Exception ex) when (ex is OperationCanceledException or IOException or InvalidOperationException or
                ArgumentException or UnauthorizedAccessException or Win32Exception)
            {
                if (reviewed == approved) Withdraw("No verified reply. Review the current fields.");
            }
            finally
            {
                pendingModel = null;
                owner.Dispose();
                if (reviewed == null && id == sourceId && session != null && focus.IsExpanded)
                    suggestion.Text = withdrawal ?? "Request closed. Review fresh fields.";
                withdrawal = null;
                FocusButtons();
            }
        }
    }
}
