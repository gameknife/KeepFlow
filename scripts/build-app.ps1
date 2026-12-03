$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
Push-Location $project
try {
    Write-Host '[1/3] Build frontend (React + Vite)'
    npm run build
    if ($LASTEXITCODE -ne 0) { throw 'KeepFlow frontend build failed.' }

    Write-Host '[2/3] Build KeepFlow release binary'
    cargo build --release --features custom-protocol --bin keepflow --manifest-path src-tauri/Cargo.toml --target-dir src-tauri/target
    if ($LASTEXITCODE -ne 0) { throw 'KeepFlow Rust build failed.' }

    Write-Host '[3/3] Export portable KeepFlow.exe'
    Copy-Item -LiteralPath src-tauri/target/release/keepflow.exe -Destination KeepFlow.exe -Force
    Get-Item -LiteralPath KeepFlow.exe | Select-Object FullName, Length
} finally {
    Pop-Location
}
