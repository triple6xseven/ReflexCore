param([string]$Source)
$ErrorActionPreference='Stop'
Add-Type -Path $Source
[ordered]@{
 controls=[PipeQualification]::Controls()
 small=[PipeQualification]::Bench(2048,0,100)
 normal=[PipeQualification]::Bench(8192,4096,100)
 bounded=[PipeQualification]::Bench(65536,4096,20)
 flood=[PipeQualification]::Bench(16*1024*1024,32*1024*1024,1)
} | ConvertTo-Json -Depth 7 -Compress
