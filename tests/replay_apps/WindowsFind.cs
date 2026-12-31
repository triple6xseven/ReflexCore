using System;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

// The dialog and its controls belong to Windows. Only Find Next sends the
// selected flags back to this notebook. It never consults Replay or UIA.
internal sealed class WindowsFind : Form
{
    [StructLayout(LayoutKind.Sequential)]
    struct Request
    {
        public uint Size;
        public IntPtr Owner, Instance;
        public uint Flags;
        public IntPtr Find, Replace;
        public ushort FindLength, ReplaceLength;
        public IntPtr Data, Hook, Template;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern uint RegisterWindowMessage(string name);
    [DllImport("comdlg32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindText(IntPtr request);
    const uint Down = 1, WholeWord = 2, MatchCase = 4, FindNext = 8, DialogTerm = 64;
    readonly uint notification = RegisterWindowMessage("commdlg_FindReplace");
    readonly Label output = new Label { Dock = DockStyle.Fill };
    readonly string path;
    IntPtr request, query;
    int searches;

    internal WindowsFind(string path)
    {
        this.path = path;
        Text = "Windows Find · Choose (dialog) FindForms in Replay";
        ClientSize = new Size(540, 142);
        Font = new Font("Segoe UI", 10);
        Padding = new Padding(12);
        Controls.Add(output);
        output.Text = "Use Find Next in the Windows dialog to count matches.";
    }

    protected override void OnShown(EventArgs e)
    {
        base.OnShown(e);
        new WindowBounds(Handle, 0.02, 0.018);
        // FindText is modeless. The structure and its writable buffer must
        // outlive the call and remain at fixed addresses until the dialog closes.
        if (notification == 0) throw new InvalidOperationException("No find notification.");
        query = Marshal.StringToHGlobalUni("fox".PadRight(79, '\0'));
        request = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(Request)));
        Marshal.StructureToPtr(new Request {
            Size = (uint)Marshal.SizeOf(typeof(Request)), Owner = Handle, Flags = Down,
            Find = query, FindLength = 80
        }, request, false);
        var dialog = FindText(request);
        if (dialog == IntPtr.Zero) throw new InvalidOperationException("Windows Find unavailable.");
        new WindowBounds(dialog, 0.04, 0.31);
        using (var initial = new StreamWriter(new FileStream(path, FileMode.CreateNew, FileAccess.Write)))
            initial.Write("{\"searches\":0}");
    }

    protected override void WndProc(ref Message message)
    {
        if (message.Msg != notification || request == IntPtr.Zero || message.LParam != request)
        {
            base.WndProc(ref message);
            return;
        }
        var state = (Request)Marshal.PtrToStructure(request, typeof(Request));
        if ((state.Flags & DialogTerm) != 0)
        {
            if (!Disposing && !IsDisposed && IsHandleCreated) BeginInvoke((Action)Close);
            return;
        }
        if ((state.Flags & FindNext) == 0) return;
        if (state.Find != query || Marshal.PtrToStringUni(query, 4) != "fox\0")
        {
            output.Text = "Use the sample query fox. No result recorded.";
            return;
        }
        bool whole = (state.Flags & WholeWord) != 0, match = (state.Flags & MatchCase) != 0;
        var compare = match ? StringComparison.Ordinal : StringComparison.OrdinalIgnoreCase;
        string[] words = { "fox", "Fox", "FOX", "FoX", "foxglove", "foxes", "FOXTROT", "owl" };
        int count = 0;
        foreach (var word in words)
            if (whole ? word.Equals("fox", compare) : word.IndexOf("fox", compare) >= 0) ++count;
        ++searches;
        output.Text = string.Join("    ", words) + "\r\n\r\n" + count + " of " + words.Length +
            " matches    ·    Match case " + (match ? "on" : "off") + "    ·    Whole word " + (whole ? "on" : "off") +
            "\r\nUse Find Next to update this count.";
        File.WriteAllText(path, string.Format(CultureInfo.InvariantCulture,
            "{{\"searches\":{0},\"caseOn\":{1},\"wordsOn\":{2},\"matches\":{3}}}",
            searches, match ? 1 : 0, whole ? 1 : 0, count));
    }

    protected override void Dispose(bool disposing)
    {
        base.Dispose(disposing);
        if (request != IntPtr.Zero) { Marshal.FreeHGlobal(request); request = IntPtr.Zero; }
        if (query != IntPtr.Zero) { Marshal.FreeHGlobal(query); query = IntPtr.Zero; }
    }
}
