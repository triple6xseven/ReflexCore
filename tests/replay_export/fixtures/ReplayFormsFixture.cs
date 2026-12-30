using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Windows.Forms;

internal sealed class FormsFixture : Form
{
    // Keep focus/hover from changing the learned pixels. The controls retain the
    // normal WinForms Button window class, click event and accessibility provider.
    sealed class ReportButton : Button
    {
        protected override void OnPaint(PaintEventArgs e)
        {
            e.Graphics.Clear(Enabled ? Color.WhiteSmoke : Color.Gainsboro);
            ControlPaint.DrawBorder(e.Graphics, ClientRectangle, Color.DimGray, ButtonBorderStyle.Solid);
            TextRenderer.DrawText(e.Graphics, Text, Font, ClientRectangle,
                Enabled ? Color.Black : Color.Gray, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
        }
    }

    readonly FixtureSession session;
    readonly ReportButton export = new ReportButton(), preview = new ReportButton();
    readonly Label state = new Label(), heading = new Label();
    readonly Timer timer = new Timer { Interval = 40 };
    readonly Stopwatch clock = Stopwatch.StartNew();
    readonly Queue<Publication> pending = new Queue<Publication>();
    long nextRepaint;

    sealed class Publication
    {
        internal long Due;
        internal Action Apply;
    }

    FormsFixture(FixtureSession session)
    {
        this.session = session;
        Name = "ReplayFormsFixture";
        Text = "Replay Export Forms";
        AutoScaleDimensions = new SizeF(96, 96);
        AutoScaleMode = AutoScaleMode.Dpi;
        ClientSize = new Size(410, 260);
        FormBorderStyle = FormBorderStyle.FixedSingle;
        StartPosition = FormStartPosition.Manual;
        Location = new Point(Screen.PrimaryScreen.WorkingArea.Left + 24, Screen.PrimaryScreen.WorkingArea.Top + 24);
        MaximizeBox = false;
        BackColor = Color.White;
        Font = new Font("Segoe UI", 10);
        heading.Text = "Quarterly report";
        heading.Font = new Font("Segoe UI", 15, FontStyle.Bold);
        heading.SetBounds(18, 12, 340, 36);
        state.Name = "ReportState";
        state.AccessibleRole = AccessibleRole.StaticText;
        state.Font = new Font("Segoe UI", 17);
        state.SetBounds(18, 68, 374, 54);
        state.TextAlign = ContentAlignment.MiddleLeft;
        export.Name = "ExportAction"; preview.Name = "PreviewAction";
        export.AccessibleRole = preview.AccessibleRole = AccessibleRole.PushButton;
        Controls.AddRange(new Control[] { heading, state, export, preview });
        export.Click += (s, e) => OnExport();
        preview.Click += (s, e) => {
            pending.Clear();
            session.Record("accepted", "Preview");
            Display("Preview 042");
            session.Record("settled", "Preview");
        };
        session.ResetView = Reset;
        session.SwapView = PlaceButtons;
        session.ReferenceView = () => { pending.Clear(); Display(FixtureSession.Success); };
        session.CloseView = Close;
        Shown += (s, e) => { Reset(); timer.Start(); session.SignalReady(Handle); };
        HandleDestroyed += (s, e) => session.Detach();
        timer.Tick += (s, e) => Tick();
        FormClosed += (s, e) => timer.Dispose();
    }

    protected override bool ShowWithoutActivation => true;

    void PlaceButtons()
    {
        string layout = session.Layout;
        var a = new Point(18, 169);
        var b = new Point(160, 169);
        if (layout == "moved") { a = new Point(255, 158); b = new Point(54, 158); }
        if (layout == "stacked") { a = new Point(241, 130); b = new Point(241, 193); }
        if (layout == "swapped" || layout == "decoy") { var tmp = a; a = b; b = tmp; }
        float scale = DeviceDpi / 96f;
        export.SetBounds((int)(a.X * scale), (int)(a.Y * scale), (int)(123 * scale), (int)(42 * scale));
        preview.SetBounds((int)(b.X * scale), (int)(b.Y * scale), export.Width, export.Height);
        export.Text = export.AccessibleName = "Export";
        preview.Text = preview.AccessibleName = layout == "duplicate" ? "Export" :
            layout == "decoy" ? "Export preview" : "Preview";
        export.Visible = layout != "absent";
        export.Enabled = layout != "disabled";
    }

    void Reset()
    {
        pending.Clear();
        PlaceButtons();
        Display(session.Layout == "stale" ? FixtureSession.Stale : FixtureSession.Ready);
    }

    void Display(string text)
    {
        state.Text = state.AccessibleName = text;
        state.Refresh();
        session.Record("screen", text);
    }

    void Tick()
    {
        session.Poll();
        if (IsDisposed) return;
        long now = clock.ElapsedMilliseconds;
        while (pending.Count > 0 && pending.Peek().Due <= now)
            pending.Dequeue().Apply();
        if (now >= nextRepaint) { Invalidate(true); nextRepaint = now + 120; }
    }

    void OnExport()
    {
        session.Record("accepted", "Export");
        pending.Clear();
        long start = clock.ElapsedMilliseconds;
        string mode = session.Effect;
        // The Forms app publishes the banner first; its file writer trails the banner.
        int screenMs = 72 + (session.Seed * 37 + 11) % 147;
        int fileMs = screenMs + 220 + (session.Seed * 71 + 9) % 375;
        void At(int ms, Action change) => pending.Enqueue(new Publication { Due = start + ms, Apply = change });
        bool rightScreen = mode != "file-only" && mode != "neither";
        bool rightFile = mode != "screen-only" && mode != "neither";
        At(screenMs, () => Display(rightScreen ? FixtureSession.Success : FixtureSession.Wrong));
        if (mode == "non-overlap")
        {
            At(1670, () => Display(FixtureSession.Wrong));
            fileMs = 2260 + session.Seed % 173;
        }
        if (mode != "missing") At(fileMs, () => session.Publish(rightFile, mode == "locked"));
        int end = fileMs;
        if (mode == "overwrite")
        {
            end = 2110 + session.Seed % 180;
            At(end, () => session.Publish(false, false));
        }
        if (mode == "early-banner")
        {
            end = 1710 + session.Seed % 179;
            At(end, () => Display(FixtureSession.Wrong));
        }
        At(end + 1, () => session.Record("settled", "Export"));
    }

    [STAThread]
    static int Main(string[] args)
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        return FixtureSession.Run("forms", args, s => { using (var f = new FormsFixture(s)) Application.Run(f); });
    }
}
