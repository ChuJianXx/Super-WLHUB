# Package built Windows binaries and documentation into .\release.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path (Split-Path -Parent $PSScriptRoot) 'target' }
$target = Join-Path $targetDir 'release'
$release = Join-Path $root 'release'
$exe = Join-Path $target 'HUAN-HUB-Local.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "Release executable not found: $exe" }

New-Item -ItemType Directory -Force -Path $release | Out-Null
Get-ChildItem -LiteralPath $release -Force | Remove-Item -Recurse -Force
Copy-Item -LiteralPath $exe -Destination (Join-Path $release 'HUAN-HUB-Local.exe') -Force

$packageVersion = (Get-Content -LiteralPath (Join-Path $root 'package.json') -Raw | ConvertFrom-Json).version
$expectedInstaller = Join-Path $target "bundle\nsis\HUAN HUB Local_${packageVersion}_x64-setup.exe"
$installer = if (Test-Path -LiteralPath $expectedInstaller) {
    Get-Item -LiteralPath $expectedInstaller
} else {
    Get-ChildItem -Path (Join-Path $target 'bundle\nsis\*-setup.exe') -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
}
if ($installer) {
    Copy-Item -LiteralPath $installer.FullName -Destination (Join-Path $release "HUAN-HUB-Local_${packageVersion}_x64-setup.exe") -Force
}

# Portable folder
$portable = Join-Path $release 'HUAN-HUB-Local-portable'
New-Item -ItemType Directory -Force -Path (Join-Path $portable 'docs') | Out-Null
Copy-Item -LiteralPath $exe -Destination (Join-Path $portable 'HUAN-HUB-Local.exe') -Force
foreach ($name in 'README.md','LICENSE','THIRD-PARTY-NOTICES.md') {
    Copy-Item -LiteralPath (Join-Path $root $name) -Destination (Join-Path $portable $name) -Force
}
foreach ($name in 'USAGE.md','PROTOCOL.md','TEST_REPORT.md','ARCHITECTURE.md','PLAN.md','ROADMAP_V2.md','CAPABILITY_MATRIX_V2.md','V2_PHASE1_2_REPORT.md','V3_PHASE3A_REPORT.md','V3_PHASE3B_REPORT.md','V3_PHASE3C_REPORT.md','V3_PHASE3D_REPORT.md','V3_PHASE3E_REPORT.md','V3_PHASE3F_REPORT.md','V3_PHASE3G_REPORT.md','V3_PHASE3H_REPORT.md','V3_PHASE3I_REPORT.md','V3_PHASE3J_REPORT.md','V3_PHASE3K_REPORT.md','V3_PHASE3L_REPORT.md','V3_PHASE3M_REPORT.md','V3_PHASE3N_REPORT.md','V3_PHASE3O_REPORT.md','V3_PHASE3P_REPORT.md','V3_PHASE3Q_REPORT.md','V3_PHASE3R_REPORT.md','V3_PHASE3S_REPORT.md','V3_PHASE3T_REPORT.md','V3_PHASE3U_FIRMWARE_INCIDENT.md','V3_PHASE3V_OFFICIAL_DELETE_TRACE.md','V3_PHASE3W_LOGICAL_CLEAR.md','V3_PHASE3X_PAIRING_PROTOCOL_AUDIT.md','V3_PHASE3Y_RF_PAIR_REAL_VALIDATION.md','V3_PHASE3Z_MACRO_PLAYBACK_REAL_VALIDATION.md','V4_MACRO_RECORDING.md','V5_AUTO_SWITCH_RESTORE.md','V6_PROFILE_AUTOSAVE_LIGHT_PERF.md','V7_AUTOSAVE_LOW_LATENCY.md') {
    $path = Join-Path $root "docs\$name"
    if (Test-Path -LiteralPath $path) { Copy-Item -LiteralPath $path -Destination (Join-Path $portable "docs\$name") -Force }
}
if (Test-Path -LiteralPath (Join-Path $root 'docs\evidence')) {
    Copy-Item -LiteralPath (Join-Path $root 'docs\evidence') -Destination (Join-Path $portable 'docs\evidence') -Recurse -Force
}
New-Item -ItemType Directory -Force -Path (Join-Path $portable 'screenshots') | Out-Null
Get-ChildItem -LiteralPath (Join-Path $root 'screenshots') -Filter '*.png' | Where-Object { $_.Name -notmatch '^(debug|error)-' } | Copy-Item -Destination (Join-Path $portable 'screenshots')
if (Test-Path -LiteralPath (Join-Path $root 'screenshots\ui-report.json')) {
    Copy-Item -LiteralPath (Join-Path $root 'screenshots\ui-report.json') -Destination (Join-Path $portable 'screenshots\ui-report.json') -Force
}

# Zip portable folder (zip root contains files directly, not an extra parent folder).
$zip = Join-Path $release "HUAN-HUB-Local_${packageVersion}_windows_x64_portable.zip"
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
tar.exe -a -cf $zip -C $portable .

# Source archive (without dependencies/build caches/screenshots' debug output).
$sourceZip = Join-Path $release "HUAN-HUB-Local_${packageVersion}_source.zip"
if (Test-Path -LiteralPath $sourceZip) { Remove-Item -LiteralPath $sourceZip -Force }
tar.exe -a -cf $sourceZip -C $root --exclude node_modules --exclude release --exclude .git --exclude src-tauri/gen --exclude '.tools' --exclude 'screenshots/debug-*' --exclude 'screenshots/error-*' .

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
