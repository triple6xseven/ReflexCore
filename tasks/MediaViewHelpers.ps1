# WPF visual tree checks shared by isolated Media Hunter acceptance runs.
function Find-MediaControl($Node, [string]$Name) {
    if ($Node -is [Windows.UIElement] -and $Node.IsVisible -and
        ([Windows.Automation.AutomationProperties]::GetName($Node) -ceq $Name -or
        ($Node -is [Windows.Controls.Expander] -and $Node.Header -ceq $Name))) { return $Node }
    for ($i=0; $i -lt [Windows.Media.VisualTreeHelper]::GetChildrenCount($Node); $i++) {
        $child = Find-MediaControl ([Windows.Media.VisualTreeHelper]::GetChild($Node, $i)) $Name
        if ($child) { return $child }
    }
}

function Wait-MediaControl($Parent, [string]$Name) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        [void]$Parent.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle, [Action]{})
        $item = Find-MediaControl $Parent $Name
        if ($item -and $item.IsEnabled -and $item.ActualWidth -gt 0) { return $item }
        Start-Sleep -Milliseconds 40
    } while ($clock.Elapsed.TotalSeconds -lt 14)
    throw "No ready control for $Name."
}

function Invoke-ViewButton($Control) {
    $Control.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    [void]$Control.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle, [Action]{})
}
