# The installer moved to apps/desktop-next/packaging/install/install.ps1. This path stays for published links.
$url = 'https://raw.githubusercontent.com/nexus-xyz/nexus/main/apps/desktop-next/packaging/install/install.ps1'
$source = Invoke-RestMethod -Uri $url -UseBasicParsing -ErrorAction Stop
$forward = @()
if ($null -ne $args) { $forward = @($args) }
& ([scriptblock]::Create([string]$source)) @forward
