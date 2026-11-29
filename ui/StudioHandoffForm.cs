using System;
using System.IO;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using Microsoft.Win32;
using Forms = System.Windows.Forms;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    FrameworkElement BuildHandoffForm()
    {
        var form = StatusPanel("Verify a Handoff Folder","\uE8B7");
        form.Children.Add(Detail("Choose the folder, an existing JSON checklist and a new report destination.",12));
        string folder = "", checklist = "", report = "";
        var feedback = Detail("",12);
        var actionsRow = new WrapPanel();
        var submit = LivingButton("Add for approval", () =>
        {
            try
            {
                feedback.Text = actions.Handoff(folder,checklist,report);
                RefreshLiving();
            }
            catch (IOException) { feedback.Text="The selected files are unavailable."; }
            catch (UnauthorizedAccessException) { feedback.Text="ReflexCore could not access the selected files."; }
        },true);
        submit.IsEnabled=false;
        void Changed() => submit.IsEnabled=actions?.Handoff!=null && folder.Length>0 && checklist.Length>0 && report.Length>0;

        void AddPath(string title, string empty, Func<string> browse, Action<string> assign)
        {
            var path = new TextBox { IsReadOnly=true, Text=empty, MinHeight=34 };
            path.SetResourceReference(StyleProperty,"LivingInput");
            AutomationProperties.SetName(path,title);
            var button=LivingButton("Browse",() =>
            {
                string selected=browse();
                if (selected==null) return;
                assign(selected);
                path.Text=selected;
                feedback.Text="";
                Changed();
            });
            AutomationProperties.SetName(button,"Browse for " + title.ToLowerInvariant());
            button.Margin=new Thickness(8,0,0,0);
            var line=new DockPanel();
            var caption=Label(title,12);
            caption.Width=105;
            DockPanel.SetDock(button,Dock.Right);
            line.Children.Add(button);
            line.Children.Add(caption);
            line.Children.Add(path);
            Space(form,line,8);
        }

        AddPath("Local folder","Choose the handoff folder",() =>
        {
            using var picker=new Forms.FolderBrowserDialog { Description="Choose the local handoff folder", ShowNewFolderButton=false };
            return picker.ShowDialog(new StudioDialogOwner(new System.Windows.Interop.WindowInteropHelper(this).Handle))==Forms.DialogResult.OK
                ? picker.SelectedPath : null;
        }, value => folder=value);
        AddPath("Checklist","Choose an existing checklist",() =>
        {
            var picker=new OpenFileDialog { Filter="JSON checklist|*.json", CheckFileExists=true };
            return picker.ShowDialog(this)==true ? picker.FileName : null;
        }, value => checklist=value);
        AddPath("Report","Choose a new report file",() =>
        {
            var picker=new SaveFileDialog { Filter="JSON report|*.json", FileName="handoff-report.json", OverwritePrompt=false };
            return picker.ShowDialog(this)==true ? picker.FileName : null;
        }, value => report=value);
        var draft=LivingButton("Create a checklist…",() => RunWorkflow("handoff"));
        draft.Margin=new Thickness(0,0,8,0);
        actionsRow.Children.Add(draft);
        actionsRow.Children.Add(submit);
        Space(form,actionsRow,12);
        Space(form,feedback,7);
        return LivingCard(form);
    }

    sealed class StudioDialogOwner : Forms.IWin32Window
    {
        public IntPtr Handle { get; }
        internal StudioDialogOwner(IntPtr handle) => Handle=handle;
    }
}
