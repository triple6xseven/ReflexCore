using System;
using System.IO;
using System.Windows;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        sealed partial class TaskPanel
        {
            // A saved check describes the roles only. Bind it to a new example
            // inside this task, never to an unrelated open recorder lesson.
            sealed class ReportReview
            {
                internal bool Reusing;
                internal ReplayFileLesson.Proposal Proposal;
                internal ReplayFileLesson Approved;
            }

            readonly Button chooseReports, useReports;
            ReportReview reports;
            bool NeedsReference => request?.RequiredColumns != null || reports?.Reusing == true;
            ReplayFileLesson ActiveRule => reports != null ? reports.Approved :
                restrict.IsChecked == true ? desk.reference : null;

            internal void ForgetCheck(ReplayFileLesson check)
            {
                if (check == null) return;
                if (previousCheck == check) ClearRepeat();
                if (draft == null || ActiveRule != check) return;
                // Forgetting a recorder lesson also revokes any preview that
                // borrowed it. Do not silently turn it into an unchecked copy.
                request = request.RequireColumns(check.Columns);
                reports = new ReportReview();
                Invalidate();
                UpdateRule();
                NeedReports();
            }

            void NeedReports()
            {
                status.Text = "A report check is required";
                detail.Text = !NeedsReference
                    ? "Choose three correct reports or drop them on the teaching button."
                    : "Select Choose reference or drop one correct report on that button. Review the rule before copying.";
            }

            void ChooseReports()
            {
                if (!desk.CanSwitch || request?.Intent != ReplayIntent.Copy ||
                    request.Extension is not (".csv" or ".tsv") || draft == null) return;
                bool one = NeedsReference;
                var picker = new Microsoft.Win32.OpenFileDialog
                {
                    Title = one ? "Choose one correct reference report" : "Choose three correct reports",
                    Filter = "CSV or TSV (*.csv, *.tsv)|*.csv;*.tsv", CheckFileExists = true,
                    Multiselect = !one, RestoreDirectory = true, DereferenceLinks = false
                };
                try
                {
                    if (PickDialog(() => picker.ShowDialog(desk.panel) == true)) CheckReports(picker.FileNames);
                }
                catch (Exception) { detail.Text = "Could not open the picker. Drop your reports on the button instead."; }
            }

            async void CheckReports(string[] paths)
            {
                if (!desk.CanSwitch || request?.Intent != ReplayIntent.Copy ||
                    request.Extension is not (".csv" or ".tsv") || draft == null) return;
                string columns = request.RequiredColumns;
                bool reusing = reports?.Reusing == true;
                Invalidate();
                ClearRepeat();
                // Once a check is requested a failed read must never fall back
                // to an unfiltered copy. A new task explicitly clears the check.
                reports = new ReportReview { Reusing = reusing };
                UpdateRule();
                if (paths.Length != (NeedsReference ? 1 : 3)) { NeedReports(); return; }
                using var job = StartJob();
                status.Text = "Checking examples…";
                detail.Text = "Reading each report twice. Nothing has been copied.";
                try
                {
                    var proposal = columns != null ? await ReplayFileLesson.BindAsync(paths[0], columns, job.Token) :
                        reusing ? await ReplayFileLesson.BindReferenceAsync(paths[0], memory.ChecksFor(request), job.Token) :
                        await ReplayFileLesson.ProposeAsync(paths, job.Token);
                    if (!Current(job)) return;
                    job.Token.ThrowIfCancellationRequested();
                    reports.Proposal = proposal;
                    ReviewReports();
                }
                catch (Exception e)
                {
                    if (!Current(job)) return;
                    status.Text = job.IsCancellationRequested ? "Stopped" : "Check the examples";
                    detail.Text = e is InvalidDataException ? e.Message : "Choose local CSV or TSV files and try again.";
                }
                finally { EndJob(job); }
            }

            void ReviewReports()
            {
                status.Text = NeedsReference ? "Review the rule for this reference" : "Review what can change";
                detail.Text = reports.Proposal.Description + "\nColumn names and order must match. Nothing is copied until you confirm.";
                useReports.Visibility = Visibility.Visible;
            }

            void UseReports()
            {
                if (!desk.CanSwitch || reports?.Proposal == null) return;
                reports.Approved = reports.Proposal.Approve();
                if (reports.Reusing)
                {
                    request = request.RequireColumns(reports.Approved.Columns);
                    reports.Reusing = false;
                }
                reports.Proposal = null;
                UpdateRule();
                Preview();
            }
        }
    }
}
