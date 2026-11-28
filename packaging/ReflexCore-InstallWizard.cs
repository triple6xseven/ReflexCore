using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

internal static class InstallerStyle
{
    internal static readonly Color Ink = Color.FromArgb(22, 34, 27);
    internal static readonly Color Green = Color.FromArgb(45, 106, 73);

    internal static void Configure(Form form, string title)
    {
        form.Text = title;
        form.Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        form.Font = new Font("Segoe UI", 10);
        form.BackColor = Color.White;
        form.ForeColor = Ink;
        form.StartPosition = FormStartPosition.CenterScreen;
        form.FormBorderStyle = FormBorderStyle.FixedDialog;
        form.MinimizeBox = false;
        form.MaximizeBox = false;
        form.AutoScaleMode = AutoScaleMode.Font;
    }

    internal static Label Heading(string text, int left, int top)
    {
        return new Label { Text = text, Left = left, Top = top, AutoSize = true, Font = new Font("Segoe UI", 16, FontStyle.Bold) };
    }

    internal static Label Copy(string text, int top, int height)
    {
        return new Label { Text = text, Left = 28, Top = top, Width = 526, Height = height };
    }
}

#if !UNINSTALLER
internal sealed class SetupWizard : Form
{
    private readonly Panel content = new Panel { Left = 0, Top = 84, Width = 588, Height = 309 };
    private readonly Button back = new Button { FlatStyle = FlatStyle.System, Text = "Back", Left = 294, Top = 406, Width = 80, Height = 31 };
    private readonly Button next = new Button { FlatStyle = FlatStyle.System, Text = "Next", Left = 382, Top = 406, Width = 80, Height = 31 };
    private readonly Button cancel = new Button { FlatStyle = FlatStyle.System, Text = "Cancel", Left = 470, Top = 406, Width = 90, Height = 31 };
    private readonly TextBox destination = new TextBox { Left = 28, Top = 88, Width = 416, AccessibleName = "Installation directory" };
    private readonly CheckBox desktop = Option("Create a desktop shortcut", 130, true);
    private readonly CheckBox startMenu = Option("Create a Start menu shortcut", 162, true);
    private readonly CheckBox startup = Option("Start with Windows", 194, false);
    private readonly CheckBox launch = Option("Launch ReflexCore when Setup closes", 139, true);
    private readonly CancellationTokenSource cancellation = new CancellationTokenSource();
    private int page;
    private bool busy;
    private Label progressText;
    private ProgressBar progress;
    private int lastProgress;

    internal SetupWizard()
    {
        InstallerStyle.Configure(this, "ReflexCore Setup");
        ClientSize = new Size(588, 456);
        destination.Text = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Programs\ReflexCore");
        var banner = new Panel { Width = ClientSize.Width, Height = 84, BackColor = InstallerStyle.Ink };
        var icon = new PictureBox
        {
            Left = 28, Top = 24, Width = 36, Height = 36, Image = Icon.ToBitmap(),
            SizeMode = PictureBoxSizeMode.Zoom
        };
        banner.Controls.Add(icon);
        var brand = InstallerStyle.Heading("ReflexCore", 75, 14);
        brand.ForeColor = Color.White;
        banner.Controls.Add(brand);
        banner.Controls.Add(new Label { Text = "Windows preview  " + Setup.Version, ForeColor = Color.FromArgb(183, 226, 201), Left = 77, Top = 49, AutoSize = true });
        Controls.AddRange(new Control[] { banner, content, back, next, cancel });
        AcceptButton = next;
        CancelButton = cancel;
        back.Click += delegate { ShowPage(page - 1); };
        next.Click += async delegate { await Advance(); };
        cancel.Click += delegate { TryCancel(); };
        FormClosing += delegate(object sender, FormClosingEventArgs args)
        {
            if (busy)
            {
                args.Cancel = true;
                TryCancel();
            }
        };
        destination.Leave += delegate { ReadPreviousOptions(); };
        ReadPreviousOptions();
        ShowPage(0);
    }

    private string previousDirectory;

    private void ReadPreviousOptions()
    {
        try
        {
            string root = InstallPath.Check(destination.Text);
            if (String.Equals(previousDirectory, root, StringComparison.OrdinalIgnoreCase)) return;
            var existing = InstallRecord.Read(root);
            if (existing != null)
            {
                desktop.Checked = existing.Desktop;
                startMenu.Checked = existing.StartMenu;
                startup.Checked = existing.Startup;
            }
            else
            {
                desktop.Checked = true;
                startMenu.Checked = true;
                startup.Checked = false;
            }
            previousDirectory = root;
        }
        catch (IOException) { }
        catch (ArgumentException) { }
        catch (UnauthorizedAccessException) { }
        catch (InvalidOperationException) { }
    }

    private static CheckBox Option(string text, int top, bool selected)
    {
        return new CheckBox { FlatStyle = FlatStyle.System, Text = text, Left = 28, Top = top, Width = 500, Height = 24, Checked = selected };
    }

    private void ShowPage(int selected)
    {
        foreach (Control control in content.Controls.Cast<Control>().ToArray())
        {
            content.Controls.Remove(control);
            if (control != destination && control != desktop && control != startMenu && control != startup && control != launch)
                control.Dispose();
        }
        page = selected;
        back.Enabled = page == 1;
        next.Enabled = page != 2;
        cancel.Enabled = page != 3;
        next.Text = page == 1 ? "Install" : page == 3 ? "Finish" : "Next";
        if (page == 0)
        {
            content.Controls.Add(InstallerStyle.Heading("Welcome to ReflexCore Setup", 28, 20));
            content.Controls.Add(InstallerStyle.Copy("Install the local Windows automation preview and choose where Studio and its shortcuts should go.", 76, 53));
            content.Controls.Add(InstallerStyle.Copy("Close any running ReflexCore instance in the destination before upgrading.", 150, 50));
        }
        else if (page == 1)
        {
            content.Controls.Add(InstallerStyle.Heading("Installation options", 28, 18));
            content.Controls.Add(InstallerStyle.Copy("Install to this folder", 61, 24));
            var browse = new Button { FlatStyle = FlatStyle.System, Text = "Browse…", Left = 455, Top = 86, Width = 101, Height = 30 };
            browse.Click += delegate
            {
                using (var dialog = new FolderBrowserDialog { Description = "Choose the exact ReflexCore installation folder.", ShowNewFolderButton = true })
                {
                    if (Directory.Exists(destination.Text)) dialog.SelectedPath = destination.Text;
                    if (dialog.ShowDialog(this) == DialogResult.OK)
                    {
                        destination.Text = dialog.SelectedPath;
                        ReadPreviousOptions();
                    }
                }
            };
            content.Controls.AddRange(new Control[] { destination, browse, desktop, startMenu, startup });
            content.Controls.Add(InstallerStyle.Copy("Setup preserves the data folder when upgrading a managed ReflexCore installation.", 243, 48));
        }
        else if (page == 2)
        {
            content.Controls.Add(InstallerStyle.Heading("Installing ReflexCore", 28, 20));
            progressText = InstallerStyle.Copy("Preparing installation files…", 80, 43);
            progress = new ProgressBar { Left = 28, Top = 136, Width = 526, Height = 22 };
            content.Controls.AddRange(new Control[] { progressText, progress });
        }
        else
        {
            content.Controls.Add(InstallerStyle.Heading("ReflexCore is ready", 28, 20));
            content.Controls.Add(InstallerStyle.Copy("Use Studio to run a supported task and follow its result in the queue.", 78, 44));
            content.Controls.Add(launch);
        }
    }

    private async Task Advance()
    {
        if (page == 0) { ShowPage(1); return; }
        if (page == 3)
        {
            try
            {
                if (launch.Checked)
                    Process.Start(new ProcessStartInfo(Path.Combine(destination.Text, "ReflexCore.exe")) { WorkingDirectory = destination.Text });
            }
            catch (Exception error)
            {
                MessageBox.Show(this, "ReflexCore is installed. Launch failed: " + error.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
            DialogResult = DialogResult.OK;
            Close();
            return;
        }
        if (busy || page != 1) return;

        try
        {
            string root = InstallPath.Check(destination.Text);
            var existing = InstallRecord.Read(root);
            if (existing != null && MessageBox.Show(this,
                "Upgrade the existing ReflexCore installation? Its data folder will be preserved.", Text,
                MessageBoxButtons.OKCancel, MessageBoxIcon.Question) != DialogResult.OK) return;
            destination.Text = root;
            bool makeDesktop = desktop.Checked, makeStart = startMenu.Checked, runOnLogin = startup.Checked;
            busy = true;
            ShowPage(2);
            lastProgress = -1;
            bool restart = await Task.Run(() => InstallTransaction.Install(root, makeDesktop, makeStart, runOnLogin,
                cancellation.Token, Report, () => Invoke(new Action(() =>
                {
                    cancel.Enabled = false;
                    progressText.Text = "Publishing files and registering this installation…";
                }))));
            ShowPage(3);
            if (restart)
            {
                launch.Checked = false;
                launch.Enabled = false;
                content.Controls.Add(InstallerStyle.Copy("Restart Windows before opening ReflexCore.", 190, 40));
            }
        }
        catch (OperationCanceledException)
        {
            DialogResult = DialogResult.Cancel;
            busy = false;
            Close();
        }
        catch (Exception error)
        {
            ShowPage(1);
            MessageBox.Show(this, "Setup could not finish.\n\n" + error.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
        finally { busy = false; }
    }

    private void Report(int value)
    {
        if (value == lastProgress) return;
        lastProgress = value;
        BeginInvoke(new Action(() => { if (page == 2) progress.Value = value; }));
    }

    private void TryCancel()
    {
        if (busy)
        {
            if (!cancel.Enabled) return;
            cancellation.Cancel();
            cancel.Enabled = false;
            progressText.Text = "Cancelling and cleaning up staged files…";
            return;
        }
        DialogResult = DialogResult.Cancel;
        Close();
    }
}

#else
internal sealed class RemovalDialog : Form
{
    private readonly CheckBox keep = new CheckBox
    {
        Text = "Keep personal data, settings, and queue history", FlatStyle = FlatStyle.System,
        Left = 28, Top = 101, Width = 518, Checked = true
    };

    internal bool KeepData { get { return keep.Checked; } }

    internal RemovalDialog()
    {
        InstallerStyle.Configure(this, "Remove ReflexCore");
        ClientSize = new Size(588, 200);
        Controls.Add(InstallerStyle.Heading("Remove ReflexCore", 28, 17));
        Controls.Add(InstallerStyle.Copy("Close Studio and exit its tray icon before removing this installation.", 60, 36));
        Controls.Add(keep);
        var remove = new Button { FlatStyle = FlatStyle.System, Text = "Remove", Left = 370, Top = 147, Width = 88, Height = 30, DialogResult = DialogResult.OK };
        var cancel = new Button { FlatStyle = FlatStyle.System, Text = "Cancel", Left = 470, Top = 147, Width = 88, Height = 30, DialogResult = DialogResult.Cancel };
        Controls.AddRange(new Control[] { remove, cancel });
        AcceptButton = remove;
        CancelButton = cancel;
    }
}
#endif
