#requires -Version 5.1
param([string]$Compiler, [string]$OutputPath)
$ErrorActionPreference='Stop'
if(!$Compiler){
    $sdk=Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
    $compilerFile=Get-ChildItem "$sdk/*/x64/fxc.exe" | Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
    if(!$compilerFile){throw 'The Windows SDK fxc.exe compiler is required to regenerate Studio shaders.'}
    $Compiler=$compilerFile.FullName
}
$folder=Join-Path $PSScriptRoot '../ui/Shaders'
$source=Join-Path $folder 'Silk.hlsl'
if(!$OutputPath){$OutputPath=Join-Path $folder 'Silk.ps'}
& $Compiler /nologo /T ps_3_0 /E main /Fo $OutputPath $source
if($LASTEXITCODE){throw 'Could not compile the Studio caption shader.'}
