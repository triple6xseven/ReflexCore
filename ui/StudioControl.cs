using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Input;
using System.Windows.Threading;

namespace ReflexCore.Studio;

// Access lives only on the Studio dispatcher. Every ticket authorizes at most
// one operation. Losing the reply never turns a status read into another click.
internal sealed class StudioControl
{
    readonly string scope;
    readonly string[] buttons;
    readonly Action<string, Guid> execute;
    readonly Action cancel;
    readonly Stopwatch lifetime = Stopwatch.StartNew();
    Guid owner, next = Guid.NewGuid(), last;
    string button, state, detail;
    bool closed;

    internal StudioControl(string scope, string[] buttons, Action<string, Guid> execute, Action cancel)
    {
        this.scope = scope;
        this.buttons = buttons;
        this.execute = execute;
        this.cancel = cancel;
    }

    internal int Seconds => Math.Max(0, 900 - (int)lifetime.Elapsed.TotalSeconds);
    internal bool Game => scope == "game";
    internal bool Running => state is "running" or "stopping";
    internal string Status => owner == Guid.Empty ? "Waiting for Codex" : button == null ? "Codex connected" :
        (Game ? button.Replace('_', ' ') : "Button " + button.Substring(1)) + " · " +
        (state is "running" or "done" ? detail.Replace('_', ' ') : state);
    internal bool Owns(Guid ticket) => ticket == last && ticket != Guid.Empty && !closed;
    internal bool Executing(Guid ticket) => Owns(ticket) && state == "running" && Seconds > 0;
    internal void Update(Guid id, string step)
    {
        if (Executing(id)) detail = step;
    }

    internal void Finish(Guid id, string result, string observation)
    {
        if (!Owns(id) || !Running) return;
        state = state == "stopping" ? "stopped" : result;
        detail = state == "stopped" ? "check_target" : observation;
    }

    internal void Close()
    {
        if (closed) return;
        closed = true;
        if (Running) cancel();
    }

    static bool Id(string s, out Guid value) => Guid.TryParseExact(s, "N", out value) &&
        value != Guid.Empty && value.ToString("N") == s;

    string Receipt() => $"{state} {last:N} {button} {detail} " + (Running ? "-" : next.ToString("N"));

    internal string Receive(string line)
    {
        if (closed || Seconds == 0) return "expired";
        var p = line.Split(' ');
        if (p.Length != 4 || p[0] != "SW1" || !Id(p[1], out var client)) return "invalid";
        if (owner != Guid.Empty && client != owner) return "busy";
        if (p[2] == "read" && p[3] == "-")
        {
            // Only the first reader sees the approved captions. Another
            // client cannot race the first command with a discovered ticket.
            owner = client;
            return Running ? Receipt() : $"ready {scope} {next:N} " + string.Join(",", buttons);
        }
        if (!Id(p[3], out var ticket)) return "invalid";
        if (ticket == last)
        {
            if (p[2] == "stop" && state == "running")
            {
                state = "stopping";
                cancel();
            }
            return p[2] == "read" || p[2] == "stop" || p[2] == button ? Receipt() : "conflict";
        }
        if (owner == Guid.Empty || ticket != next || p[2] is "read" or "stop") return "stale";
        if (Running) return "busy";
        if (!buttons.Any(b => b.Split('=')[0] == p[2])) return "forbidden";
        last = ticket;
        next = Guid.NewGuid();
        button = p[2];
        state = "running";
        detail = "starting";
        execute(button, last);
        return Receipt();
    }
}

public sealed partial class StudioWindow
{
    StudioControl control;
    CancellationTokenSource controlPipe;
    readonly DispatcherTimer controlTimer = new() { Interval = TimeSpan.FromSeconds(1) };
    Func<bool> validControl;
    Action refreshControl;
    DateTime controlSince;

    bool McpOn() => !string.IsNullOrEmpty(projectRoot) &&
        File.Exists(Path.Combine(projectRoot, "data", "settings", "mcp.enabled"));

    bool ControlAvailable()
    {
        try
        {
            return control != null && control.Seconds > 0 && IsVisible && WindowState != WindowState.Minimized &&
                McpOn() && !ControlWindow.Escape && !VisionPreview.GlobalStop(projectRoot, controlSince) && validControl();
        }
        catch (Exception ex) when (BrowserCheckError(ex)) { return false; }
    }

    void CheckControl(object sender, EventArgs e)
    {
        if (!ControlAvailable()) EndControl();
        else refreshControl();
    }

    void ControlEscape(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Escape && control != null) { EndControl(); e.Handled = true; }
    }

    void EndControl()
    {
        if (control == null) return;
        var prior = control;
        control = null;
        controlTimer.Stop();
        controlTimer.Tick -= CheckControl;
        PreviewKeyDown -= ControlEscape;
        controlPipe.Cancel();
        controlPipe = null;
        validControl = null;
        prior.Close();
        refreshControl();
        refreshControl = null;
    }

    void BeginControl(StudioControl session, Func<bool> valid, Action refresh)
    {
        if (control != null || replay?.Active == true || !McpOn() || !valid()) throw new InvalidOperationException();
        string generation = ActivityGeneration();
        control = session;
        controlSince = DateTime.UtcNow;
        validControl = valid;
        refreshControl = refresh;
        var listener = controlPipe = new CancellationTokenSource();
        controlTimer.Tick += CheckControl;
        PreviewKeyDown += ControlEscape;
        controlTimer.Start();
        refresh();
        _ = ListenControl(listener, generation);
    }

    async Task ListenControl(CancellationTokenSource listener, string generation)
    {
        try
        {
            await ServeControl(generation, () => controlPipe == listener && ControlAvailable() &&
                ActivityGeneration() == generation, line => control.Receive(line), listener.Token);
        }
        catch (Exception ex) when (ex is OperationCanceledException or ObjectDisposedException || BrowserCheckError(ex)) { }
        finally
        {
            if (controlPipe == listener) EndControl();
            listener.Dispose();
        }
    }
}
