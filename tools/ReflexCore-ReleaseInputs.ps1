#Requires -Version 5.1
# Exact external inputs previously distributed by ReflexCore. The reviewed
# versions, notices and limits of the attribution are in COMPANION-ASSET-LICENSE.md.
function Get-ReflexSetupVersion([string]$Version) {
    # Keep the application channel and Windows package revision separate.
    $props=Join-Path $PSScriptRoot '../ui/StudioVersion.props'
    $app=([xml](Get-Content -LiteralPath $props -Raw)).Project.PropertyGroup.Version
    if($app -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+-(alpha|beta)\.[0-9]+\z'){
        throw 'Missing or unsupported Studio application version.'
    }
    if(!$Version){return "$app-windows.1"}
    if($Version -cnotmatch ('\A'+[regex]::Escape($app)+'-windows\.[1-9][0-9]*\z')){
        throw "Setup version must match $app and end in a positive Windows package number."
    }
    return $Version
}

function Get-ReflexReleaseInputs {
    [ordered]@{
        'ReflexCore/runtime/Godot.exe' = @(180858888, 'AB1824F85BFD8E0E4128182C000C4003A3E042245B2967848D089B2A04B22424')
        'ReflexCore/data/companion3d/avatar.vrm' = @(7950372, 'C4D9F59CA5FEB038711132A2BB7940AB208C0425171171DDF5E14B977E25B291')
        'ReflexCore/data/companion3d/avatar-bare-legs.vrm' = @(7911836, '4C0D3A3F869B5B7C554A1CA133FE7BC34361246BB8BB7700E099517D038E82E4')
        'ReflexCore/data/companion3d/avatar-zxc.vrm' = @(9241468, 'D1666A6AB8D84B03001B7EBE818B32B9A980990C74C71B09C162C78EDB059646')
        'ReflexCore/data/companion3d/avatar-zxc-stockings.vrm' = @(9207016, 'CF7D793868495F8B9E68E401C971856E7D72785CF084D2CB302A05715E16A591')
        'Prerequisites/net48.exe' = @(121346568, '0A3A390C47E639D0F7FC65B21195FEE6B7F65B066F80F70C60FAB191D14B7E40')
        'ReflexCore/runtime/LICENSE-GODOT.txt' = @(1149, 'B0435E3B3E4E55238F05F4B306F30524A1B2E20147810D436EAA554FA6855C80')
        'ReflexCore/runtime/THIRD-PARTY.txt' = @(100108, 'CB1980C88089573BCACD7221D777C689BB8BBD778799F24C27FCA0FE5F774D6D')
    }
}

function Assert-ReflexReleaseInput([string]$Relative,[string]$Path) {
    $expected=(Get-ReflexReleaseInputs)[$Relative]
    if(!$expected -or ![IO.File]::Exists($Path)){throw "Missing or unknown release input $Relative"}
    $item=Get-Item -LiteralPath $Path -Force -ErrorAction Stop
    if(($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $item.Length -ne $expected[0]){
        throw "Unexpected size or link for $Relative"
    }
    $stream=[IO.File]::Open($item.FullName,'Open','Read','Read')
    try {
        if($stream.Length -ne $expected[0] -or (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -cne $expected[1]){
            throw "Release input checksum mismatch for $Relative"
        }
        if($Relative -ceq 'Prerequisites/net48.exe'){
            $signature=Get-AuthenticodeSignature -LiteralPath $item.FullName
            if($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notlike '*Microsoft Corporation*'){
                throw 'The .NET Framework redistributable needs a valid Microsoft signature.'
            }
        }
    } finally { $stream.Dispose() }
}
