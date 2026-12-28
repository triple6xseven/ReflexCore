using ReflexCore.Vision;
using System;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class GameXView
    {
        readonly Sw keepLessons = new(false)
        {
            Content = "Remember verified openings on this PC",
            HorizontalAlignment = HorizontalAlignment.Left,
            ToolTip = "Off at startup. Save up to 64 results. Compare the last 16 for this route, engine and controller. Turning this off keeps saved results."
        };
        readonly ComboBox length = new()
        {
            ItemsSource = new[] { 3, 5, 8 }, SelectedIndex = 1, MinWidth = 56,
            Margin = new Thickness(0, 0, 8, 4), VerticalAlignment = VerticalAlignment.Center
        };
        readonly WrapPanel courseBar = new() { Visibility = Visibility.Collapsed };
        readonly TextBlock courseHint = Detail("", 12);
        Button train;
        bool trainingCapable;
        AssaultSeries series;

        void AddTraining(StackPanel top, StackPanel reviewPanel)
        {
            train = studio.LivingButton("Train on villages", Train);
            train.Margin = new Thickness(0, 0, 8, 4);
            train.ToolTip = "Runs the selected number of ordinary private matches. Each search spends the displayed game gold. Stop the series with Ctrl+F10.";
            ToolTipService.SetShowOnDisabled(train, true);
            AutomationProperties.SetAutomationId(train, "Train on villages");
            AutomationProperties.SetName(length, "Number of private matches");
            AutomationProperties.SetName(courseHint, "Training progress");
            AutomationProperties.SetAutomationId(keepLessons, "Remember verified openings");
            courseHint.VerticalAlignment = VerticalAlignment.Center;
            courseHint.Margin = new Thickness(0, 0, 0, 4);
            courseBar.Children.Add(length);
            courseBar.Children.Add(train);
            courseBar.Children.Add(courseHint);
            top.Children.Add(courseBar);
            Space(reviewPanel, keepLessons, 8);
            Space(reviewPanel, Detail("Each opening earns one point per percent damage and 25 per star. Learning requires a troop change and a final screen. No images or coordinates are stored.", 12), 4);
        }

        void RefreshTraining()
        {
            if (train == null) return;
            bool available = experimental.Visibility == Visibility.Visible;
            keepLessons.IsEnabled = available && activeRun == null && !scanning && series == null && !owner.Armed && studio.control == null;
            bool show = available && experimental.On && engine.SelectedIndex == 0;
            courseBar.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
            if (series != null)
            {
                train.IsEnabled = length.IsEnabled = false;
                courseHint.Text = series.Summary + " · Ctrl+F10 stops all";
                return;
            }
            bool selected = windows.SelectedItem is VisionWindowSource;
            length.IsEnabled = show && random.IsEnabled && trainingCapable;
            train.IsEnabled = length.IsEnabled && keepPlaying.On && selected;
            courseHint.Text = !trainingCapable ? "Training requires a newer signed controller. Single matches are unchanged." :
                !selected ? "Select one simulator window." :
                !keepPlaying.On ? "Turn on Keep playing for a background series." :
                "Uses game gold per search · Ctrl+F10 stops all";
        }

        // Reading lessons changes the selector only. They are never tickets.
        AssaultMemory CompareOpenings(AssaultMemory session, GameXAction action, int mode)
        {
            if (session == null || !keepLessons.On || mode == 1) return session;
            try
            {
                return AssaultLesson.Recall(AssaultLesson.Location, session.Profile, action, mode, recentResults.Select(r => r.Lesson));
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                keepLessons.Put(false);
                Note("Could not read opening history. Using this session only.");
                return session;
            }
        }

        void Learn(AssaultLesson lesson, AssaultMemory session, AssaultMemory comparison)
        {
            session.Record(lesson.Plan, lesson.Stars, lesson.Damage);
            if (!ReferenceEquals(session, comparison)) comparison.Record(lesson.Plan, lesson.Stars, lesson.Damage);
            if (!keepLessons.On) return;
            try { lesson.Save(AssaultLesson.Location); }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                keepLessons.Put(false);
                Note("Could not save this opening. Learning continues in memory.");
            }
        }

        async void Train()
        {
            if (series != null || !train.IsEnabled || !trainingCapable || !guestCapable ||
                !experimental.On || !keepPlaying.On || engine.SelectedIndex != 0 ||
                windows.SelectedItem is not VisionWindowSource selected || length.SelectedItem is not int count ||
                !random.IsEnabled || studio.active != GameXPage || profile == null) return;
            if (!ControlWindow.Current(selected))
            {
                state.Text = "Select the current simulator window. No training started.";
                return;
            }
            var course = new AssaultSeries(count, profile);
            if (!ArmBackgroundStop(2))
            {
                state.Text = "Ctrl+F10 is in use. No training started.";
                return;
            }
            series = course;
            try
            {
                while (course.Ready && studio.active == GameXPage && profile == course.Profile &&
                    studio.control == null && studio.fieldWatch == null && !owner.Armed && activeRun == null &&
                    !scanning && keepPlaying.On && experimental.On && engine.SelectedIndex == 0 &&
                    ReferenceEquals(selected, windows.SelectedItem) && ControlWindow.Current(selected))
                {
                    var attempt = owner.Begin(GameXAction.Random, 0, true, profile, ControlWindow.InputMark());
                    course.Begin(attempt.Id);
                    await RunAttempt(attempt, course);
                }
            }
            catch (Exception ex) when (BrowserCheckError(ex))
            {
                course.Stop();
                state.Text = "Training stopped. Check the selected window and local controller.";
            }
            finally
            {
                ReleaseBackgroundStop();
                series = null;
                Buttons();
                string status = course.Completed == course.Limit ? "Series finished." : "Series stopped.";
                state.Text = $"{status} {course.Summary} · {state.Text}";
                Note(status + " " + course.Summary);
            }
        }
    }
}
