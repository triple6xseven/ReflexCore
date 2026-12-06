using System;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Microsoft.Win32;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    void BuildOwnerServers(StackPanel pane)
    {
        const string plugin = "reflexcore_owner_bots.amxx";
        var script = Path.Combine(projectRoot, "tools", "Set-CS16OwnerBots.ps1");
        var folder = "";
        var hasPlan = false;
        var hasReceipt = false;
        var busy = false;
        var heading = Heading("Choose an existing dedicated server", 15);
        var status = Detail("Use a server folder on this computer that you administer.");
        var plan = new TextBox
        {
            IsReadOnly = true, TextWrapping = TextWrapping.Wrap, Visibility = Visibility.Collapsed
        };
        AutomationProperties.SetName(plan, "Server compatibility plan");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        var serverPath = new TextBox { MinWidth = 250 };
        var packagePath = new TextBox { MinWidth = 250 };
        AutomationProperties.SetName(serverPath, "Server folder");
        AutomationProperties.SetName(packagePath, "Owner package folder");
        var authorize = new CheckBox { Content = "I administer this server and it is stopped." };
        AutomationProperties.SetName(authorize, "Authorize server changes");
        var actions = new WrapPanel();
        Space(pane, heading, 6);
        Space(pane, Detail("Server folder"), 4);
        Space(pane, serverPath, 6);
        Space(pane, Detail("Owner package folder"), 4);
        Space(pane, packagePath, 6);
        Space(pane, authorize, 6);
        Space(pane, actions, 8);
        Space(pane, status, 5);
        Space(pane, plan, 8);
        Button add = null, check = null, verify = null, install = null, repair = null, rollback = null;

        Button ActionButton(string caption, Action handler)
        {
            var button = LivingButton(caption, handler);
            button.Margin = new Thickness(0, 0, 8, 6);
            actions.Children.Add(button);
            return button;
        }

        string ChooseFolder(string label, string filename)
        {
            var picker = new OpenFileDialog
            {
                Title = label, Filter = filename + "|" + filename, CheckFileExists = true
            };
            return picker.ShowDialog(this) == true &&
                String.Equals(Path.GetFileName(picker.FileName), filename, StringComparison.OrdinalIgnoreCase)
                ? Path.GetDirectoryName(picker.FileName) ?? "" : "";
        }

        void Enable()
        {
            serverPath.IsEnabled = packagePath.IsEnabled = add.IsEnabled = check.IsEnabled = !busy;
            verify.IsEnabled = !busy && folder.Length != 0;
            authorize.IsEnabled = !busy && hasPlan;
            bool canChange = authorize.IsEnabled && authorize.IsChecked == true;
            install.IsEnabled = canChange && !hasReceipt;
            repair.IsEnabled = rollback.IsEnabled = canChange && hasReceipt;
        }

        async void Run(string action, string package = "")
        {
            if (busy) return;
            bool changing = action == "Install" || action == "Repair" || action == "Rollback";
            var arguments = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File " +
                Cs16LobbySession.Quote(script) + " -Action " + action + " -ServerFolder " + Cs16LobbySession.Quote(folder);
            if (changing) arguments += " -ConfirmServerOwner";
            if (package.Length != 0) arguments += " -Module " + Cs16LobbySession.Quote(Path.Combine(package, plugin)) +
                " -RoutesFolder " + Cs16LobbySession.Quote(package);
            busy = true;
            Enable();
            status.Text = changing ? "Applying the server transaction…" : "Checking the selected server…";
            // Let the transactional worker finish or recover. An elapsed UI wait is not permission to kill it.
            var operation = Task.Run(() => InvokeLocalPlayProcess(projectRoot, Cs16LobbySession.PowerShell, arguments,
                changing ? TimeSpan.FromMilliseconds(Int32.MaxValue) : TimeSpan.FromSeconds(24), default));
            if (changing && await Task.WhenAny(operation, Task.Delay(15000)) != operation && IsLoaded)
                status.Text = "The transaction is still running. Leave the selected server stopped until it finishes.";
            var result = await operation;
            if (!IsLoaded) return;
            busy = false;
            var fields = result.Object();
            var state = WidgetSettings.String(fields, "state");
            if (action == "Plan")
            {
                hasPlan = state == "ready-to-review";
                hasReceipt = false;
                var paths = new System.Collections.Generic.List<string>();
                if (fields.TryGetValue("targets", out var value) && value is System.Collections.IEnumerable entries)
                {
                    foreach (var entry in entries)
                    {
                        if (entry is System.Collections.Generic.Dictionary<string, object> target)
                        {
                            hasReceipt |= WidgetSettings.Bool(target, "owned");
                            paths.Add(WidgetSettings.String(target, "current") + "  " + WidgetSettings.String(target, "path"));
                        }
                    }
                }
                plan.Text = String.Join(Environment.NewLine, paths);
                plan.Visibility = paths.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
            }
            if (state == "files-verified" || state == "removed" || state == "incomplete") hasReceipt = true;
            status.Text = state switch
            {
                "ready-to-review" when hasReceipt => "Compatible Windows dedicated server. Its existing receipt supports Repair or Rollback.",
                "ready-to-review" => "Compatible Windows dedicated server. Review the files below. Keep the server stopped during installation.",
                "files-verified" => "Files verified. Start the server normally on Dust II and confirm ReflexCore Owner Bots with amxx plugins.",
                "removed" => "The files owned by this installation are absent. Shared routes and server settings remain in place.",
                "conflict" => "Conflicting server files require review before installation.",
                "unmanaged" => "No owner-bot installation receipt was found for this server.",
                "incomplete" => "The installation is incomplete. Keep the server stopped and use Repair.",
                _ => result.FailureDetail.Length == 0 ? "The worker returned no verified server state." :
                    result.FailureDetail + " Keep the server stopped and check the owner transaction receipt before retrying."
            };
            Enable();
        }

        void Mutate(string action)
        {
            if (!hasPlan || busy || authorize.IsChecked != true) return;
            var package = action == "Install" ? packagePath.Text.Trim().TrimEnd(Path.DirectorySeparatorChar) : "";
            if (action == "Install" && package.Length == 0)
                package = ChooseFolder("Choose the verified Reflex owner module", plugin);
            if (action == "Install" && package.Length == 0) return;
            if (package.Length != 0 && !IsLocalFolder(package, plugin))
            {
                status.Text = "The selected package does not contain " + plugin + ".";
                return;
            }
            authorize.IsChecked = false;
            Run(action, package);
        }

        bool IsLocalFolder(string candidate, string requiredFile)
        {
            if (candidate.Length < 4 || candidate.Length > 1024 || candidate[1] != ':' ||
                candidate[2] != Path.DirectorySeparatorChar || candidate.IndexOfAny(Path.GetInvalidPathChars()) >= 0)
                return false;
            return File.Exists(Path.Combine(candidate, requiredFile));
        }

        void Review()
        {
            var selected = serverPath.Text.Trim().TrimEnd(Path.DirectorySeparatorChar);
            if (!IsLocalFolder(selected, "hlds.exe"))
            {
                status.Text = "Choose a local folder that contains hlds.exe.";
                return;
            }
            folder = selected;
            heading.Text = folder;
            authorize.IsChecked = false;
            Run("Plan");
        }

        add = ActionButton("Add server…", () =>
        {
            var selected = ChooseFolder("Choose hlds.exe in the server folder you administer", "hlds.exe");
            if (selected.Length == 0) return;
            serverPath.Text = selected;
            Review();
        });
        check = ActionButton("Check compatibility", Review);
        serverPath.TextChanged += (_, _) =>
        {
            folder = "";
            hasPlan = false;
            hasReceipt = false;
            authorize.IsChecked = false;
            heading.Text = "Check the selected dedicated server";
            plan.Visibility = Visibility.Collapsed;
            Enable();
        };
        verify = ActionButton("Verify files", () => Run("Verify"));
        install = ActionButton("Install Reflex…", () => Mutate("Install"));
        repair = ActionButton("Repair…", () => Mutate("Repair"));
        rollback = ActionButton("Rollback…", () => Mutate("Rollback"));
        authorize.Checked += (_, _) => Enable();
        authorize.Unchecked += (_, _) => Enable();
        Enable();
    }
}