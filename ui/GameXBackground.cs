using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Interop;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class GameXView
    {
        readonly Sw background;
        readonly Sw keepPlaying = new(false) { Content = "Keep playing" };
        bool guestCapable;
        HwndSource stopSource;
        int activeTouch;
        const int StopId = 0x4758;

        static string InputHelp(int touch) => touch switch
        {
            2 => "Keep playing · Mouse and keyboard stay free. Ctrl+F10 stops the battle controller.",
            1 => "Background · Desktop input stops control. Enable Keep playing to work during battle. Ctrl+F10 stops.",
            _ => "Uses Windows input. Move the mouse or press Esc to take over."
        };

        void AddInputChoices(WrapPanel bar)
        {
            void AddChoice(Sw toggle, string id, string help)
            {
                toggle.Visibility = Visibility.Collapsed;
                toggle.Margin = new Thickness(4, 0, 0, 5);
                toggle.Padding = new Thickness(4);
                toggle.ToolTip = help;
                ToolTipService.SetShowOnDisabled(toggle, true);
                AutomationProperties.SetAutomationId(toggle, id);
                AutomationProperties.SetHelpText(toggle, help);
                bar.Children.Add(toggle);
            }
            AddChoice(background, "Battle background mode",
                "Uses the same Background mode as Agent. Village and goblin battles tap only the enrolled simulator. " +
                "Keep the emulator open and unminimized. Practice, Reload and Bridge still use the foreground. Stop with Ctrl+F10.");
            AddChoice(keepPlaying, "Continue during desktop input",
                "Works independently of Background mode. Applies to a single battle or an explicit training series. " +
                "You can type, click in other apps or minimize Studio. Leave the game open. Stop with Ctrl+F10, Esc or Stop.");
            keepPlaying.Changed += _ => { RefreshInputChoices(); RefreshTraining(); };
        }

        internal void RefreshInputChoices()
        {
            if (random == null || background == null) return;
            bool visible = random.Visibility == Visibility.Visible;
            background.Visibility = keepPlaying.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
            bool free = !HasControl && studio.control == null;
            background.IsEnabled = free && !scanning && studio.actions?.SetBackground != null;
            keepPlaying.IsEnabled = free && !scanning && guestCapable;
            if (!scanning && !guestCapable) keepPlaying.Put(false);
            if (!free || profile == null) return;
            inputHint.Text = visible && (background.On || keepPlaying.On) && !guestCapable
                ? "Update the signed controller for background battles, or turn off Background mode to use the mouse."
                : InputHelp(BattleInput(visible, false, background.On, keepPlaying.On));
        }

        // Never send foreground mouse input while ignoring the operator.
        // Keep playing selects isolated guest touch for this request only.
        internal static int BattleInput(bool village, bool bridge, bool shared, bool keep) =>
            !village || bridge ? 0 : keep ? 2 : shared ? 1 : 0;

        [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr hwnd, int id, uint modifiers, uint key);
        [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr hwnd, int id);

        bool ArmBackgroundStop(int touch)
        {
            var source = PresentationSource.FromVisual(studio) as HwndSource;
            if (source == null || stopSource != null || source.IsDisposed) return false;
            source.AddHook(StopMessage);
            if (!RegisterHotKey(source.Handle, StopId, 0x4002, 0x79)) // Ctrl+F10, no repeat
            {
                source.RemoveHook(StopMessage);
                return false;
            }
            stopSource = source;
            activeTouch = touch;
            return true;
        }

        IntPtr StopMessage(IntPtr hwnd, int message, IntPtr key, IntPtr data, ref bool handled)
        {
            if (message == 0x0312 && key == (IntPtr)StopId)
            {
                handled = true;
                Stop();
            }
            return IntPtr.Zero;
        }

        internal void OnMinimize()
        {
            if (activeTouch != 2 || stopSource == null || stopSource.IsDisposed) Stop();
        }

        void ReleaseBackgroundStop()
        {
            activeTouch = 0;
            var source = stopSource;
            stopSource = null;
            if (source == null || source.IsDisposed) return;
            UnregisterHotKey(source.Handle, StopId);
            source.RemoveHook(StopMessage);
        }
    }
}
