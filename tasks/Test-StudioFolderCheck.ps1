# Windows PowerShell 5.1 -STA. Use a protected-main build on an interactive desktop.
param([Parameter(Mandatory)][string]$RuntimeRoot, [string]$ViewEvidence)
$ErrorActionPreference = 'Stop'
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') { throw 'Start with -STA.' }
$root = (Resolve-Path -LiteralPath $RuntimeRoot).ProviderPath
$studio = Join-Path $root 'ui\bin\Release\net48\ReflexCore.Studio.dll'
$exe = Join-Path $root 'target\release\reflexcore.exe'
$hashes = @(Get-FileHash -LiteralPath $studio,$exe)
$base = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ReflexCore\testing'
foreach ($dir in @((Split-Path -Parent $base), $base)) {
    if ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected test root.' }
}
$scratch = Join-Path $base ('folder-check-' + [guid]::NewGuid().ToString('N'))
$folder = Join-Path $scratch 'Selected'
$settings = Join-Path $scratch 'companion3d'
$old = @{}
. "$PSScriptRoot\MediaViewHelpers.ps1"
function Wait-Result([string]$Match) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        [void]$window.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
        $item = Find-MediaControl $window 'Folder check result'
        if ($item -and $item.Text.Contains($Match)) { return $item }
        Start-Sleep -Milliseconds 20
    } while ($timer.ElapsedMilliseconds -lt 10000)
    if ($item) { throw "Unexpected check status $($item.Text)" }
    throw 'Result panel did not appear.'
}
function Assert-Ordinary([string]$Path) {
    if ((Get-Item -LiteralPath $Path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Test path was redirected. Preserve scratch.'
    }
}
function Inventory {
    @(Get-ChildItem -LiteralPath $folder -File -Force | Sort-Object Name | ForEach-Object {
        Assert-Ordinary $_.FullName
        $_.Name + ':' + $_.LastWriteTimeUtc.Ticks + ':' + (Get-FileHash -LiteralPath $_.FullName).Hash
    }) -join '|'
}
$cases = @(
    @{brief='Find largest files';tool='find_largest';want=@('Largest size','01.txt','02.txt');reject=@('03.txt','04.txt','05.txt')},
    @{brief='Покажи zero-byte файлы здесь.';tool='find_empty';want=@('03.txt');reject=@('01.txt','02.txt','04.txt','05.txt')},
    @{brief='Найди точные дубликаты.';tool='find_duplicate_content';want=@('04.txt','05.txt');reject=@('01.txt','02.txt','03.txt')}
)
$observed = @()
$files = [ordered]@{'01.txt'='largest-a';'02.txt'='largest-b';'03.txt'='';'04.txt'='equal';'05.txt'='equal'}
if (Test-Path -LiteralPath $scratch) { throw 'Expected a unique test root.' }
Write-Output "Owned Studio fixture $scratch"
[void][IO.Directory]::CreateDirectory($scratch)
try {
    foreach ($dir in $settings,$folder) { [void][IO.Directory]::CreateDirectory($dir) }
    foreach ($name in $files.Keys) { [IO.File]::WriteAllText((Join-Path $folder $name),$files[$name]) }
    $before = Inventory
    foreach ($key in 'LOCALAPPDATA','APPDATA','TEMP','TMP','REFLEXCORE_COMPANION_DIRECTORY','REFLEXCORE_FILE_INTELLIGENCE_DISABLED') {
        $old[$key] = [Environment]::GetEnvironmentVariable($key)
    }
    $env:LOCALAPPDATA = $env:APPDATA = $env:TEMP = $env:TMP = $scratch
    $env:REFLEXCORE_COMPANION_DIRECTORY = $settings
    $env:REFLEXCORE_FILE_INTELLIGENCE_DISABLED = '1'
    Add-Type -AssemblyName WindowsBase,PresentationCore,PresentationFramework,System.Xaml,System.Windows.Forms,WindowsFormsIntegration
    [void][Reflection.Assembly]::LoadFrom($studio)
    $app = [Windows.Application]::new()
    $app.ShutdownMode = 'OnExplicitShutdown'
    $priorContext = [Threading.SynchronizationContext]::Current
    [Threading.SynchronizationContext]::SetSynchronizationContext([Windows.Threading.DispatcherSynchronizationContext]::new())
    $tabs = [Windows.Forms.TabControl]::new()
    for ($i=0; $i -lt 8; $i++) { [void]$tabs.TabPages.Add([Windows.Forms.TabPage]::new()) }
    $actions = [ReflexCore.Studio.StudioActions]::new()
    $actions.Preview = [Action[string]]{param($text) $script:fallback=$text}
    $window = [ReflexCore.Studio.StudioWindow]::new($tabs, '', [Action[string]]{param($s)}, [Action]{},
        [Func[string]]{'Idle'}, $root, $actions, $false, $false)
    $window.ShowActivated = $window.ShowInTaskbar = $false
    $window.Show()
    Invoke-ViewButton (Wait-MediaControl $window 'Agent')
    $editor = Wait-MediaControl $window 'Ask Reflex'
    foreach ($case in $cases) {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        if ($case.tool -eq 'find_largest') {
            Invoke-ViewButton (Wait-MediaControl $window 'Try: Find largest files')
        } else {
            $editor.Text = $case.brief
            Invoke-ViewButton (Wait-MediaControl $window 'Preview task')
        }
        $entry = Wait-MediaControl $window 'Folder to inspect'
        $previewTime = $timer.ElapsedMilliseconds
        if ($entry.Text.Length -or $editor.Text -cne $case.brief -or (Find-MediaControl $window 'Check folder').IsEnabled) {
            throw 'Unexpected authorization or stale selection.'
        }
        $entry.Text = $folder
        $timer.Restart()
        Invoke-ViewButton (Wait-MediaControl $window 'Check folder')
        $result = Wait-Result 'Verified against the folder inventory for 5 files'
        $elapsed = $timer.ElapsedMilliseconds
        foreach ($expected in ($case.want + @('No model',('folder.'+$case.tool+' v1')))) {
            if (!$result.Text.Contains($expected)) { throw "Missing $expected" }
        }
        foreach ($other in $case.reject) { if ($result.Text.Contains($other)) { throw 'Unexpected result.' } }
        $observed += [ordered]@{skill=$case.tool;preview_ms=$previewTime;check_ms=$elapsed}
        if ($ViewEvidence -and $case.tool -eq 'find_largest') {
            $result.BringIntoView()
            $window.UpdateLayout()
            $bitmap = [Windows.Media.Imaging.RenderTargetBitmap]::new([int]$result.ActualWidth,[int]$result.ActualHeight,96,96,[Windows.Media.PixelFormats]::Pbgra32)
            $visual = [Windows.Media.DrawingVisual]::new()
            $drawing = $visual.RenderOpen()
            $bounds = [Windows.Rect]::new(0,0,$result.ActualWidth,$result.ActualHeight)
            $drawing.DrawRectangle($window.Background,$null,$bounds)
            $drawing.DrawRectangle([Windows.Media.VisualBrush]::new($result),$null,$bounds)
            $drawing.Close()
            $bitmap.Render($visual)
            $encoder = [Windows.Media.Imaging.PngBitmapEncoder]::new()
            $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
            $stream = [IO.File]::Open($ViewEvidence,'CreateNew','Write','None')
            try { $encoder.Save($stream) } finally { $stream.Dispose() }
        }
        $entry.Text = 'changed'
        if ($result.Text.Length) { throw 'Previous result survived a changed folder.' }
    }
    if ($script:fallback) { throw 'Direct check used a legacy command.' }
    $editor.Text = 'Show empty files'
    Invoke-ViewButton (Wait-MediaControl $window 'Preview task')
    $entry = Wait-MediaControl $window 'Folder to inspect'
    $entry.Text = $folder
    $button = Wait-MediaControl $window 'Check folder'
    $button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    $cancel = Find-MediaControl $window 'Cancel folder check'
    if (!$cancel) { throw 'Missing cancellation.' }
    Invoke-ViewButton $cancel
    [void](Wait-Result 'Folder check cancelled.')
    $editor.Text = 'Show empty files and delete them'
    Invoke-ViewButton (Wait-MediaControl $window 'Preview task')
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while (!$script:fallback -and $timer.ElapsedMilliseconds -lt 7000) {
        [void]$window.Dispatcher.Invoke([Windows.Threading.DispatcherPriority]::ApplicationIdle,[Action]{})
        Start-Sleep -Milliseconds 20
    }
    if ($script:fallback -cne $editor.Text -or (Find-MediaControl $window 'Folder to inspect')) {
        throw 'An unsupported request reused folder authority.'
    }
    if ((Inventory) -cne $before) { throw 'A source changed.' }
    foreach ($artifact in $hashes) {
        if ((Get-FileHash -LiteralPath $artifact.Path).Hash -cne $artifact.Hash) { throw 'Build changed.' }
    }
} finally {
    if ($window) { $window.Close() }
    if ($tabs) { $tabs.Dispose() }
    if ($app) { $app.Shutdown(); [Threading.SynchronizationContext]::SetSynchronizationContext($priorContext) }
    foreach ($key in $old.Keys) { [Environment]::SetEnvironmentVariable($key, $old[$key]) }
    foreach ($dir in $scratch,$settings,$folder) {
        if (Test-Path -LiteralPath $dir) { Assert-Ordinary $dir }
    }
    foreach ($name in $files.Keys) {
        $leaf = Join-Path $folder $name
        if (Test-Path -LiteralPath $leaf -PathType Leaf) { Assert-Ordinary $leaf; Remove-Item -LiteralPath $leaf }
    }
    foreach ($dir in $folder,$settings,$scratch) {
        if (Test-Path -LiteralPath $dir) { [IO.Directory]::Delete($dir,$false) }
    }
}
[ordered]@{status='passed';native=$hashes[1].Hash;studio=$hashes[0].Hash;task='agent_folder_check';path=$scratch
    observations=$observed; source_unchanged=$true; cancelled=$true; stale_cleared=$true; unsupported_refused=$true
    scope='Real WPF controls, pasted owned folder, isolated settings, no modal picker interaction'
    scratch_removed=!(Test-Path -LiteralPath $scratch)} |ConvertTo-Json -Depth 4
