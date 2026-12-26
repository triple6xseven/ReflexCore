# Selected Studio-only isolation for the existing verified private GoldSrc server.
function Invoke-Cs16SandboxTool([string]$Tool, [string[]]$Arguments) {
    try { Invoke-Cs16SandboxCommand $Tool $Arguments }
    catch [TimeoutException] {
        if ($Arguments[0] -cne 'query' -and $Arguments[-1] -cne '/listpids') { throw }
        Invoke-Cs16SandboxCommand $Tool $Arguments
    }
}

function Invoke-Cs16SandboxCommand([string]$Tool, [string[]]$Arguments) {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $Tool
    $info.Arguments = ($Arguments | ForEach-Object {
        if ($_ -match '["\r\n]') { throw 'Invalid Sandboxie argument.' }
        if ($_ -eq '' -or $_ -match '\s') { '"' + $_ + '"' } else { $_ }
    }) -join ' '
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $command = [Diagnostics.Process]::Start($info)
    try {
        $stdout = $command.StandardOutput.ReadToEndAsync()
        $stderr = $command.StandardError.ReadToEndAsync()
        if (!$command.WaitForExit(3500) -or !$stdout.Wait(500) -or !$stderr.Wait(500)) {
            if (!$command.HasExited) { $command.Kill(); [void]$command.WaitForExit(1000) }
            $operation = if ($Arguments[-1] -ceq '/listpids') { 'listpids' }
                elseif ($Arguments[-1] -ceq 'delete_sandbox_silent') { 'retire storage' }
                else { $Arguments[0] }
            throw [TimeoutException]::new("Sandboxie timed out during $operation.")
        }
        if ($command.ExitCode -ne 0) { throw 'Sandboxie refused its configuration or process query.' }
        @($stdout.Result -split '\r?\n' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    } finally { $command.Dispose() }
}

function Get-Cs16SandboxPids($Isolation) {
    $lines = @(Invoke-Cs16SandboxTool $Isolation.launcher @("/box:$($Isolation.box)", '/listpids'))
    if (!$lines.Count -or $lines[0] -cnotmatch '^\d{1,5}$' -or [int]$lines[0] -ne $lines.Count - 1) {
        throw 'Sandboxie did not verify the private box process list.'
    }
    $ids = @($lines | Select-Object -Skip 1 | ForEach-Object {
        $number = 0
        if ($_ -cnotmatch '^[1-9]\d*$' -or ![int]::TryParse($_, [ref]$number)) {
            throw 'Sandboxie returned an invalid process identity.'
        }
        $number
    })
    if ($ids.Count -ne @($ids | Select-Object -Unique).Count) { throw 'Sandboxie repeated a process identity.' }
    $ids
}

function Find-Cs16SandboxServer($Isolation, [int[]]$Ids) {
    $matched = $null
    try {
        foreach ($id in $Ids) {
            $candidate = Get-Process -Id $id -ErrorAction SilentlyContinue
            if (!$candidate) { continue }
            try {
                # Start.exe can restart inside the box. Only HLDS can satisfy this check.
                if ($candidate.ProcessName -ine 'hlds') { continue }
                [void]$candidate.Handle
                $path = $candidate.Path
                if (!$path -or [IO.Path]::GetFullPath($path) -ine $Isolation.server -or
                    $candidate.StartTime.ToUniversalTime().ToFileTimeUtc() -lt $Isolation.created) {
                    throw 'The private box contains an HLDS process outside this launch.'
                }
                if ($matched) { throw 'The private box contains more than one matching HLDS process.' }
                $matched = $candidate
                $candidate = $null
            } finally { if ($candidate) { $candidate.Dispose() } }
        }
        $result = $matched
        $matched = $null
        $result
    } finally { if ($matched) { $matched.Dispose() } }
}

function Get-Cs16SandboxEndpointState([Diagnostics.Process]$Server, [int]$Port, [string]$Address='127.0.0.1') {
    try { $owners = @(Get-NetUDPEndpoint -LocalPort $Port -ErrorAction Stop) }
    catch {
        if ($_.FullyQualifiedErrorId -like 'CmdletizationQuery_NotFound_LocalPort,*') { return 'missing' }
        return 'unavailable'
    }
    foreach ($owner in $owners) {
        if ($owner.LocalAddress -cne $Address -or $owner.LocalAddress -in '0.0.0.0','::' -or $owner.OwningProcess -ne $Server.Id) {
            throw 'The isolated server does not exclusively own the selected UDP endpoint.'
        }
    }
    if ($owners.Count) { return 'verified' }
    'missing'
}

function Test-Cs16SandboxEndpoint([Diagnostics.Process]$Server, [int]$Port, [string]$Address='127.0.0.1') {
    (Get-Cs16SandboxEndpointState $Server $Port $Address) -ceq 'verified'
}

function Assert-Cs16SandboxProvider([Diagnostics.Process]$Server, [string]$Expected) {
    $providers = @(Get-LobbyModulePaths $Server | Where-Object { [IO.Path]::GetFileName($_) -ieq 'steamclient.dll' })
    if ($providers.Count -ne 1 -or [IO.Path]::GetFullPath($providers[0]) -ine $Expected) {
        throw 'The isolated server did not load exactly its verified Valve Steam provider.'
    }
}

function Set-Cs16SandboxValue($Isolation, [string]$Verb, [string]$Name, [string]$Value) {
    [void](Invoke-Cs16SandboxTool $Isolation.ini @($Verb, $Isolation.box, $Name, $Value))
    if ($Value -cnotin @(Invoke-Cs16SandboxTool $Isolation.ini @('query', $Isolation.box, $Name))) {
        throw "Sandboxie did not confirm the private $Name setting."
    }
}

function Start-Cs16SandboxServer([string]$Server, [string]$Arguments, [string]$Game, [string]$Client,
        [string]$Session, [string]$ExpectedProvider, [int]$Port, [string]$Lease, [switch]$OwnerMatch) {
    # A Windows PowerShell worker may inherit module search paths from PowerShell 7.
    Import-Module (Join-Path $PSHOME 'Modules/Microsoft.PowerShell.Security/Microsoft.PowerShell.Security.psd1') -ErrorAction Stop
    $base = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'Sandboxie-Plus'
    $launcher = Join-Path $base 'Start.exe'
    $ini = Join-Path $base 'SbieIni.exe'
    foreach ($tool in $launcher, $ini) {
        Assert-LobbyClientPath $tool
        if (![IO.File]::Exists($tool)) {
            throw 'Select Private on this PC, or install a signed Sandboxie Plus build for the isolated profile.'
        }
        $signature = Get-AuthenticodeSignature -LiteralPath $tool
        $program = (Get-Item -LiteralPath $tool).VersionInfo
        if ($signature.Status -ne 'Valid' -or
            $signature.SignerCertificate.GetNameInfo('SimpleName', $false) -cne 'NOVASYNC LABS PTE. LTD.' -or
            $program.ProductName -cne 'Sandboxie' -or $program.OriginalFilename -ine [IO.Path]::GetFileName($tool)) {
            throw 'The Sandboxie Plus launcher or configuration tool is not a trusted supported build.'
        }
    }
    $directory = Split-Path $Server -Parent
    $launchDirectory = $directory
    # Start.exe passes its current directory as a quoted /env: value (128 characters including delimiters).
    if ($launchDirectory.Length + 3 -gt 128) {
        $fs = New-Object -ComObject Scripting.FileSystemObject
        $launchDirectory = $fs.GetFolder($directory).ShortPath
        if (!$launchDirectory -or $launchDirectory.Length + 3 -gt 128) {
            throw 'Sandboxie cannot start from this long game server path. Use a shorter private server location.'
        }
    }
    $provider = Join-Path $directory 'steamclient.dll'
    Assert-Cs16IntegrationHash $provider $ExpectedProvider
    if ((Get-AuthenticodeSignature -LiteralPath $provider).Status -ne 'Valid') {
        throw 'Repair CS 1.6 Integration to restore its signed Valve Steam provider.'
    }
    $box = 'RcHlds' + (Split-Path $Session -Leaf)
    $box = $box.Substring(0, 24)
    $folder = Join-Path $Session 'sandbox-storage'
    Assert-LobbyClientPath $folder
    $isolation = @{
        box = $box; folder = $folder; launcher = $launcher; ini = $ini; server = $Server
        provider = $provider; port = $Port; lease = $Lease; broker = $null; enableAttempted = $false
    }
    if ($box -iin @(Invoke-Cs16SandboxTool $ini @('query', '*')) -or [IO.Directory]::Exists($folder)) {
        throw 'The private HLDS box name or storage is already in use.'
    }
    if (Test-InlineLobbyCancelled) { throw 'Lobby startup cancelled.' }
    Assert-LobbyClientPath $Lease
    $stream = [IO.File]::Open($Lease, 'CreateNew', 'Write', 'None')
    try {
        $script:lobbyIsolation = $isolation
        $bytes = [Text.Encoding]::ASCII.GetBytes($box)
        $stream.Write($bytes, 0, $bytes.Length)
    } finally { $stream.Dispose() }
    # Keep a partially configured box disabled. Its process broker is never needed
    # to cancel a setup that did not reach the enabled state.
    Set-Cs16SandboxValue $isolation 'set' 'Enabled' 'n'
    if (Test-InlineLobbyCancelled) { throw 'Lobby startup cancelled.' }
    Set-Cs16SandboxValue $isolation 'set' 'FileRootPath' $folder
    Set-Cs16SandboxValue $isolation 'set' 'AutoDelete' 'y'
    Set-Cs16SandboxValue $isolation 'set' 'AutoRecover' 'n'
    Set-Cs16SandboxValue $isolation 'set' 'WriteKeyPath' 'HKEY_CURRENT_USER\Software\Valve\Steam'
    $closedFiles = @((Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Steam\*'),
        (Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'Steam\*'))
    if ($Client) { $closedFiles += Join-Path (Split-Path $Client -Parent) '*' }
    foreach ($closed in $closedFiles | Select-Object -Unique) {
        Set-Cs16SandboxValue $isolation 'append' 'ClosedFilePath' $closed
    }
    # Allow host-visible engine and AMXX outputs, never the sealed modules or routes.
    $lobby = Join-Path $Game 'addons\reflex-lobby'
    $liveFiles = @((Join-Path $directory 'qconsole.log'))
    if (!$OwnerMatch) {
        foreach ($name in 'status.txt', 'order.txt', 'dev-spectator.txt', 'client-*.live', 'learning\approaches-v2.tsv') {
            $liveFiles += Join-Path $lobby $name
        }
    }
    foreach ($path in $liveFiles) {
        Set-Cs16SandboxValue $isolation 'append' 'OpenFilePath' "hlds.exe,$path"
    }
    if (Test-InlineLobbyCancelled) { throw 'Lobby startup cancelled.' }
    $isolation.enableAttempted = $true
    Set-Cs16SandboxValue $isolation 'set' 'Enabled' 'y'
    if (@(Get-Cs16SandboxPids $isolation).Count) { throw 'The new private HLDS box is not empty.' }
    if (Test-InlineLobbyCancelled) { throw 'Lobby startup cancelled.' }
    $isolation.created = [DateTime]::UtcNow.ToFileTimeUtc()
    $commandLine = "/box:$box /silent /hide_window /wait ""$Server"" $Arguments"
    $isolation.broker = Start-Process -FilePath $launcher -ArgumentList $commandLine -WorkingDirectory $launchDirectory -WindowStyle Hidden -PassThru
    [void]$isolation.broker.Handle
    Wait-Cs16SandboxServer $isolation
}

function Wait-Cs16SandboxServer($Isolation) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $deadline = 12
    $prompt = $false
    while ($clock.Elapsed.TotalSeconds -lt $deadline) {
        if (Test-InlineLobbyCancelled) { throw 'Lobby startup cancelled.' }
        $ids = @(Get-Cs16SandboxPids $Isolation)
        $owned = Find-Cs16SandboxServer $Isolation $ids
        if ($owned) { return $owned }
        if ($Isolation.broker.WaitForExit(180)) { throw 'Sandboxie exited before Studio verified the HLDS process.' }
        # A modal prompt is not a server. Keep checking cancellation, the
        # private box and the actual HLDS image while the operator responds.
        if (!$ids.Count -and (Request-Cs16BrokerDialog $Isolation)) {
            if (!$prompt) {
                Write-InlineLobbyState 'starting' 'Check the Sandboxie dialog to continue or stop this local server.' $null $null
                $prompt = $true
            }
            $deadline = [Math]::Min(120.0, $clock.Elapsed.TotalSeconds + 12.0)
        } elseif ($prompt) {
            Write-InlineLobbyState 'starting' 'Waiting for the isolated game server.' $null $null
            $prompt = $false
        }
    }
    if ($prompt) { throw 'The Sandboxie dialog was still waiting. Restart the server when ready to respond.' }
    throw 'Studio could not identify the HLDS process in its private box.'
}

function Request-Cs16BrokerDialog($Isolation, [switch]$Cancel) {
    $broker = $Isolation.broker
    if ($broker -isnot [Diagnostics.Process] -or $broker.HasExited -or
        $broker.Path -ine $Isolation.launcher) { return $false }
    Import-LobbyModuleReader
    [ReflexCore.Studio.LocalGameBrokerDialog]::Handle($broker, $Cancel.IsPresent)
}

function Close-Cs16SandboxServer($Isolation) {
    if (!$Isolation) { return }
    if ([IO.File]::ReadAllText($Isolation.lease) -cne $Isolation.box) {
        throw 'The isolation lease changed. Cleanup is unconfirmed.'
    }
    $boxPresent = $Isolation.box -iin @(Invoke-Cs16SandboxTool $Isolation.ini @('query', '*'))
    if (!$boxPresent -and ($Isolation.enableAttempted -or $Isolation.broker)) {
        throw 'The enabled private Sandboxie box disappeared before cleanup.'
    }
    if ($boxPresent) {
        $paths = @(Invoke-Cs16SandboxTool $Isolation.ini @('query', $Isolation.box, 'FileRootPath'))
        $disabledSetup = !$Isolation.enableAttempted -and !$Isolation.broker -and
            @(Invoke-Cs16SandboxTool $Isolation.ini @('query', $Isolation.box, 'Enabled')) -inotcontains 'y'
        if ($Isolation.folder -cnotin $paths -and
            (!$disabledSetup -or $paths.Count -or [IO.Directory]::Exists($Isolation.folder))) {
            throw 'The private HLDS box storage changed. Cleanup is unconfirmed.'
        }
        if ($Isolation.broker) {
            $deadline = [Diagnostics.Stopwatch]::StartNew()
            $closingDialog = $false
            do {
                $ids = @(Get-Cs16SandboxPids $Isolation)
                $owned = Find-Cs16SandboxServer $Isolation $ids
                if ($owned) {
                    try { Stop-LobbyServer $owned $Isolation.port } finally { $owned.Dispose() }
                } elseif (!$ids.Count -and !$closingDialog) {
                    $closingDialog = Request-Cs16BrokerDialog $Isolation -Cancel
                }
                if ($Isolation.broker.WaitForExit(200) -and !@(Get-Cs16SandboxPids $Isolation).Count) { break }
                if ($deadline.Elapsed.TotalSeconds -gt 8) { throw 'The isolated HLDS handoff has not ended. Cleanup is unconfirmed.' }
            } while ($true)
            # If the broker finished before HLDS was observed, require independent
            # confirmation that it left neither this box nor its UDP port active.
            try { $owners = @(Get-NetUDPEndpoint -LocalPort $Isolation.port -ErrorAction Stop) }
            catch {
                if ($_.FullyQualifiedErrorId -notlike 'CmdletizationQuery_NotFound_LocalPort,*') { throw }
                $owners = @()
            }
            if ($owners.Count) { throw 'The private UDP endpoint is still present. Cleanup is unconfirmed.' }
        } elseif (!$disabledSetup -and @(Get-Cs16SandboxPids $Isolation).Count) {
            throw 'The private box contains an unowned process. Cleanup is unconfirmed.'
        }
        if ([IO.Directory]::Exists($Isolation.folder)) {
            Assert-LobbyClientPath $Isolation.folder
            try { [void](Invoke-Cs16SandboxTool $Isolation.launcher @("/box:$($Isolation.box)", 'delete_sandbox_silent')) }
            catch [TimeoutException] { } # Check the directory below before releasing this box.
            $retirement = [Diagnostics.Stopwatch]::StartNew()
            while ([IO.Directory]::Exists($Isolation.folder) -and $retirement.Elapsed.TotalSeconds -lt 6) {
                Start-Sleep -Milliseconds 150
            }
            if ([IO.Directory]::Exists($Isolation.folder)) {
                throw 'Private Sandboxie storage retirement is unconfirmed.'
            }
        }
        try { [void](Invoke-Cs16SandboxTool $Isolation.ini @('set', $Isolation.box, '*', '')) }
        catch [TimeoutException] { } # The authoritative section list must confirm removal.
        if ($Isolation.box -iin @(Invoke-Cs16SandboxTool $Isolation.ini @('query', '*'))) {
            throw 'The private box settings were not cleared. Cleanup is unconfirmed.'
        }
    }
    if ([IO.File]::ReadAllText($Isolation.lease) -cne $Isolation.box) {
        throw 'The isolation lease changed. Cleanup is unconfirmed.'
    }
    [IO.File]::Delete($Isolation.lease)
}
