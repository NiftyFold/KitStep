# Build from a PowerShell session with the Rust MSVC toolchain.
# Keep local source locations out of Rust diagnostics embedded in release binaries.
$ErrorActionPreference = 'Stop'
$previous = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $flags = @()
    if ($previous) {
        $flags += $previous
    } elseif ($env:RUSTFLAGS) {
        $flags += $env:RUSTFLAGS -split '\s+'
    }
    $flags += "--remap-path-prefix=$env:USERPROFILE=/build/home"
    if ($env:CARGO_HOME) {
        $flags += "--remap-path-prefix=$env:CARGO_HOME=/build/cargo"
    }
    $flags += "--remap-path-prefix=$($PWD.Path)=/build/kitstep"
    $flags += '-Clink-arg=/PDBALTPATH:%_PDB%'
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $pnpm = if (Get-Command pnpm.cmd -ErrorAction SilentlyContinue) { 'pnpm.cmd' } else { 'pnpm' }
    & $pnpm --dir ui tauri build --bundles nsis
    if ($LASTEXITCODE -ne 0) {
        throw "Tauri build failed with exit code $LASTEXITCODE"
    }
    $version = (Get-Content -Raw -Encoding UTF8 src-tauri/tauri.conf.json | ConvertFrom-Json).version
    $expected = "KitStep_${version}_x64-setup.exe"
    $installers = @(Get-ChildItem -Path target/release/bundle/nsis -File -Filter '*.exe')
    if ($installers.Count -ne 1 -or $installers[0].Name -cne $expected) {
        throw "Expected exactly one installer named $expected"
    }
    $installer = $installers[0]
    $hash = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $sums = Join-Path $installer.DirectoryName 'SHA256SUMS.txt'
    [System.IO.File]::WriteAllText($sums, "$hash  $expected`n", [System.Text.UTF8Encoding]::new($false))
    Write-Host "$($installer.FullName) ($($installer.Length) bytes) SHA-256 $hash"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
    Pop-Location
}
