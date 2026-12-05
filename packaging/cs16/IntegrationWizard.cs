using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading;
using System.Windows.Forms;

internal sealed class IntegrationWizard : Form
{
    private readonly Panel content = new Panel { Dock = DockStyle.Fill };
    private readonly Button next = new Button { Width = 128, Text = "Next" };
    private readonly Button back = new Button { Width = 96, Text = "Back" };
    private readonly Button close = new Button { Width = 96, Text = "Cancel" };
    private readonly TextBox studio = new TextBox(), client = new TextBox(), server = new TextBox(), destination = new TextBox();
    private readonly ComboBox action = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList };
    private readonly ComboBox serverMode = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList };
    private readonly Label heading = new Label { Font = new Font("Segoe UI", 17, FontStyle.Bold), ForeColor = InstallerStyle.Green, AutoSize = true };
    private string result = "";
    private int step;
    private bool busy;
    private CancellationTokenSource cancellation;

    internal IntegrationWizard()
    {
        InstallerStyle.Configure(this, IntegrationSetup.Title);
        ClientSize = new Size(630, 480);
        var banner = new Panel { Dock = DockStyle.Top, Height = 62, BackColor = Color.FromArgb(235, 246, 239) };
        heading.Location = new Point(27, 16);
        banner.Controls.Add(heading);
        var bar = new FlowLayoutPanel { Dock = DockStyle.Bottom, FlowDirection = FlowDirection.RightToLeft, Height = 58, Padding = new Padding(18, 8, 18, 8) };
        bar.Controls.AddRange(new Control[] { close, next, back });
        Controls.Add(content);
        Controls.Add(bar);
        Controls.Add(banner);
        var local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        destination.Text = Path.Combine(local, @"ReflexCore\CS16 Practice");
        studio.Text = IntegrationSetup.DetectStudio();
        client.Text = IntegrationSetup.DetectClient();
        action.Items.AddRange(new object[] { "Install or repair", "Check existing installation", "Restore previous version", "Uninstall integration" });
        action.SelectedIndex = 0;
        serverMode.Items.AddRange(new object[] { "Recommended · Download the official server", "Advanced · Use an existing HLDS folder" });
        serverMode.SelectedIndex = 0;
        action.SelectionChangeCommitted += delegate { Render(); };
        serverMode.SelectionChangeCommitted += delegate { Render(); };
        next.Click += Advance;
        back.Click += delegate { step--; Render(); };
        close.Click += delegate {
            if (busy)
            {
                if (cancellation != null)
                {
                    close.Enabled = false;
                    heading.Text = "Cancelling setup…";
                    cancellation.Cancel();
                }
                return;
            }
            DialogResult = step == 3 ? DialogResult.OK : DialogResult.Cancel;
            Close();
        };
        FormClosing += delegate(object sender, FormClosingEventArgs args) { if (busy) args.Cancel = true; };
        AcceptButton = next;
        CancelButton = close;
        Render();
    }

    private Label LabelAt(string text, int top, int height = 28)
    {
        var label = new Label { Text = text, Left = 28, Top = top, Width = 568, Height = height };
        content.Controls.Add(label);
        return label;
    }

    private void Browse(TextBox box, string label, int top, bool exe)
    {
        LabelAt(label, top);
        box.SetBounds(28, top + 23, 464, 27);
        content.Controls.Add(box);
        var browse = new Button { Text = "Browse…", Left = 504, Top = top + 22, Width = 92, Height = 27 };
        browse.Click += delegate {
            if (exe)
            {
                using (var picker = new OpenFileDialog { Filter = "GoldSrc client (hl.exe)|hl.exe", CheckFileExists = true })
                    if (picker.ShowDialog(this) == DialogResult.OK) box.Text = picker.FileName;
            }
            else
            {
                using (var picker = new FolderBrowserDialog { SelectedPath = box.Text })
                    if (picker.ShowDialog(this) == DialogResult.OK) box.Text = picker.SelectedPath;
            }
        };
        content.Controls.Add(browse);
    }

    private void Render()
    {
        foreach (Control control in content.Controls.Cast<Control>().ToArray())
        {
            content.Controls.Remove(control);
            if (control != studio && control != client && control != server && control != destination && control != action && control != serverMode) control.Dispose();
        }
        next.Visible = step != 3;
        back.Enabled = step > 0 && step < 3;
        next.Enabled = true;
        close.Enabled = true;
        next.Text = step == 2 ? "Apply" : "Next";
        close.Text = step == 3 ? "Finish" : "Cancel";

        if (step == 0)
        {
            heading.Text = "Set up local CS 1.6 practice";
            LabelAt("Play an owned local Dust II match with a Reflex teammate and YaPB opponents. Studio controls the private server.", 25, 55);
            LabelAt("Install the matching ReflexCore for Windows package and Counter-Strike 1.6 first. Setup can download the official Valve server and prepare it in a separate folder.", 100, 79);
            LabelAt("Open Steam and sign in before starting the practice server in Studio. Setup preserves your game files, key bindings and addons.", 187, 62);
            var help = new LinkLabel { Left = 28, Top = 266, Width = 440, Text = "Open preparation and compatibility guide" };
            help.LinkClicked += delegate { Process.Start("https://github.com/triple6xseven/ReflexCore/blob/main/docs/CS16-QUICK-START.md"); };
            content.Controls.Add(help);
        }
        else if (step == 1)
        {
            heading.Text = "Choose installations";
            LabelAt("Operation", 3);
            action.SetBounds(28, 25, 288, 28);
            content.Controls.Add(action);
            Browse(studio, "ReflexCore Studio folder", 58, false);
            if (action.SelectedIndex == 0)
            {
                Browse(client, serverMode.SelectedIndex == 0 ? "Counter-Strike 1.6 · select hl.exe" :
                    "Counter-Strike 1.6 · select hl.exe (optional for server-only setup)", 111, true);
                LabelAt("Dedicated server", 164);
                serverMode.SetBounds(28, 186, 360, 28);
                content.Controls.Add(serverMode);
                if (serverMode.SelectedIndex == 1) Browse(server, "Existing HLDS folder with hlds.exe", 216, false);
                else LabelAt("Setup signs in anonymously to Valve to get the server. Keep an internet connection during setup.", 221, 45);
                Browse(destination, "Managed practice destination", 268, false);
            }
        }
        else if (step == 2)
        {
            heading.Text = "Review and verify";
            LabelAt(action.Text + "\r\nStudio · " + studio.Text, 14, 63);
            if (action.SelectedIndex == 0)
            {
                string source = serverMode.SelectedIndex == 0 ? "Official Valve download" : server.Text;
                LabelAt("Client · " + (client.TextLength == 0 ? "Choose later in Studio" : client.Text) + "\r\nServer source · " + source, 86, 65);
                LabelAt("Practice destination · " + destination.Text, 159, 49);
                LabelAt("Allow at least 1.5 GB of free space. Setup checks the engine, Dust II and installed modules. Previous versions kept for rollback use additional space.", 217, 83);
            }
            else LabelAt("Stop the ReflexCore local server before applying a change. Uninstall preserves modified and newly created files.", 104, 79);
        }
        else
        {
            heading.Text = "Setup completed";
            LabelAt(result, 24, 145);
            var open = new Button { Text = "Open ReflexCore Studio", Left = 28, Top = 181, Width = 220, Height = 35 };
            open.Click += delegate { Process.Start(Path.Combine(studio.Text.Trim(), "ReflexCore.exe")); };
            content.Controls.Add(open);
        }
    }

    private async void Advance(object sender, EventArgs args)
    {
        if (step == 1 && action.SelectedIndex == 0)
        {
            if (serverMode.SelectedIndex == 0 && String.IsNullOrWhiteSpace(client.Text))
            {
                MessageBox.Show(this, "Select hl.exe from your installed Counter-Strike 1.6 game.", IntegrationSetup.Title);
                client.Focus();
                return;
            }
            if (serverMode.SelectedIndex == 1 && String.IsNullOrWhiteSpace(server.Text))
            {
                MessageBox.Show(this, "Select the folder containing hlds.exe.", IntegrationSetup.Title);
                server.Focus();
                return;
            }
        }
        if (step < 2) { step++; Render(); return; }
        busy = true;
        back.Enabled = next.Enabled = close.Enabled = false;
        heading.Text = "Applying integration";
        Cursor = Cursors.WaitCursor;
        var progressLabel = LabelAt("Preparing setup…", 286, 45);
        var progress = new Progress<string>(message => { if (!progressLabel.IsDisposed) progressLabel.Text = message; });
        try
        {
            var operation = new[] { "Install", "Inspect", "Rollback", "Uninstall" }[action.SelectedIndex];
            if (operation == "Install") cancellation = new CancellationTokenSource();
            close.Enabled = cancellation != null;
            var completed = await IntegrationSetup.Apply(operation, studio.Text.Trim(), client.Text.Trim(),
                serverMode.SelectedIndex == 1 ? server.Text.Trim() : "", destination.Text.Trim(), progress,
                cancellation == null ? CancellationToken.None : cancellation.Token);
            if (completed.Item1 != 0) throw new IOException(completed.Item2);
            result = completed.Item2;
            step = 3;
        }
        catch (OperationCanceledException)
        {
            result = "Setup cancelled. Your active integration was preserved.";
        }
        catch (Exception error)
        {
            MessageBox.Show(this, error.Message, IntegrationSetup.Title, MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
        finally
        {
            busy = false;
            if (cancellation != null) { cancellation.Dispose(); cancellation = null; }
            Cursor = Cursors.Default;
            Render();
            if (step == 2 && result.Length != 0) LabelAt(result, 286, 45);
        }
    }
}
