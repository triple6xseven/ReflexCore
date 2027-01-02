# Windows PowerShell. A real WPF layout pass, no desktop input, focus or user files.
# Each frame below advances only the tested wheel by a known time interval.
[CmdletBinding()]
param([string]$Assembly = "$PSScriptRoot/../ui/bin/Release/net48/ReflexCore.Studio.dll")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName WindowsBase,PresentationCore,PresentationFramework
$studio = [Reflection.Assembly]::LoadFrom((Resolve-Path -LiteralPath $Assembly).Path)
$wheel = $studio.GetType('ReflexCore.Studio.SmoothWheel', $true)
$step = $wheel.GetMethod('Step', [Reflection.BindingFlags]'NonPublic,Instance')

function Send-Notch([int]$Delta) {
    $eventArgs = [Windows.Input.MouseWheelEventArgs]::new([Windows.Input.Mouse]::PrimaryDevice, 0, $Delta)
    $eventArgs.RoutedEvent = [Windows.Input.Mouse]::PreviewMouseWheelEvent
    $view.RaiseEvent($eventArgs)
    if (!$eventArgs.Handled) { throw 'Wheel not handled in the test window.' }
}
function Advance-Wheel([double]$Seconds = (1.0 / 60)) {
    $moving = $step.Invoke($handler, [object[]]@($Seconds))
    $view.UpdateLayout()
    $moving
}
function Complete-Wheel {
    for ($i = 1; $i -le 80; $i++) {
        if (!(Advance-Wheel)) { return $i }
    }
    throw 'Wheel did not settle.'
}
$view = [Windows.Controls.ScrollViewer]::new()
$stack = [Windows.Controls.StackPanel]::new()
$nested = [Windows.Controls.ScrollViewer]@{ Height = 100; Content = [Windows.Controls.Border]@{ Height = 400 } }
$null = $stack.Children.Add($nested)
$null = $stack.Children.Add([Windows.Controls.Border]@{ Height = 8000 })
$view.Content = $stack
$hostWindow = [Windows.Window]@{ Content = $view; Height = 360; Width = 480
    Opacity = 0; ShowInTaskbar = $false; ShowActivated = $false; WindowStyle = 'None' }
try {
    $hostWindow.Show()
    $view.UpdateLayout()
    $animate = $false
    $router = $studio.GetType('ReflexCore.Studio.WindowWheel', $true).GetConstructors()[0].Invoke(
        [object[]]@($hostWindow, [Func[bool]]{ $animate }))
    $forView = $router.GetType().GetMethod('For', [Reflection.BindingFlags]'NonPublic,Instance')
    1..8 | ForEach-Object { Send-Notch -120 }
    $view.UpdateLayout()
    $burst = $view.VerticalOffset
    $handler = $forView.Invoke($router, [object[]]@($view))
    $view.ScrollToVerticalOffset(300)
    $view.UpdateLayout()
    $animate = $true
    Send-Notch -120
    $view.UpdateLayout()
    $onInput = $view.VerticalOffset
    $null = Advance-Wheel
    $first = $view.VerticalOffset
    $frames = 1 + (Complete-Wheel)
    $end = $view.VerticalOffset
    Send-Notch -120
    $null = Advance-Wheel
    $turn = $view.VerticalOffset
    Send-Notch 120
    $null = Advance-Wheel
    $opposite = $view.VerticalOffset
    $null = Complete-Wheel
    $view.ScrollToVerticalOffset(300)
    $view.UpdateLayout()
    1..8 | ForEach-Object { Send-Notch -120 }
    $view.UpdateLayout()
    $fastFrames = Complete-Wheel
    $fast = $view.VerticalOffset
    Send-Notch -120
    $null = Advance-Wheel
    $view.ScrollToVerticalOffset(200)
    $view.UpdateLayout()
    $null = Complete-Wheel
    $external = $view.VerticalOffset
    Send-Notch -120
    if ((Advance-Wheel .2) -or $view.VerticalOffset -ne 296) { throw 'A long frame left a stale animation.' }
    $animate = $false
    1..4 | ForEach-Object { Send-Notch 30 }
    $view.UpdateLayout()
    if ($view.VerticalOffset -ne 200) { throw 'Partial wheel deltas were lost.' }
    foreach ($atEnd in $false,$true) {
        if ($atEnd) { $nested.ScrollToBottom(); $view.UpdateLayout() }
        $eventArgs = [Windows.Input.MouseWheelEventArgs]::new([Windows.Input.Mouse]::PrimaryDevice, 0, -120)
        $eventArgs.RoutedEvent = [Windows.Input.Mouse]::PreviewMouseWheelEvent
        $nested.RaiseEvent($eventArgs)
        $view.UpdateLayout()
        if (!$eventArgs.Handled -or $view.VerticalOffset -ne (200 + 96 * [int]$atEnd) -or
            (!$atEnd -and $nested.VerticalOffset -ne 96)) {
            throw 'Unexpected nested wheel ownership.'
        }
    }
    # A page can add controls after loading. They must retain their native
    # wheel semantics even when they are nested in a long Studio page.
    foreach ($control in @([Windows.Controls.TextBox]::new(), [Windows.Controls.Slider]::new(),
        [Windows.Controls.ListBox]::new(), [Windows.Controls.ComboBox]::new())) {
        $null = $stack.Children.Add($control)
        $view.UpdateLayout()
        $eventArgs = [Windows.Input.MouseWheelEventArgs]::new([Windows.Input.Mouse]::PrimaryDevice, 0, -120)
        $eventArgs.RoutedEvent = [Windows.Input.Mouse]::PreviewMouseWheelEvent
        $control.RaiseEvent($eventArgs)
        $view.UpdateLayout()
        if ($view.VerticalOffset -ne 296) { throw 'A child control moved its parent.' }
    }
    $animate = $true
    Send-Notch -120
    $view.UpdateLayout()
    $hostWindow.Content = $null
    $view.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.FrameworkElement]::UnloadedEvent))
    if ((Advance-Wheel) -or $wheel.GetProperty('Busy').GetValue($null)) {
        throw 'An unloaded page kept its wheel animation.'
    }
    "direct8=$burst smooth1=$onInput,$first,$end frames=$frames reverse=$turn,$opposite smooth8=$fast frames=$fastFrames external=$external"
    if ($burst -ne 768 -or $end -ne 396 -or $first -le 300 -or $frames -gt 12 -or
        $opposite -ge $turn -or $fast -ne 1068 -or $external -ne 200) { throw 'Unexpected wheel result.' }
} finally {
    $hostWindow.Close()
}
