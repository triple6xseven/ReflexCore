using System;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading;
using System.Windows.Forms;

internal sealed class IntegrationWizard : Form
{
    private readonly Panel content = new Panel { Dock = DockStyle.Fill };
    private readonly Button apply = new Button { Width = 128 };
    private readonly Button close = new Button { Width = 96 };
    private readonly CheckBox advanced = new CheckBox { Text = "Advanced options", AutoSize = true, Left = 28, Top = 116 };
    private readonly TextBox studio = new TextBox(), game = new TextBox(), server = new TextBox(), destination = new TextBox();
    private readonly ComboBox action = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList };
    private readonly ComboBox serverMode = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList };
    private readonly Label heading = new Label { Font = new Font("Segoe UI", 17, FontStyle.Bold), ForeColor = InstallerStyle.Green, AutoSize = true };
    private string result = "";
    private bool busy, completed;
    private CancellationTokenSource cancellation;
    private Label status;

    internal IntegrationWizard()
    {
        InstallerStyle.Configure(this, IntegrationSetup.Title);
        var banner = new Panel { Dock = DockStyle.Top, Height = 62, BackColor = Color.FromArgb(235, 246, 239) };
        heading.Location = new Point(27, 16);
        banner.Controls.Add(heading);
        var bar = new FlowLayoutPanel { Dock = DockStyle.Bottom, FlowDirection = FlowDirection.RightToLeft, Height = 56, Padding = new Padding(18, 8, 18, 8) };
        bar.Controls.AddRange(new Control[] { close, apply });
        Controls.Add(content);
        Controls.Add(bar);
        Controls.Add(banner);

        studio.Text = IntegrationSetup.DetectStudio();
        destination.Text = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"ReflexCore\CS16 Practice");
        action.Items.AddRange(new object[] { "Install or repair", "Check existing installation", "Restore previous version", "Uninstall add-on" });
        action.SelectedIndex = 0;
        serverMode.Items.AddRange(new object[] { "Download server files automatically", "Use an existing HLDS folder" });
        serverMode.SelectedIndex = 0;
        advanced.CheckedChanged += delegate { Render(); };
        action.SelectionChangeCommitted += delegate { Render(); };
        serverMode.SelectionChangeCommitted += delegate { Render(); };
        apply.Click += Advance;
        close.Click += delegate {
            if (busy)
            {
                if (cancellation != null)
                {
                    close.Enabled = false;
                    status.Text = "Cancelling setup…";
                    cancellation.Cancel();
                }
                return;
            }
            DialogResult = completed ? DialogResult.OK : DialogResult.Cancel;
            Close();
        };
        FormClosing += delegate(object sender, FormClosingEventArgs args) { if (busy) args.Cancel = true; };
        AcceptButton = apply;
        CancelButton = close;
        Render();
    }

    private Label LabelAt(string text, int top, int height = 28)
    {
        var label = new Label { Text = text, Left = 28, Top = top, Width = 568, Height = height, UseMnemonic = false };
        content.Controls.Add(label);
        return label;
    }

    private void Browse(TextBox box, string label, int top)
    {
        LabelAt(label, top);
        box.AccessibleName = label;
        box.SetBounds(28, top + 23, 464, 27);
        content.Controls.Add(box);
        var browse = new Button { Text = "Browse…", AccessibleName = "Browse for " + label, Left = 504, Top = top + 22, Width = 92, Height = 27 };
        browse.Click += delegate {
            using (var picker = new FolderBrowserDialog { Description = label, SelectedPath = box.Text })
                if (picker.ShowDialog(this) == DialogResult.OK) box.Text = picker.SelectedPath;
        };
        content.Controls.Add(browse);
    }

    private void Render()
    {
        foreach (Control control in content.Controls.Cast<Control>().ToArray())
        {
            content.Controls.Remove(control);
            if (control != studio && control != game && control != server && control != destination &&
                control != action && control != serverMode && control != advanced) control.Dispose();
        }

        bool more = advanced.Checked;
        int operation = more ? action.SelectedIndex : 0;
        bool install = operation == 0;
        apply.Visible = !completed;
        apply.Enabled = close.Enabled = true;
        apply.Text = install ? "Install add-on" : "Apply";
        close.Text = completed ? "Finish" : "Cancel";

        if (completed)
        {
            ClientSize = new Size(630, 290);
            heading.Text = "CS 1.6 Add-on setup complete";
            LabelAt(result, 24, 94);
            var open = new Button { Text = "Open ReflexCore Studio", Left = 28, Top = 124, Width = 220, Height = 35 };
            open.Click += delegate {
                try { IntegrationSetup.OpenStudio(studio.Text.Trim()); }
                catch (Exception error) { MessageBox.Show(this, error.Message, IntegrationSetup.Title); }
            };
            content.Controls.Add(open);
            return;
        }

        ClientSize = new Size(630, more ? 580 : 325);
        heading.Text = "Install the CS 1.6 Add-on";
        if (install)
        {
            Browse(game, "Counter-Strike 1.6 folder", 18);
            LabelAt("Choose the folder that contains hl.exe and the cstrike folder.", 76);
        }
        else LabelAt("Manage the add-on for the selected ReflexCore installation.", 24);
        content.Controls.Add(advanced);

        if (more)
        {
            LabelAt("Operation", 152);
            action.SetBounds(28, 174, 326, 28);
            content.Controls.Add(action);
            Browse(studio, "ReflexCore installation folder", 211);
            if (install)
            {
                serverMode.SetBounds(28, 268, 326, 28);
                content.Controls.Add(serverMode);
                if (serverMode.SelectedIndex == 1) Browse(server, "Existing HLDS folder", 299);
                Browse(destination, "Practice server destination", 351);
            }
        }

        status = LabelAt(result, more ? 407 : 148, 48);
    }

    private async void Advance(object sender, EventArgs args)
    {
        if (busy || completed) return;
        int operation = advanced.Checked ? action.SelectedIndex : 0;
        string folder = game.Text.Trim();
        string studioRoot = studio.Text.Trim();
        bool useExistingServer = advanced.Checked && serverMode.SelectedIndex == 1;
        string selectedServer = useExistingServer ? server.Text.Trim() : "";
        try
        {
            if (String.IsNullOrEmpty(studioRoot))
            {
                status.Text = "Install ReflexCore for Windows first, or select its folder under Advanced options.";
                return;
            }
            string executable = "";
            if (operation == 0)
            {
                if (!useExistingServer || folder.Length != 0)
                {
                    executable = Path.Combine(folder, "hl.exe");
                    if (folder.Length == 0 || !File.Exists(executable) || !Directory.Exists(Path.Combine(folder, "cstrike")))
                    {
                        status.Text = "Choose your Counter-Strike 1.6 folder. It must contain hl.exe and cstrike.";
                        game.Focus();
                        return;
                    }
                }
                if (useExistingServer && selectedServer.Length == 0)
                {
                    status.Text = "Choose the existing HLDS folder.";
                    return;
                }
            }

            busy = true;
            foreach (Control field in content.Controls) field.Enabled = false;
            status.Enabled = true;
            apply.Enabled = false;
            if (operation == 0) cancellation = new CancellationTokenSource();
            close.Enabled = cancellation != null;
            status.Text = "Preparing setup…";
            var progress = new Progress<string>(message => { if (busy && !status.IsDisposed) status.Text = message; });
            var completedOperation = await IntegrationSetup.Apply(new[] { "Install", "Inspect", "Rollback", "Uninstall" }[operation],
                studioRoot, executable, selectedServer, destination.Text.Trim(), progress,
                cancellation == null ? CancellationToken.None : cancellation.Token);
            if (completedOperation.Item1 != 0) throw new IOException(completedOperation.Item2);
            result = operation == 0
                ? "Open Studio, choose CS 1.6 & Control, then select Start local teammate."
                : completedOperation.Item2;
            completed = true;
        }
        catch (OperationCanceledException)
        {
            result = "Setup cancelled. Your active integration was preserved.";
        }
        catch (Exception error)
        {
            result = "";
            MessageBox.Show(this, error.Message, IntegrationSetup.Title, MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
        finally
        {
            if (busy)
            {
                busy = false;
                if (cancellation != null) { cancellation.Dispose(); cancellation = null; }
                foreach (Control field in content.Controls) field.Enabled = true;
                Render();
            }
        }
    }
}
