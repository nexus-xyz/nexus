# Is everything in a Windows release signed by us? The installer, and after installing it each program in it.
#
#   verify-windows.ps1 <the installer> <the folder it installed to> <the name in our certificate>
param([Parameter(Mandatory)] $Installer, [Parameter(Mandatory)] $Folder, [Parameter(Mandatory)] $Publisher)
$ErrorActionPreference = 'Stop'
$signtool = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe' | Sort-Object FullName | Select-Object -Last 1).FullName
$programs = @(Get-ChildItem $Folder -Recurse -Filter *.exe | ForEach-Object FullName)
if (-not ($programs -like '*\resources\bin\nexus-host.exe')) { throw 'The engine is not in it.' }
foreach ($file in @($Installer) + $programs) {
  & $signtool verify /pa /tw $file
  # 2: it is valid, and has no time in its signature.
  if ($LASTEXITCODE -ne 0) { throw "$file has no valid signature with a time" }
  $name = (Get-AuthenticodeSignature -LiteralPath $file).SignerCertificate.GetNameInfo('SimpleName', $false)
  if ($name -cne $Publisher) { throw "$file is signed by $name" }
}
"✓ The installer and $($programs.Count) programs in it are signed by $Publisher."
