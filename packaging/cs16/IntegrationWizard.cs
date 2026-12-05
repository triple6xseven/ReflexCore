using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

internal sealed class IntegrationWizard : Form
{
    private readonly Panel content = new Panel { Dock = DockStyle.Fill };
    private readonly Button next = new Button { Width = 128, Text = "Next" };
    private readonly Button back = new Button { Width = 96, Text = "Back" };
    private readonly Button close = new Button { Width = 96, Text = "Cancel" };
    private readonly TextBox studio = new TextBox(), client = new TextBox(), server = new TextBox(), destination = new TextBox();
    private readonly ComboBox action = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList };
    private readonly Label heading = new Label { Font = new Font("Segoe UI", 17, FontStyle.Bold), ForeColor = InstallerStyle.Green, AutoSize = true };
    private string result = "";
    private int step;
    private bool busy;

    internal IntegrationWizard()
    {
        InstallerStyle.Configure(this, IntegrationSetup.Title);
        ClientSize = new Size(630, 460);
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
        next.Click += Advance;
        back.Click += delegate { step--; Render(); };
        close.Click += delegate { DialogResult = step == 3 ? DialogResult.OK : DialogResult.Cancel; Close(); };
        FormClosing += delegate(object sender, FormClosingEventArgs args) { if (busy) args.Cancel = true; };
        AcceptButton = next;
        CancelButton = close;
        Render();
    }

    private void LabelAt(string text, int top, int height = 28)
    {
        content.Controls.Add(new Label { Text = text, Left = 28, Top = top, Width = 568, Height = height });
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
            if (control != studio && control != client && control != server && control != destination && control != action) control.Dispose();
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
            LabelAt("You need the matching ReflexCore package and Counter-Strike 1.6. Use Valve SteamCMD to prepare an official Counter-Strike dedicated server folder. The integration uses a separate copy.", 100, 79);
            LabelAt("Setup downloads pinned AMX Mod X, Metamod and YaPB files from their official releases. It keeps existing game files, binds and addons in place.", 187, 62);
            var help = new LinkLabel { Left = 28, Top = 266, Width = 440, Text = "Open preparation and compatibility guide" };
            help.LinkClicked += delegate { Process.Start("https://github.com/triple6xseven/ReflexCore/blob/main/docs/CS16-LOCAL-TEAM.md"); };
            content.Controls.Add(help);
        }
        else if (step == 1)
        {
            heading.Text = "Choose installations";
            LabelAt("Operation", 3);
            action.SetBounds(28, 25, 288, 28);
            content.Controls.Add(action);
            Browse(studio, "ReflexCore Studio folder", 59, false);
            Browse(client, "Counter-Strike 1.6 client · hl.exe (optional for server setup)", 120, true);
            Browse(server, "Valve dedicated server source · folder containing hlds.exe", 181, false);
            Browse(destination, "Managed practice destination", 242, false);
        }
        else if (step == 2)
        {
            heading.Text = "Review and verify";
            LabelAt(action.Text + "\r\nStudio · " + studio.Text, 14, 63);
            if (action.SelectedIndex == 0)
            {
                LabelAt("Client · " + (client.TextLength == 0 ? "Choose later in Studio" : client.Text) + "\r\nServer source · " + server.Text, 86, 65);
                LabelAt("Practice destination · " + destination.Text, 159, 49);
                LabelAt("Allow about 1.5 GB for a fresh practice copy plus a second copy for rollback. Setup checks the engine, GameDLL, Dust II and installed module files.", 217, 83);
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
        if (step < 2) { step++; Render(); return; }
        busy = true;
        back.Enabled = next.Enabled = close.Enabled = false;
        heading.Text = "Applying integration";
        Cursor = Cursors.WaitCursor;
        try
        {
            var operation = new[] { "Install", "Inspect", "Rollback", "Uninstall" }[action.SelectedIndex];
            var completed = await IntegrationSetup.Apply(operation, studio.Text.Trim(), client.Text.Trim(), server.Text.Trim(), destination.Text.Trim());
            if (completed.Item1 != 0) throw new IOException(completed.Item2);
            result = completed.Item2;
            step = 3;
        }
        catch (Exception error)
        {
            MessageBox.Show(this, error.Message, IntegrationSetup.Title, MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
        finally
        {
            busy = false;
            Cursor = Cursors.Default;
            Render();
        }
    }
}
