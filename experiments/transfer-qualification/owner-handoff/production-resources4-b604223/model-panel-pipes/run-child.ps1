param([string]$Source,[string]$Python,[string]$Child)
$ErrorActionPreference='Stop'
Add-Type -Path $Source
[PipeQualification]::ChildControls($Python,$Child) | ConvertTo-Json -Depth 6 -Compress
