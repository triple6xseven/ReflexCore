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

if ($env:REFLEXCORE_WPF_VISUAL_STATUS -ceq '1') {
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

public static class ReflexCoreWpfStatus
{
    public static void Bind(Window window, TextBox output, Border marker)
    {
        output.Text = "ReflexCore visual status waiting";
        IntPtr handle = new WindowInteropHelper(window).EnsureHandle();
        HwndSource.FromHwnd(handle).AddHook(delegate (
            IntPtr hwnd, int message, IntPtr wParam, IntPtr lParam, ref bool handled)
        {
            if (message != 0x8154 || wParam != IntPtr.Zero || lParam != IntPtr.Zero)
                return IntPtr.Zero;
            output.Text = "ReflexCore discovery fixture v1";
            marker.Background = Brushes.ForestGreen;
            handled = true;
            return new IntPtr(1);
        });
    }
}
"@
    [ReflexCoreWpfStatus]::Bind($window, $output, $marker)
}

$application = [Windows.Application]::new()
$application.ShutdownMode = [Windows.ShutdownMode]::OnMainWindowClose
[void]$application.Run($window)
