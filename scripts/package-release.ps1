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

$packageVersion = (Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version
$tauriVersion = (Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version
$cargoToml = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw -Encoding UTF8
$cargoMatch = [regex]::Match($cargoToml, '(?m)^\uFEFF?\[workspace\.package\]\s*(?:#.*)?\r?\n(?:(?!\s*\[).*\r?\n)*?\s*version\s*=\s*(["''])(?<ver>[^"'']+)\1')
if (-not $cargoMatch.Success) { throw 'Failed to parse [workspace.package].version from Cargo.toml' }
$cargoVersion = $cargoMatch.Groups['ver'].Value
if ($packageVersion -ne $tauriVersion -or $packageVersion -ne $cargoVersion) {
    throw "Version mismatch: package.json=$packageVersion, tauri.conf.json=$tauriVersion, Cargo.toml=$cargoVersion"
}
$expectedInstaller = Join-Path $target "bundle\nsis\Super WLHUB_${packageVersion}_x64-setup.exe"
if (-not (Test-Path -LiteralPath $expectedInstaller)) {
    throw "Expected NSIS installer not found for version ${packageVersion}: $expectedInstaller"
}
Copy-Item -LiteralPath $expectedInstaller -Destination (Join-Path $release "Super-WLHUB_${packageVersion}_x64-setup.exe") -Force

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
$tarExe = Join-Path $env:SystemRoot 'System32\tar.exe'
if (-not (Test-Path -LiteralPath $tarExe)) { throw "Windows System32 tar.exe not found: $tarExe" }
& $tarExe -a -cf $zip -C $portable .
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $zip)) {
    throw "Failed to create portable zip archive (tar.exe exit code $LASTEXITCODE): $zip"
}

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
