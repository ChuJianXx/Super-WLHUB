# Load the portable toolchain installed for this workspace.
# Usage: . .\scripts\env.ps1
$script:WorkspaceRoot = Split-Path -Parent $PSScriptRoot
$script:PortableRoot = if ($env:HUAN_TOOLCHAIN_ROOT) { $env:HUAN_TOOLCHAIN_ROOT } else { Join-Path $script:WorkspaceRoot '.toolchain' }
$script:NodeRoot = Join-Path $script:PortableRoot 'node'

if (Test-Path -LiteralPath (Join-Path $PortableRoot 'cargo')) { $env:CARGO_HOME = Join-Path $PortableRoot 'cargo' }
if (Test-Path -LiteralPath (Join-Path $PortableRoot 'rustup')) { $env:RUSTUP_HOME = Join-Path $PortableRoot 'rustup' }
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $script:WorkspaceRoot 'target' }
$env:CARGO_NET_RETRY = '3'
$env:RUST_BACKTRACE = '1'

$nodeDir = if (Test-Path -LiteralPath (Join-Path $NodeRoot 'node.exe')) {
    $NodeRoot
} else {
    $env:HUAN_NODE_EXE
}
if ($env:CARGO_HOME) { $env:Path = "$env:CARGO_HOME\bin;$env:Path" }
if ($nodeDir) { $env:Path = "$nodeDir;$env:Path" }
$env:NPM_CONFIG_REGISTRY = 'https://registry.npmmirror.com'
$env:RUSTUP_DIST_SERVER = 'https://mirrors.tuna.tsinghua.edu.cn/rustup'
$env:RUSTUP_UPDATE_ROOT = 'https://mirrors.tuna.tsinghua.edu.cn/rustup/rustup'

Write-Host "Rust: $(& rustc --version)"
Write-Host "Node: $(& node --version)"
Write-Host "Target: $env:CARGO_TARGET_DIR"
