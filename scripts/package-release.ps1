# Package the built Windows binaries and documentation into .\release without
# deleting older releases or the working preview folders.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path (Split-Path -Parent $PSScriptRoot) 'target' }
$target = Join-Path $targetDir 'release'
$release = Join-Path $root 'release'
$exe = Join-Path $target 'Super-WLHUB.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "Release executable not found: $exe" }

New-Item -ItemType Directory -Force -Path $release | Out-Null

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
$installer = Join-Path $release "Super-WLHUB_${packageVersion}_x64-setup.exe"
Copy-Item -LiteralPath $exe -Destination (Join-Path $release 'Super-WLHUB.exe') -Force
Copy-Item -LiteralPath $expectedInstaller -Destination $installer -Force

$releaseFiles = @(
    'README.md',
    'LICENSE',
    'THIRD-PARTY-NOTICES.md',
    'LICENSE-SuperOyrein-MIT.txt',
    'NOTICE-SuperOyrein.md'
)
foreach ($name in $releaseFiles) {
    $source = Join-Path $root $name
    if (-not (Test-Path -LiteralPath $source)) { throw "Required release file not found: $source" }
    Copy-Item -LiteralPath $source -Destination (Join-Path $release $name) -Force
}

# Portable folder
$portable = Join-Path $release 'Super-WLHUB-portable'
if (Test-Path -LiteralPath $portable) {
    Get-ChildItem -LiteralPath $portable -Force | Remove-Item -Recurse -Force
}
New-Item -ItemType Directory -Force -Path (Join-Path $portable 'docs') | Out-Null
Copy-Item -LiteralPath $exe -Destination (Join-Path $portable 'Super-WLHUB.exe') -Force
foreach ($name in $releaseFiles) {
    Copy-Item -LiteralPath (Join-Path $root $name) -Destination (Join-Path $portable $name) -Force
}
foreach ($name in @('USAGE.md', 'OYREIN_ADAPTATION.md', "RELEASE_NOTES_v${packageVersion}.md", "OYREIN_ACCEPTANCE_CHECKLIST_v${packageVersion}.md")) {
    $path = Join-Path $root "docs\$name"
    if (-not (Test-Path -LiteralPath $path)) { throw "Required portable doc not found: $path" }
    Copy-Item -LiteralPath $path -Destination (Join-Path $portable "docs\$name") -Force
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

# Hash manifest: this version's release assets only; older binaries stay in the
# directory untouched but are not listed as v0.9.9 release assets.
$hashRows = New-Object System.Collections.Generic.List[string]
$assets = @(
    (Join-Path $release 'Super-WLHUB.exe'),
    $installer,
    $zip
)
foreach ($asset in $assets) {
    $hash = (Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLower()
    $hashRows.Add("$hash  $(Split-Path -Leaf $asset)")
}
$hashRows | Set-Content -LiteralPath (Join-Path $release 'SHA256SUMS.txt') -Encoding ASCII
Write-Host 'Packaged release:'
foreach ($asset in $assets) {
    $item = Get-Item -LiteralPath $asset
    '{0,12} {1}' -f $item.Length, $item.Name
}
