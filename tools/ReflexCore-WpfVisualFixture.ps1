# Owned WPF window for the read-only World State visual fixture.
#Requires -Version 5.1
$ErrorActionPreference = 'Stop'

if ([Threading.Thread]::CurrentThread.GetApartmentState() -ne [Threading.ApartmentState]::STA) {
    throw 'The WPF visual fixture requires an STA PowerShell process.'
}

$title = $env:REFLEXCORE_WPF_VISUAL_TITLE
if ([string]::IsNullOrWhiteSpace($title) -or $title.Length -gt 120 -or $title -match '\p{Cc}') {
    throw 'The WPF visual fixture requires its exact owned window title.'
}

Add-Type -AssemblyName WindowsBase, PresentationCore, PresentationFramework

$window = [Windows.Window]::new()
$window.Title = $title
$window.Width = 520
$window.Height = 240
$window.ResizeMode = [Windows.ResizeMode]::CanResize
$window.ShowActivated = $false
$window.ShowInTaskbar = $false
$window.WindowStartupLocation = [Windows.WindowStartupLocation]::CenterScreen
$window.UseLayoutRounding = $true

$content = [Windows.Controls.Grid]::new()
$window.Content = $content

$fields = [Windows.Controls.StackPanel]::new()
$fields.HorizontalAlignment = [Windows.HorizontalAlignment]::Left
$fields.VerticalAlignment = [Windows.VerticalAlignment]::Top
$fields.Margin = [Windows.Thickness]::new(20, 18, 20, 0)
[void]$content.Children.Add($fields)

$caption = [Windows.Controls.TextBlock]::new()
$caption.Text = 'Output'
[void]$fields.Children.Add($caption)

$output = [Windows.Controls.TextBox]::new()
[Windows.Automation.AutomationProperties]::SetName($output, 'ReflexCore Output')
$output.Text = 'ReflexCore discovery fixture v1'
$output.Width = 275
$output.IsReadOnly = $true
$output.IsTabStop = $false
[void]$fields.Children.Add($output)

# Keep the fixture marker at the center of the client area across resizing.
$marker = [Windows.Controls.Border]::new()
$marker.Width = 28
$marker.Height = 28
$marker.Background = [Windows.Media.Brushes]::SteelBlue
$marker.HorizontalAlignment = [Windows.HorizontalAlignment]::Center
$marker.VerticalAlignment = [Windows.VerticalAlignment]::Center
[void]$content.Children.Add($marker)

$mode = $env:REFLEXCORE_WPF_VISUAL_STATUS
if ($mode -ceq '1' -or $mode -ceq 'discrepancy') {
    Add-Type -AssemblyName System.Xaml
    $references = @(
        [Windows.DependencyObject].Assembly.Location
        [Windows.Media.Brushes].Assembly.Location
        [Windows.Window].Assembly.Location
        [System.ComponentModel.DependencyPropertyDescriptor].Assembly.Location
        [System.Xaml.XamlReader].Assembly.Location
    )
    Add-Type -ReferencedAssemblies $references -TypeDefinition @"
using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;

public static class ReflexCoreWpfStatus
{
    private const int Stimulus = 0x8154;
    private const int RenderWitness = 0x8155;
    private const string Waiting = "ReflexCore visual status waiting";
    private const string Ready = "ReflexCore discovery fixture v1";

    public static void Bind(Window window, TextBox output, Border marker, bool discrepancy)
    {
        var client = (Grid)window.Content;
        Border busy = null;
        Border repaintPulse = null;
        output.Text = discrepancy ? Ready : Waiting;
        if (discrepancy)
        {
            marker.Background = Brushes.ForestGreen;
            busy = new Border
            {
                Width = marker.Width,
                Height = marker.Height,
                Background = Brushes.SteelBlue,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Visibility = Visibility.Collapsed
            };
            repaintPulse = new Border
            {
                Width = 4,
                Height = 4,
                Background = Brushes.Purple,
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Bottom
            };
            client.Children.Add(busy);
            client.Children.Add(repaintPulse);
        }
        IntPtr handle = new WindowInteropHelper(window).EnsureHandle();
        HwndSource.FromHwnd(handle).AddHook(delegate (
            IntPtr hwnd, int message, IntPtr wParam, IntPtr lParam, ref bool handled)
        {
            if (lParam != IntPtr.Zero)
                return IntPtr.Zero;
            if (!discrepancy && message == Stimulus && wParam == IntPtr.Zero)
            {
                output.Text = Ready;
                marker.Background = Brushes.ForestGreen;
                handled = true;
                return new IntPtr(1);
            }
            long stimulus = wParam.ToInt64();
            if (discrepancy && message == Stimulus && stimulus >= 1 && stimulus <= 3)
            {
                // The native value stays Ready when the separate busy surface covers the marker.
                busy.Visibility = stimulus == 1 ? Visibility.Visible : Visibility.Collapsed;
                if (stimulus == 3)
                {
                    output.Text = Waiting;
                    marker.Background = Brushes.SteelBlue;
                }
                // Force a new frame for the unchanged-status control as well.
                repaintPulse.Background = Brushes.DarkOrange;
                handled = true;
                return new IntPtr(1);
            }
            if (discrepancy && message == RenderWitness && wParam == IntPtr.Zero)
            {
                handled = true;
                return new IntPtr(ReadClientRendering(client));
            }
            return IntPtr.Zero;
        });
    }

    private static int ReadClientRendering(Grid client)
    {
        client.UpdateLayout();
        int width = (int)Math.Ceiling(client.ActualWidth);
        int height = (int)Math.Ceiling(client.ActualHeight);
        if (width < 16 || height < 16 || width > 2048 || height > 2048)
            return 0;
        // Render the live WPF visual tree through a separate off-screen surface.
        // Return a class only. The bitmap never leaves the owned fixture.
        var bitmap = new RenderTargetBitmap(width, height, 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(client);
        const int edge = 7;
        var pixels = new byte[edge * edge * 4];
        bitmap.CopyPixels(new Int32Rect(width / 2 - 3, height / 2 - 3, edge, edge), pixels, edge * 4, 0);
        int waiting = 0;
        int ready = 0;
        for (int i = 0; i < pixels.Length; i += 4)
        {
            if (Matches(pixels, i, Colors.SteelBlue))
                waiting++;
            if (Matches(pixels, i, Colors.ForestGreen))
                ready++;
        }
        if (waiting >= 42)
            return 1;
        if (ready >= 42)
            return 2;
        return 0;
    }

    private static bool Matches(byte[] pixels, int offset, Color color)
    {
        return pixels[offset] == color.B && pixels[offset + 1] == color.G
            && pixels[offset + 2] == color.R && pixels[offset + 3] == 255;
    }
}
"@
    [ReflexCoreWpfStatus]::Bind($window, $output, $marker, ($mode -ceq 'discrepancy'))
}

$application = [Windows.Application]::new()
$application.ShutdownMode = [Windows.ShutdownMode]::OnMainWindowClose
[void]$application.Run($window)
