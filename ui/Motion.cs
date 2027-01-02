using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Interop;
using Forms = System.Windows.Forms;

namespace ReflexCore.Studio;

// Apply part of the movement on input. Only the last 60 units can trail the
// pointer, even during a burst. Reversing never continues the old motion.
sealed class WheelTravel
{
    const double Duration = .12;
    double target, start, elapsed = Duration;
    public bool Moving => elapsed < Duration;

    public void Cancel() => elapsed = Duration;

    public double Move(double offset, double distance, double limit, bool smooth)
    {
        bool continuing = Moving && (target - offset) * distance > 0;
        target = Bounds.Clamp((continuing ? target : offset) + distance, 0, limit);
        double delta = target - offset;
        double tail = smooth ? Math.Min(Math.Abs(delta) * .65, 60) : 0;
        elapsed = tail >= .5 ? 0 : Duration;
        start = Moving ? target - Math.Sign(delta) * tail : target;
        return start;
    }

    public double Advance(double seconds, double limit)
    {
        elapsed = Math.Min(Duration, elapsed + seconds);
        double remaining = 1 - elapsed / Duration;
        double position = target + (start - target) * remaining * remaining;
        if (position >= limit) { Cancel(); return limit; }
        return position;
    }
}
sealed class HostedWheel : IDisposable
{
    [StructLayout(LayoutKind.Sequential)]
    struct ScreenPoint { public int X,Y; }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(ScreenPoint point);
    readonly Forms.Control root;
    readonly Func<bool> enabled;
    Forms.ScrollableControl active;
    readonly WheelTravel travel = new();
    int appliedOffset;
    readonly Action<int> navigate;
    readonly Func<bool> switchLastPage;
    public HostedWheel(Forms.Control root,Func<bool> enabled,Action<int> navigate,Func<bool> switchLastPage)
    {
        this.root=root;this.enabled=enabled;this.navigate=navigate;this.switchLastPage=switchLastPage;
        ComponentDispatcher.ThreadFilterMessage+=Wheel;
    }
    void Wheel(ref MSG message,ref bool handled)
    {
        if(handled)return;
        // Handle the down message once, before a menu, text box or hosted
        // WinForms child consumes it. Only the active Studio can switch.
        if (message.message is 0x0207 or 0x0209 or 0x00a7 or 0x00a9) // middle down or double-click
        {
            handled = switchLastPage();
            return;
        }
        if(message.message==0x020b) // WM_XBUTTONDOWN on a hosted child HWND
        {
            for(var control=Forms.Control.FromChildHandle(message.hwnd);control!=null;control=control.Parent)
                if(control==root)
                {
                    long button=message.wParam.ToInt64()>>16;
                    if(button==1 || button==2){navigate(button==1?-1:1);handled=true;}
                    break;
                }
            return;
        }
        if(message.message!=0x020a || !enabled())return;
        long keys=message.wParam.ToInt64();
        if((keys&8)!=0)return;
        Forms.ScrollableControl recipient=null;
        long pointer=message.lParam.ToInt64();
        var hwnd=WindowFromPoint(new ScreenPoint{X=unchecked((short)pointer),Y=unchecked((short)(pointer>>16))});
        for(var control=Forms.Control.FromChildHandle(hwnd);control!=null;control=control.Parent)
        {
            if(control is Forms.ComboBox || control is Forms.UpDownBase || control is Forms.ListView ||
                control is Forms.ListBox || control is Forms.DataGridView || control is Forms.TextBoxBase { Multiline: true })return;
            if(recipient==null && control is Forms.ScrollableControl scroll && scroll.AutoScroll && scroll.VerticalScroll.Visible)
                recipient=scroll;
            if(control!=root)continue;
            if(recipient==null)return;
            int offset = -recipient.AutoScrollPosition.Y;
            if (active != recipient || offset != appliedOffset) travel.Cancel();
            active = recipient;
            appliedOffset = offset;
            int delta = unchecked((short)(keys >> 16));
            double distance = -delta / 120.0 * 96 * ((keys & 4) != 0 ? 2 : 1);
            handled = true;
            Apply(travel.Move(offset, distance, Limit(), true));
            if (travel.Moving) Ticker.Add(Step);
            return;
        }
    }

    int Limit() => Math.Max(0, active.VerticalScroll.Maximum - active.VerticalScroll.LargeChange + 1);

    void Apply(double position)
    {
        int next = (int)Math.Round(position);
        if (next == appliedOffset) return;
        active.AutoScrollPosition = new System.Drawing.Point(-active.AutoScrollPosition.X, next);
        appliedOffset = -active.AutoScrollPosition.Y;
    }

    bool Step(double dt)
    {
        if (active == null || active.IsDisposed || !active.Visible || !enabled() ||
            -active.AutoScrollPosition.Y != appliedOffset) travel.Cancel();
        if (travel.Moving) Apply(travel.Advance(dt, Limit()));
        return travel.Moving;
    }

    public void Dispose() { ComponentDispatcher.ThreadFilterMessage -= Wheel; active = null; }
}

// One handler per window, including pages created after startup. Do not retain
// viewers from previous searches, inspectors or Replay previews.
sealed class WindowWheel
{
    readonly ConditionalWeakTable<ScrollViewer, SmoothWheel> viewers = new();
    readonly Func<bool> enabled;

    public WindowWheel(Window owner, Func<bool> enabled)
    {
        this.enabled = enabled;
        owner.PreviewMouseWheel += Wheel;
    }

    internal SmoothWheel For(ScrollViewer view) => viewers.GetValue(view, v => new SmoothWheel(v, enabled));

    void Wheel(object sender, MouseWheelEventArgs e)
    {
        if (Keyboard.Modifiers.HasFlag(ModifierKeys.Control) || e.Delta == 0) return;
        for (var node = e.OriginalSource as DependencyObject; node != null && node != sender; node = Parent(node))
        {
            if (node is ComboBox or ListBox or Slider or System.Windows.Controls.Primitives.TextBoxBase ||
                node is Sld && Sld.Wheel == 1) return;
            if (node is not ScrollViewer view) continue;
            // Templated and item-based viewers use their control's own scroll units.
            if (view.TemplatedParent != null || view.CanContentScroll) return;
            if (view.ScrollableHeight <= 0 || view.VerticalScrollBarVisibility == ScrollBarVisibility.Disabled) continue;
            if (For(view).Move(e.Delta))
            {
                e.Handled = true;
                return;
            }
        }
    }

    static DependencyObject Parent(DependencyObject node) =>
        node is Visual or System.Windows.Media.Media3D.Visual3D ? VisualTreeHelper.GetParent(node) : LogicalTreeHelper.GetParent(node);
}

sealed class SmoothWheel
{
    readonly ScrollViewer viewer;
    readonly Func<bool> enabled;
    readonly WheelTravel travel = new();
    static int active;
    public static bool Busy => active != 0;
    bool running;
    double? pending;

    public SmoothWheel(ScrollViewer viewer, Func<bool> enabled)
    {
        this.viewer = viewer;
        this.enabled = enabled;
        viewer.ScrollChanged += (_, e) =>
        {
            if (e.OriginalSource != viewer || e.VerticalChange == 0) return;
            // Another owner (thumb, keyboard, navigation) takes precedence.
            if (!pending.HasValue || Math.Abs(viewer.VerticalOffset - pending.Value) > .5) Stop();
            pending = null;
        };
        viewer.Unloaded += (_, _) => { pending = null; Stop(); };
    }

    void Stop()
    {
        travel.Cancel();
        if (!running) return;
        running = false;
        active--;
    }

    public bool Move(int delta)
    {
        double distance = -delta / 120.0 * 96 * (Keyboard.Modifiers.HasFlag(ModifierKeys.Shift) ? 2 : 1);
        // WPF merges consecutive scroll requests. VerticalOffset still describes
        // the previous layout, so accumulate on the last request until it lands.
        double current = pending ?? viewer.VerticalOffset;
        if (distance > 0 ? current >= viewer.ScrollableHeight : current <= 0) return false;
        Apply(travel.Move(current, distance, viewer.ScrollableHeight, enabled()));
        if (!travel.Moving) { Stop(); return true; }
        if (running) return true;
        running = true;
        active++;
        Ticker.Add(Step);
        return true;
    }

    void Apply(double position)
    {
        if (position == (pending ?? viewer.VerticalOffset)) return;
        pending = position;
        viewer.ScrollToVerticalOffset(position);
    }

    bool Step(double dt)
    {
        if (!running) return false;
        if (!enabled() || !viewer.IsVisible) { Stop(); return false; }
        double next = travel.Advance(dt, viewer.ScrollableHeight);
        if (!travel.Moving || Math.Abs(next - (pending ?? viewer.VerticalOffset)) >= .5) Apply(next);
        if (!travel.Moving) Stop();
        return running;
    }
}
