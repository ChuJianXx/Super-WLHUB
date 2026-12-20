# Package built Windows binaries and documentation into .\release.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path (Split-Path -Parent $PSScriptRoot) 'target' }
$target = Join-Path $targetDir 'release'
$release = Join-Path $root 'release'
$exe = Join-Path $target 'Super-WLHUB.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "Release executable not found: $exe" }

New-Item -ItemType Directory -Force -Path $release | Out-Null
Get-ChildItem -LiteralPath $release -Force | Remove-Item -Recurse -Force
Copy-Item -LiteralPath $exe -Destination (Join-Path $release 'Super-WLHUB.exe') -Force

$packageVersion = (Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version
$expectedInstaller = Join-Path $target "bundle\nsis\Super WLHUB_${packageVersion}_x64-setup.exe"
$installer = if (Test-Path -LiteralPath $expectedInstaller) {
    Get-Item -LiteralPath $expectedInstaller
} else {
    Get-ChildItem -Path (Join-Path $target 'bundle\nsis\*-setup.exe') -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
}
if ($installer) {
    Copy-Item -LiteralPath $installer.FullName -Destination (Join-Path $release "Super-WLHUB_${packageVersion}_x64-setup.exe") -Force
}

# Portable folder
$portable = Join-Path $release 'Super-WLHUB-portable'
New-Item -ItemType Directory -Force -Path (Join-Path $portable 'docs') | Out-Null
Copy-Item -LiteralPath $exe -Destination (Join-Path $portable 'Super-WLHUB.exe') -Force
foreach ($name in 'README.md','LICENSE','THIRD-PARTY-NOTICES.md') {
    Copy-Item -LiteralPath (Join-Path $root $name) -Destination (Join-Path $portable $name) -Force
}
foreach ($name in @('USAGE.md')) {
    $path = Join-Path $root "docs\$name"
    if (Test-Path -LiteralPath $path) { Copy-Item -LiteralPath $path -Destination (Join-Path $portable "docs\$name") -Force }
}

# Zip portable folder (zip root contains files directly, not an extra parent folder).
$zip = Join-Path $release "Super-WLHUB_${packageVersion}_windows_x64_portable.zip"
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
tar.exe -a -cf $zip -C $portable .

# Hash manifest
$hashRows = New-Object System.Collections.Generic.List[string]
Get-ChildItem -LiteralPath $release -File | Sort-Object Name | ForEach-Object {
    $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLower()
    $hashRows.Add("$hash  $($_.Name)")
    [pscustomobject]@{ File = $_.Name; SizeBytes = $_.Length; SHA256 = $hash }
}
$hashRows | Set-Content -LiteralPath (Join-Path $release 'SHA256SUMS.txt') -Encoding ASCII
Write-Host 'Packaged release:'
Get-ChildItem -LiteralPath $release -File | Sort-Object Name | ForEach-Object { '{0,12} {1}' -f $_.Length, $_.Name }
