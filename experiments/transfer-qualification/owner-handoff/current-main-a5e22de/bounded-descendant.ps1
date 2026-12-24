param([string]$Source,[string]$Child)
$ErrorActionPreference='Stop'
Add-Type -Path $Source
[BoundedDescendantFixture]::Run($Child) | ConvertTo-Json -Depth 4 -Compress
