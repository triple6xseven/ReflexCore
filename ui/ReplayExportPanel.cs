using ReflexCore.Vision;
using System;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        ReplayExportLesson lesson;
        ReplayExportGoal localGoal;
        ReplayExportProposal proposal;
        ReplayExportAttempt export;
        ReplayOutput pickedResult;
        ReplayExportRecord lastExport;
        int permission;
        Button teach, bind, locate, runExport, revoke;
        Expander transfer;
        TextBlock transferState, transferOrigin;
        ExportMap exportMap;
        bool Exporting => role >= (int)ExportMode.Teach;

        FrameworkElement ExportPanel()
        {
            var body = new StackPanel { Margin = new Thickness(12) };
            body.Children.Add(Detail("Show one Export click in a test window. In each new layout, bind the correct result, reset the report and preview the target.", 12));
            transferOrigin = Detail("", 12);
            Space(body, transferOrigin, 5);
            var buttons = new WrapPanel();
            teach = Button("Teach Export", () => StartExport(ExportMode.Teach));
            bind = Button("Bind result…", BindResult);
            locate = Button("Preview target", () => StartExport(ExportMode.Preview));
            runExport = Button("Export once", () => StartExport(ExportMode.Send), true);
            revoke = Button("Forget skill", () => { ClearTransfer(true); Say("Export skill and local checks cleared."); });
            foreach (var b in new[] { teach, bind, locate, runExport, revoke }) buttons.Children.Add(b);
            Space(body, buttons, 8);
            transferState = Detail("Only the two Replay test apps can receive this command.");
            AutomationProperties.SetLiveSetting(transferState, AutomationLiveSetting.Polite);
            transferState.SetResourceReference(TextBlock.ForegroundProperty, "Accent2");
            exportMap = new ExportMap { Width = 138, Height = 84, Margin = new Thickness(8, 0, 0, 0) };
            Space(body, Row(transferState, exportMap), 5);
            Space(body, Detail("Return to the selected window after each step. Move the mouse or press Esc to stop execution. The skill stays in this panel.", 12), 6);
            transfer = new Expander { Header = "Teach and transfer Export  ·  Lab", Content = body };
            transfer.SetResourceReference(ForegroundProperty, "Text");
            return transfer;
        }

        void ClearTransfer(bool includeLesson)
        {
            permission++;
            proposal = null;
            localGoal = null;
            pickedResult = null;
            lastExport = null;
            if (includeLesson) lesson = null;
            if (transferState != null)
                transferState.Text = lesson == null ? "Choose a Replay test app and teach one Export click." :
                    "Export learned. Bind the result separately for this window.";
        }

        void RefreshTransfer(bool idle)
        {
            var selected = bindings[library.Active];
            string adapter = selected?.Label.StartsWith("ReplayFormsFixture ", StringComparison.Ordinal) == true ? "WinForms" :
                selected?.Label.StartsWith("ReplayWpfFixture ", StringComparison.Ordinal) == true ? "WPF" : null;
            bool fixture = adapter != null;
            transfer.Visibility = fixture || lesson != null ? Visibility.Visible : Visibility.Collapsed;
            transferOrigin.Visibility = lesson == null ? Visibility.Collapsed : Visibility.Visible;
            transferOrigin.Text = lesson == null ? "" : $"Taught in {lesson.Origin}  →  " +
                (!fixture ? "Choose a test window" : localGoal == null ? $"Bind a result in {adapter}" : $"Result bound in {adapter}");
            bool available = idle && !choosingOutput && fixture;
            teach.IsEnabled = locate.IsEnabled = available;
            bind.IsEnabled = available && lesson != null;
            revoke.IsEnabled = idle && (lesson != null || proposal != null);
            runExport.IsEnabled = available && proposal?.BelongsTo(lesson, localGoal) == true;
            exportMap.Set(proposal?.Button);
        }

        async void BindResult()
        {
            if (Busy || disposed || panel == null || lesson == null || choosingOutput || fileJob != null) return;
            ClearTransfer(false);
            int epoch = permission;
            var owner = panel;
            choosingOutput = true;
            Refresh();
            try
            {
                var picker = new Microsoft.Win32.OpenFileDialog
                {
                    Title = "Choose this test window's correct report.txt",
                    CheckFileExists = true, CheckPathExists = true, RestoreDirectory = true,
                    DereferenceLinks = false, Multiselect = false, AddExtension = false, Filter = "Report (report.txt)|report.txt"
                };
                if (picker.ShowDialog(owner) != true || permission != epoch) return;
                string path = picker.FileName;
                if (Path.GetFileName(path) != "report.txt") throw new InvalidDataException();
                var result = await Task.Run(() => ReplayOutput.Remember(path));
                if (permission != epoch || owner != panel || Busy || disposed) return;
                if (!result.MatchesDigest(ReplayExportBinding.ReportDigest)) throw new InvalidDataException();
                pickedResult = result;
            }
            catch (Exception)
            {
                if (epoch == permission && panel == owner)
                    transferState.Text = "Refused  ·  Choose a local report.txt for report 042 from this fixture.";
                return;
            }
            finally { choosingOutput = false; Refresh(); }
            StartExport(ExportMode.Result);
        }

        void StartExport(ExportMode mode)
        {
            var selected = bindings[library.Active];
            if (selected == null || Busy || disposed || panel == null || blocked || choosingOutput || fileJob != null) return;
            if (mode == ExportMode.Teach) ClearTransfer(true);
            if (mode == ExportMode.Preview) proposal = null;
            if (mode == ExportMode.Result && (lesson == null || pickedResult == null)) return;
            if (mode == ExportMode.Send && proposal?.BelongsTo(lesson, localGoal) != true) return;
            if (permission < 1) permission = 1;
            lastExport = null;
            Begin((int)mode, selected);
        }

        void PrepareExport()
        {
            var mode = (ExportMode)role;
            export = new ReplayExportAttempt(studio.projectRoot, target, mode, permission, lesson, localGoal, proposal, pickedResult);
            if (mode == ExportMode.Send) proposal = null;
            pickedResult = null;
        }

        void AdvanceExport(int now)
        {
            if (export.Mode != ExportMode.Teach && ReplayTarget.Mouse.AnyButton) { Stop(); return; }
            if (export.Step(now)) { CompleteExport(); return; }
            if (export.Sent && !dispatched)
            {
                dispatched = true;
                studio.logs.Record(OperationalEvent.ReplayDispatched);
            }
            if (status != export.Status) Progress(export.Status, now);
        }

        void CompleteExport()
        {
            if (export.Demonstrated != null) lesson = export.Demonstrated;
            if (export.Learned != null) localGoal = export.Learned;
            if (export.Located != null) proposal = export.Located;
            Finish(export.Status);
        }

        void ReleaseExport()
        {
            if (!Exporting) return;
            if (role == (int)ExportMode.Send) proposal = null;
            pickedResult = null;
            if (export == null) return;
            export.Dispose();
            if (!disposed && panel != null) lastExport = new ReplayExportRecord(export);
            export = null;
        }
    }

    // Render only the proposed button in the current client, never pixels.
    sealed class ExportMap : FrameworkElement
    {
        ReplayExportObservation seen;
        internal void Set(ReplayExportObservation value)
        {
            seen = value;
            Visibility = value == null ? Visibility.Collapsed : Visibility.Visible;
            InvalidateVisual();
        }

        protected override void OnRender(DrawingContext dc)
        {
            if (seen == null) return;
            double scale = Math.Min((ActualWidth - 8) / seen.Width, (ActualHeight - 8) / seen.Height);
            if (scale <= 0) return;
            var b = seen.Button;
            var accent = (Brush)FindResource("Accent2");
            dc.DrawRoundedRectangle(null, new Pen((Brush)FindResource("LivingLine"), 1),
                new Rect(4, 4, scale * seen.Width, scale * seen.Height), 4, 4);
            dc.DrawRoundedRectangle(null, new Pen(accent, 2),
                new Rect(4 + b.X * scale, 4 + b.Y * scale, scale * b.Width, scale * b.Height), 2, 2);
            dc.DrawEllipse(accent, null, new Point(4 + seen.X * scale, 4 + seen.Y * scale), 3, 3);
        }
    }
}
