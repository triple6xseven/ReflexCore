#requires -Version 5.1
[CmdletBinding()]
param([switch]$AllowVisibleFixture)
$ErrorActionPreference='Stop'
if (!$AllowVisibleFixture) { throw 'Use -AllowVisibleFixture on an unlocked Windows desktop.' }
if ([Threading.Thread]::CurrentThread.GetApartmentState() -ne 'STA') { throw 'Use Windows PowerShell -STA.' }
$root=Split-Path $PSScriptRoot -Parent
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$source=Get-Content -Raw -Encoding UTF8 (Join-Path $root 'tools/ReflexVision-WindowSession.cs')
# One assembly lets the fixture bind its own windows without widening the public game picker.
$fixture=@"
namespace ReflexCore.Vision
{
    internal sealed class CapturePaintWindow : System.Windows.Forms.Form
    {
        internal CapturePaintWindow(string title, System.Drawing.Color color, int width, int height)
        {
            Text = title; BackColor = color; ClientSize = new System.Drawing.Size(width, height);
            StartPosition = System.Windows.Forms.FormStartPosition.Manual;
            var bounds = System.Windows.Forms.Screen.PrimaryScreen.WorkingArea;
            Location = new System.Drawing.Point(bounds.Left + 70, bounds.Top + 85);
            ShowInTaskbar = false;
        }
    }

    public static class WindowCaptureFixture
    {
        [System.Runtime.InteropServices.DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
        private static void Pump()
        {
            System.Windows.Forms.Application.DoEvents();
            System.Threading.Thread.Sleep(12);
        }

        private static VisionFrameInfo Expect(VisionFrameSession session, long sequence, byte r, byte g, byte b)
        {
            var deadline = Stopwatch.StartNew();
            while (deadline.ElapsedMilliseconds < 3500)
            {
                VisionFrameInfo found = null;
                session.WithLatest(sequence, (frame, pixels) =>
                {
                    sequence = frame.Sequence;
                    int pixel = frame.Height / 2 * frame.Stride + frame.Width / 2 * 4;
                    if (Math.Abs(pixels[pixel] - b) <= 3 && Math.Abs(pixels[pixel + 1] - g) <= 3 &&
                        Math.Abs(pixels[pixel + 2] - r) <= 3)
                        found = frame;
                });
                if (found != null) return found;
                Pump();
            }
            throw new InvalidOperationException("The selected paint did not reach capture. State: " + session.Status);
        }

        public static string Run(string root)
        {
            const int fps = 30;
            int id;
            using (var self = Process.GetCurrentProcess()) id = self.Id;
            using (var target = new CapturePaintWindow("Capture target", System.Drawing.Color.FromArgb(245, 40, 30), 360, 240))
            using (var cover = new CapturePaintWindow("Capture foreground cover", System.Drawing.Color.Magenta, 530, 380))
            {
                target.Show();
                Pump();
                var source = VisionFrameSession.Bind(id, target.Handle, "Local paint fixture");
                using (var session = new VisionFrameSession(root, source, fps, 320))
                {
                    var first = Expect(session, 0, 245, 40, 30);
                    cover.TopMost = true;
                    cover.Show();
                    cover.Activate();
                    Pump();
                    if (GetForegroundWindow() != cover.Handle)
                        throw new InvalidOperationException("The foreground cover could not acquire focus on this desktop.");
                    var ages = new List<double>();
                    var observed = Stopwatch.StartNew();
                    long sequence = first.Sequence;
                    for (int i = 0; i < 10; i++)
                    {
                        byte green = (byte)(100 + i * 8);
                        target.BackColor = System.Drawing.Color.FromArgb(36, green, 46);
                        target.Refresh();
                        var sample = Expect(session, sequence, 36, green, 46);
                        sequence = sample.Sequence;
                        ages.Add(sample.AgeMilliseconds);
                        if (sample.Generation != first.Generation || GetForegroundWindow() != cover.Handle)
                            throw new InvalidOperationException("Capture changed selection or foreground owner.");
                    }
                    double measured = ages.Count * 1000 / Math.Max(1, observed.Elapsed.TotalMilliseconds);
                    target.ClientSize = new System.Drawing.Size(440, 290);
                    target.Refresh();
                    var resized = Expect(session, sequence, 36, 172, 46);
                    if (resized.Generation <= first.Generation || resized.Height == first.Height)
                        throw new InvalidOperationException("Resize did not change stream geometry generation.");
                    target.WindowState = System.Windows.Forms.FormWindowState.Minimized;
                    var timeout = Stopwatch.StartNew();
                    while (session.State != VisionCaptureState.Minimized && timeout.ElapsedMilliseconds < 3500) Pump();
                    if (session.State != VisionCaptureState.Minimized ||
                        session.WithLatest(0, (f,p) => {}))
                        throw new InvalidOperationException("Minimized source did not stop delivering frames.");
                    target.WindowState = System.Windows.Forms.FormWindowState.Normal;
                    cover.Activate();
                    target.BackColor = System.Drawing.Color.FromArgb(220, 29, 60);
                    target.Refresh();
                    var restored = Expect(session, resized.Sequence, 220, 29, 60);
                    if (restored.Generation <= resized.Generation || restored.Captured100ns <= resized.Captured100ns)
                        throw new InvalidOperationException("Restoring a window reused an old frame.");
                    target.Close();
                    timeout.Restart();
                    while (session.State != VisionCaptureState.SourceLost && timeout.ElapsedMilliseconds < 3500) Pump();
                    if (session.State != VisionCaptureState.SourceLost)
                        throw new InvalidOperationException("Closed source was not detected.");
                    ages.Sort();
                    return String.Format(System.Globalization.CultureInfo.InvariantCulture,
                        @"{{""backend"":""Windows Graphics Capture"",""samples"":{0},""requested_fps"":{1},""controlled_updates_per_second"":{2:F2},""reader_age_p50_ms"":{3:F2},""reader_age_p95_ms"":{4:F2},""foreground_held"":true,""occluder_excluded"":true,""resize_generation"":true,""minimize_restore"":true,""source_lost"":true}}",
                        ages.Count, fps, measured, ages[4], ages[9]);
                }
            }
        }
    }
}
"@
Add-Type -TypeDefinition ($source + [Environment]::NewLine + $fixture) -ReferencedAssemblies System.dll,System.Core.dll,System.Drawing.dll,System.Windows.Forms.dll
[ReflexCore.Vision.WindowCaptureFixture]::Run($root)
