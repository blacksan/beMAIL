# Makes the package for the Microsoft Store, which signs it. Usage: msix.ps1 -Binary bemail.exe -Out DIR [-Install]
# -Install puts a copy signed by a throwaway certificate on this computer, to test it. For CI only.
param([Parameter(Mandatory)][string]$Binary, [Parameter(Mandatory)][string]$Out, [switch]$Install)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$version = [regex]::Match((Get-Content -Raw "$here/../../Cargo.toml"), '(?m)^version = "(.*)"').Groups[1].Value
function Named($value, $default) { if ($value) { $value } else { $default } }
$name = Named $env:STORE_IDENTITY_NAME 'blacksan.beMAIL.Test'
$publisher = Named $env:STORE_PUBLISHER 'CN=beMAIL test'
$publisherName = Named $env:STORE_PUBLISHER_NAME 'beMAIL test'

$tools = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName
function Run($tool) {
    & "$tools\$tool" @args | Out-Host
    if ($LASTEXITCODE) { throw "$tool failed: $LASTEXITCODE" }
}

$work = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid())
New-Item -ItemType Directory "$work/root/Assets", $Out -Force | Out-Null
Copy-Item $Binary "$work/root/bemail.exe"
Copy-Item "$here/store/*.png" "$work/root/Assets"
$fill = @{
    '@NAME@' = $name; '@PUBLISHER@' = $publisher; '@PUBLISHER_NAME@' = $publisherName; '@VERSION@' = $version
}
$manifest = Get-Content -Raw "$here/AppxManifest.xml"
foreach ($key in $fill.Keys) { $manifest = $manifest.Replace($key, [Security.SecurityElement]::Escape($fill[$key])) }
[IO.File]::WriteAllText("$work/root/AppxManifest.xml", $manifest)

# The images come in several sizes, which an index has to name.
Push-Location "$work/root"
Run makepri.exe createconfig /cf "$work/priconfig.xml" /dq en-US /o
# One index for all sizes, not one for each.
$config = [IO.File]::ReadAllText("$work/priconfig.xml") -replace '(?s)<packaging>.*?</packaging>', ''
[IO.File]::WriteAllText("$work/priconfig.xml", $config)
Run makepri.exe new /pr "$work/root" /cf "$work/priconfig.xml" /of "$work/root/resources.pri" /o
Pop-Location
$package = Join-Path (Resolve-Path $Out) "bemail-$version-store-x64.msix"
Run makeappx.exe pack /d "$work/root" /p $package /o

if ($Install) {
    $copy = "$work/test.msix"
    Copy-Item $package $copy
    $certificate = New-SelfSignedCertificate -Type Custom -Subject $publisher -KeyUsage DigitalSignature `
        -CertStoreLocation Cert:\CurrentUser\My -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
    Export-Certificate -Cert "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -FilePath "$work/test.cer" | Out-Null
    Import-Certificate -FilePath "$work/test.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
    Run signtool.exe sign /fd SHA256 /sha1 $certificate.Thumbprint $copy
    # The Appx module needs Windows PowerShell on some systems.
    powershell -NoProfile -Command "`$ErrorActionPreference='Stop'; Add-AppxPackage -Path '$copy'; Get-AppxPackage '$name' | Format-List Name, Version, InstallLocation"
    if ($LASTEXITCODE) { throw 'the package cannot be installed' }
}
